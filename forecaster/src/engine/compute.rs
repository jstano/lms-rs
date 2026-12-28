//! `BusinessDriver::compute_value` — `KBI.computeValue()`'s four overrides
//! (`InputKBI`/`CalculatedKBI`/`StatisticalKBI`/`PercentOfBaseKBI`), each of which does nothing but
//! delegate to a `KBIReaderWriter.computeXxxKBI` method (`KBIReaderWriter.java` lines 93-172) that
//! in turn dispatches to the Phase 1 formula evaluator or a Phase 2 analyzer. This is the piece
//! every earlier phase deferred to "Phase 3/4 once real ports exist" — it now exists, still against
//! trait ports rather than a concrete DB-backed implementation (per `PLAN_FORECASTER.md`'s
//! "no persistence layer of its own" stance, same as `scheduler`).
//!
//! Returns `Option<f64>`, not `f64`: `KBI.computeValue()` is a nullable `Double` in Java, and
//! `StatisticalKBI`'s branch (`RegressionAnalyzer`/`TAESAnalyzer`) can genuinely produce `null` —
//! see `io::reader_writer`'s doc comment on `read_business_driver_value` for why that nullability threads all
//! the way through.

use joda_rs::LocalDate;

use crate::analyzers::{
    BusinessDriverPercent, PercentOfBaseBusinessDriverAnalyzer, PercentOfBaseLookupPort, RegressionAnalyzer, RegressionBusinessDriver, RegressionLookupPort, StatisticalDispatch,
    StatisticalDispatchResult, StatisticalBusinessDriverAnalyzer, TaesAnalyzer, TaesLookupPort,
};
use crate::engine::ForecasterError;
use crate::formula::{self, FormulaContext};
use crate::io::{find_period_for_date, FinancialYearPeriodPort, BusinessDriverLoaderPort, BusinessDriverStatReaderPort};
use crate::business_driver::{BusinessDriver, BusinessDriverMode, BusinessDriverValueType};
use ids::PropertyId;

/// `TDate.dayOfWeek()` — Sunday = 1 .. Saturday = 7 — from `joda_rs::LocalDate::day_of_week()`,
/// which is ISO-based (Monday = 1 .. Sunday = 7). `RevenueCenterPeriodDay`/`CalendarPlan`'s
/// `SunOpen`-first column ordering and `KBI.daysOpen`'s `dayOfWeek()`-keyed map both assume Java's
/// Sunday-first convention, so every call site in this crate that needs a day-of-week from a
/// `LocalDate` goes through this conversion rather than `DayOfWeek::value()` directly.
pub fn java_day_of_week(date: LocalDate) -> i32 {
    (date.day_of_week().value() % 7) + 1
}

/// Everything `compute_business_driver_value` needs from the outside world, bundling the Phase 1-3 port traits
/// each `BusinessDriver` variant's Java `computeXxxKBI` delegates to.
pub struct ComputeContext<'a> {
    pub property_id: PropertyId,
    pub business_driver_mode: BusinessDriverMode,
    pub stat_reader: &'a dyn BusinessDriverStatReaderPort,
    pub formula_ctx: &'a dyn FormulaContext,
    pub stat_dispatch: &'a dyn StatisticalDispatch,
    pub regression: &'a dyn RegressionLookupPort,
    pub taes: &'a dyn TaesLookupPort,
    pub percent_of_base: &'a dyn PercentOfBaseLookupPort,
    pub business_driver_loader: &'a dyn BusinessDriverLoaderPort,
    pub fny: &'a dyn FinancialYearPeriodPort,
}

/// `KBI.computeValue(TDate date, KBIStatType statType)`, dispatched over the `BusinessDriver` enum instead of
/// `instanceof`.
pub fn compute_business_driver_value(business_driver: &BusinessDriver, date: LocalDate, value_type: BusinessDriverValueType, ctx: &ComputeContext) -> Result<Option<f64>, ForecasterError> {
    match business_driver {
        // `KBIReaderWriter.computeInputKBI`: `readKBIStatData(kbi, date).getValue(valueType)`,
        // defaulting to `0.0`. Reads straight through the port rather than through
        // `BusinessDriverReaderWriter`'s cache — the `compute` closure passed into `read_business_driver_value` doesn't
        // have mutable access to that cache, and re-reading the same idempotent row is harmless.
        BusinessDriver::Input(record) => {
            let data = ctx.stat_reader.read_business_driver_stat_data(record.id, date, ctx.property_id)?;
            Ok(Some(data.value(value_type).unwrap_or(0.0)))
        }

        // `KBIReaderWriter.computeCalculatedKBI`: `kbi.getFormula().calculate(date, statType)`. A
        // missing `formulaText` (no `KBIConfigFormula` row) is treated as an empty formula
        // (`parse_formula` already returns no tokens for an empty string, and `evaluate` returns
        // `0.0` for an empty token list) rather than reproducing whatever NPE Java would hit
        // constructing a `KBIFormula` around a `null` string — not a real formula-less business driver
        // configuration Java ever expects to run in production.
        BusinessDriver::Calculated(data) => {
            let text = data.formula_text.as_deref().unwrap_or("");
            let tokens = formula::parse_formula(&data.base.code, text)?;
            let value = formula::evaluate(&tokens, &data.base.code, date, value_type, ctx.formula_ctx)?;
            Ok(Some(value))
        }

        // `KBIReaderWriter.computeStatisticalKBI`: `kbi.getAnalyzer().calculate(date)`.
        BusinessDriver::Statistical(data) => match StatisticalBusinessDriverAnalyzer::dispatch(ctx.stat_dispatch, &data.stat_days, date)? {
            StatisticalDispatchResult::Taes { related_business_driver } => TaesAnalyzer::calculate(ctx.taes, related_business_driver.business_driver_id, ctx.property_id, date),
            StatisticalDispatchResult::Regression { related_business_drivers } => RegressionAnalyzer::calculate(
                ctx.regression,
                RegressionBusinessDriver {
                    id: data.base.id,
                    is_rooms_business_driver: data.base.is_rooms_business_driver,
                },
                &related_business_drivers,
                date,
            ),
        },

        // `KBIReaderWriter.computePercentOfBaseKBI`.
        BusinessDriver::PercentOfBase(data) => compute_percent_of_base(data, date, ctx).map(Some),
    }
}

/// `KBIReaderWriter.computePercentOfBaseKBI` in full: the `FNYPeriod` null-check (returns `0.0`
/// immediately, distinct from `checkPeriodForDate`'s `InvalidDateException`), the bounded
/// period-index search (`io::find_period_for_date`), `PercentOfBaseKBI.getAnalyzer`'s
/// percents-load-with-fallback, and finally `PercentOfBaseKBIAnalyzer.computeValue`.
fn compute_percent_of_base(data: &crate::business_driver::PercentOfBaseBusinessDriverData, date: LocalDate, ctx: &ComputeContext) -> Result<f64, ForecasterError> {
    let record = &data.base;

    if ctx.fny.fny_period(date)?.is_none() {
        return Ok(0.0);
    }

    // `find_period_for_date` re-derives the same `FNYPeriod` lookup; safe to call now that we know
    // one exists. `unwrap_or(0)` matches Java's `periodNo` staying at its initial `0` when the date
    // falls in none of the first `numPeriods` periods.
    let period_no = find_period_for_date(ctx.fny, date)?.unwrap_or(0);

    // `PercentOfBaseKBI.getAnalyzer(year)`'s percents load, plus `LaborKBIReaderWriter
    // .loadKBIPercents`'s "no rows for the working budget" fallback (one all-zero `KBIPercent` per
    // financial-year period, 1-indexed `PeriodNo` matching Java's `for (p = 1; p <=
    // periodCount; p++)`).
    let mut percents = ctx.business_driver_loader.load_business_driver_percents(record.id, record.business_driver_config_id, ctx.business_driver_mode.code())?;
    if percents.is_empty() {
        let period_count = ctx.fny.financial_year_period_count()?;
        percents = (1..=period_count).map(|p| BusinessDriverPercent::new(record.id, p)).collect();
    }

    // `PercentOfBaseKBIAnalyzer.getPercents(periodNo)` indexes the loaded list *positionally* by
    // `periodNo`, not by matching a `KBIPercent.periodNo` field value — ported verbatim (Java would
    // throw an unchecked `IndexOutOfBoundsException` for an out-of-range index; this surfaces a
    // typed error instead).
    let percents = percents.get(period_no).ok_or_else(|| ForecasterError::DataAccess {
        message: format!("no BusinessDriverPercent entry for period index {period_no} (business driver {})", record.code),
    })?;

    let day_of_week = java_day_of_week(date);

    PercentOfBaseBusinessDriverAnalyzer::compute_value(ctx.percent_of_base, &record.code, record.id, data.base_business_driver_id, percents, day_of_week, date)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ids::{EnvironmentId, RevenueCenterPeriodId, SeasonId};
    use crate::analyzers::{StatisticalDispatch, TaesLookupPort};
    use crate::formula::MarketSegmentType;
    use crate::io::{FnyPeriod, BusinessDriverLoaderPort};
    use crate::business_driver::{CalculatedBusinessDriverData, BusinessDriverRecord, BusinessDriverType, PercentOfBaseBusinessDriverData, StatBusinessDriver, BusinessDriverStatType, StatisticalBusinessDriverData};
    use ids::{BusinessDriverConfigId, BusinessDriverId};
    use std::collections::HashMap;

    #[test]
    fn java_day_of_week_matches_sunday_first_convention() {
        // 2026-01-04 is a Sunday.
        assert_eq!(java_day_of_week(LocalDate::of(2026, 1, 4)), 1);
        // 2026-01-05 is a Monday.
        assert_eq!(java_day_of_week(LocalDate::of(2026, 1, 5)), 2);
        // 2026-01-10 is a Saturday.
        assert_eq!(java_day_of_week(LocalDate::of(2026, 1, 10)), 7);
    }

    fn record(id: u128, business_driver_type: BusinessDriverType) -> BusinessDriverRecord {
        BusinessDriverRecord {
            id: BusinessDriverId::from_u128(id),
            property_id: PropertyId::from_u128(1),
            name: format!("K{id}"),
            code: format!("K{id}"),
            business_driver_config_id: BusinessDriverConfigId::from_u128(1),
            business_driver_type,
            primary: false,
            is_rooms_business_driver: false,
            is_revenue_center_business_driver: false,
            is_departures_business_driver: false,
            days_open: HashMap::new(),
        }
    }

    #[derive(Default)]
    struct Stub {
        stat_data: HashMap<(BusinessDriverId, LocalDate), crate::io::BusinessDriverStatData>,
        fny: Option<FnyPeriod>,
        fny_period_count: i32,
        percents: Vec<crate::analyzers::BusinessDriverPercent>,
        base_business_driver_value: Option<f64>,
        taes_actuals: Option<(Vec<i32>, LocalDate)>,
        day_index: usize,
    }

    impl BusinessDriverStatReaderPort for Stub {
        fn read_business_driver_stat_data(&self, business_driver_id: BusinessDriverId, date: LocalDate, _property_id: PropertyId) -> Result<crate::io::BusinessDriverStatData, ForecasterError> {
            Ok(self
                .stat_data
                .get(&(business_driver_id, date))
                .copied()
                .unwrap_or_else(|| crate::io::BusinessDriverStatData::new(business_driver_id, date)))
        }

        fn read_business_driver_override_value(&self, _business_driver_id: BusinessDriverId, _date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
    }

    impl FinancialYearPeriodPort for Stub {
        fn fny_period(&self, _date: LocalDate) -> Result<Option<FnyPeriod>, ForecasterError> {
            Ok(self.fny.clone())
        }

        fn financial_year_period_count(&self) -> Result<i32, ForecasterError> {
            Ok(self.fny_period_count)
        }
    }

    impl BusinessDriverLoaderPort for Stub {
        fn rooms_and_departures_flags(&self, _business_driver_id: BusinessDriverId) -> Result<(bool, bool), ForecasterError> {
            Ok((false, false))
        }

        fn revenue_center_period_id(&self, _business_driver_id: BusinessDriverId) -> Result<Option<RevenueCenterPeriodId>, ForecasterError> {
            Ok(None)
        }

        fn days_open(&self, _property_id: PropertyId, _period_id: RevenueCenterPeriodId, _standard_set_id: ids::StandardSetId) -> Result<HashMap<i32, bool>, ForecasterError> {
            Ok(HashMap::new())
        }

        fn load_business_driver_percents(&self, _business_driver_id: BusinessDriverId, _business_driver_config_id: BusinessDriverConfigId, _business_driver_mode_code: &str) -> Result<Vec<crate::analyzers::BusinessDriverPercent>, ForecasterError> {
            Ok(self.percents.clone())
        }
    }

    impl crate::analyzers::PercentOfBaseLookupPort for Stub {
        fn read_base_business_driver_value(&self, _base_business_driver_id: BusinessDriverId, _date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(self.base_business_driver_value)
        }
    }

    impl TaesLookupPort for Stub {
        fn recent_actuals(&self, _business_driver_id: BusinessDriverId, _property_id: PropertyId, _requested_date: LocalDate) -> Result<Option<(Vec<i32>, LocalDate)>, ForecasterError> {
            Ok(self.taes_actuals.clone())
        }

        fn should_log_taes_calculation(&self) -> bool {
            false
        }

        fn insert_taes_calculation_log(&self, _business_driver_id: BusinessDriverId, _date: LocalDate, _message: &str) {}
    }

    impl crate::analyzers::RegressionLookupPort for Stub {
        fn days_out(&self) -> Result<i32, ForecasterError> {
            Ok(0)
        }
        fn find_season_id(&self, _date: LocalDate) -> Result<Option<SeasonId>, ForecasterError> {
            Ok(None)
        }
        fn find_environment_id(&self, _business_driver_id: BusinessDriverId, _date: LocalDate, _actual_env: bool) -> Result<Option<EnvironmentId>, ForecasterError> {
            Ok(None)
        }
        fn is_global_environment(&self, _date: LocalDate) -> Result<bool, ForecasterError> {
            Ok(false)
        }
        fn ignore_environment_dow(&self, _environment_id: EnvironmentId) -> Result<bool, ForecasterError> {
            Ok(false)
        }
        fn min_stat_date(&self, _business_driver_id: BusinessDriverId) -> Result<LocalDate, ForecasterError> {
            Ok(LocalDate::of(2020, 1, 1))
        }
        fn read_business_driver_stat_value(&self, _business_driver_id: BusinessDriverId, _date: LocalDate, _value_type: Option<BusinessDriverValueType>) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_value(&self, _business_driver_id: BusinessDriverId, _date: LocalDate, _value_type: BusinessDriverValueType) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_override_value(&self, _business_driver_id: BusinessDriverId, _date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_stat_data(&self, _business_driver_id: BusinessDriverId, _date: LocalDate) -> Result<crate::analyzers::BusinessDriverStatSnapshot, ForecasterError> {
            Ok(crate::analyzers::BusinessDriverStatSnapshot {
                est: None,
                adj: None,
                act: None,
                fst: None,
            })
        }
        fn is_taes_business_driver(&self, _business_driver_id: BusinessDriverId, _date: LocalDate) -> Result<bool, ForecasterError> {
            Ok(false)
        }
        fn is_actual_mode(&self) -> bool {
            false
        }
    }

    impl StatisticalDispatch for Stub {
        fn absolute_day_index(&self, _date: LocalDate) -> Result<usize, ForecasterError> {
            Ok(self.day_index)
        }
    }

    impl FormulaContext for Stub {
        fn business_driver_id_for_code(&self, _code: &str) -> Result<Option<BusinessDriverId>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_stat_value(&self, _business_driver_id: BusinessDriverId, _date: LocalDate, _value_type: BusinessDriverValueType) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
        fn arrivals_total(&self, _segment: MarketSegmentType, _date: LocalDate, _day_offset: i32, _value_type: BusinessDriverValueType) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
        fn departures_total(&self, _segment: MarketSegmentType, _date: LocalDate, _day_offset: i32, _value_type: BusinessDriverValueType) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
        fn guests_total(&self, _segment: MarketSegmentType, _date: LocalDate, _day_offset: i32, _value_type: BusinessDriverValueType) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
        fn rooms_total(&self, _segment: MarketSegmentType, _date: LocalDate, _day_offset: i32, _value_type: BusinessDriverValueType) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
        fn revenue_total(&self, _revenue_center_name: &str, _units: &str, _date: LocalDate, _day_offset: i32, _value_type: BusinessDriverValueType) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
        fn config_rooms(&self) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
        fn past_average(&self, _business_driver_id: BusinessDriverId, _number_data_points: i32, _date: LocalDate) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
    }

    fn ctx(stub: &Stub) -> ComputeContext<'_> {
        ComputeContext {
            property_id: PropertyId::from_u128(1),
            business_driver_mode: BusinessDriverMode::Labor,
            stat_reader: stub,
            formula_ctx: stub,
            stat_dispatch: stub,
            regression: stub,
            taes: stub,
            percent_of_base: stub,
            business_driver_loader: stub,
            fny: stub,
        }
    }

    #[test]
    fn input_business_driver_reads_the_requested_stat_column_defaulting_to_zero() {
        let date = LocalDate::of(2026, 1, 5);
        let mut data = crate::io::BusinessDriverStatData::new(BusinessDriverId::from_u128(1), date);
        data.set_fst_value(Some(42.0));
        let mut stub = Stub::default();
        stub.stat_data.insert((BusinessDriverId::from_u128(1), date), data);

        let business_driver = BusinessDriver::Input(record(1, BusinessDriverType::Input));
        let value = compute_business_driver_value(&business_driver, date, BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        assert_eq!(value, Some(42.0));

        // No row for this date/column -> defaults to 0.0, not an error.
        let value = compute_business_driver_value(&business_driver, date, BusinessDriverValueType::Estimated, &ctx(&stub)).unwrap();
        assert_eq!(value, Some(0.0));
    }

    #[test]
    fn calculated_business_driver_with_no_formula_text_evaluates_to_zero() {
        let stub = Stub::default();
        let business_driver = BusinessDriver::Calculated(CalculatedBusinessDriverData {
            base: record(1, BusinessDriverType::Calculated),
            formula_text: None,
        });
        let value = compute_business_driver_value(&business_driver, LocalDate::of(2026, 1, 5), BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        assert_eq!(value, Some(0.0));
    }

    #[test]
    fn calculated_business_driver_evaluates_its_formula_text() {
        let stub = Stub::default();
        let business_driver = BusinessDriver::Calculated(CalculatedBusinessDriverData {
            base: record(1, BusinessDriverType::Calculated),
            formula_text: Some("5+2".to_string()),
        });
        let value = compute_business_driver_value(&business_driver, LocalDate::of(2026, 1, 5), BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        assert_eq!(value, Some(7.0));
    }

    #[test]
    fn statistical_business_driver_dispatches_to_taes_and_returns_none_without_actuals() {
        let stub = Stub { taes_actuals: None, ..Default::default() };
        let mut stat_days: [StatBusinessDriver; 7] = std::array::from_fn(|_| StatBusinessDriver::of_type(BusinessDriverStatType::Regression));
        stat_days[0] = StatBusinessDriver::taes(BusinessDriverId::from_u128(9));
        let business_driver = BusinessDriver::Statistical(StatisticalBusinessDriverData {
            base: record(1, BusinessDriverType::Statistical),
            stat_days,
        });
        let value = compute_business_driver_value(&business_driver, LocalDate::of(2026, 1, 5), BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        assert_eq!(value, None);
    }

    #[test]
    fn statistical_business_driver_dispatches_to_regression_and_returns_none_for_a_configuration_error() {
        // No related business drivers and not a rooms business driver -> `ind_count == 0`, Java's "configuration error"
        // early return.
        let stub = Stub::default();
        let stat_days: [StatBusinessDriver; 7] = std::array::from_fn(|_| StatBusinessDriver::of_type(BusinessDriverStatType::Regression));
        let business_driver = BusinessDriver::Statistical(StatisticalBusinessDriverData {
            base: record(1, BusinessDriverType::Statistical),
            stat_days,
        });
        let value = compute_business_driver_value(&business_driver, LocalDate::of(2026, 1, 5), BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        assert_eq!(value, None);
    }

    #[test]
    fn percent_of_base_business_driver_is_zero_when_no_fny_period_exists_for_the_date() {
        let stub = Stub { fny: None, ..Default::default() };
        let business_driver = BusinessDriver::PercentOfBase(PercentOfBaseBusinessDriverData {
            base: record(1, BusinessDriverType::PercentOfBase),
            base_business_driver_id: Some(BusinessDriverId::from_u128(2)),
        });
        let value = compute_business_driver_value(&business_driver, LocalDate::of(2026, 1, 5), BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        assert_eq!(value, Some(0.0));
    }

    #[test]
    fn percent_of_base_business_driver_falls_back_to_all_zero_percents_when_none_are_loaded() {
        let date = LocalDate::of(2026, 1, 4); // Sunday -> day_of_week 1
        let stub = Stub {
            fny: Some(FnyPeriod {
                year: 2026,
                periods: vec![Some((LocalDate::of(2026, 1, 1), LocalDate::of(2026, 1, 31)))],
            }),
            fny_period_count: 1,
            percents: vec![], // triggers the "no rows -> all-zero per period" fallback
            base_business_driver_value: Some(100.0),
            ..Default::default()
        };

        let business_driver = BusinessDriver::PercentOfBase(PercentOfBaseBusinessDriverData {
            base: record(1, BusinessDriverType::PercentOfBase),
            base_business_driver_id: Some(BusinessDriverId::from_u128(2)),
        });
        let value = compute_business_driver_value(&business_driver, date, BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        // The fallback builds one all-zero `BusinessDriverPercent` per financial-year period; its day-of-week
        // percent is therefore 0.0 regardless of the base business driver's value.
        assert_eq!(value, Some(0.0));
    }

    #[test]
    fn percent_of_base_business_driver_uses_the_loaded_percent_for_the_matching_period() {
        let date = LocalDate::of(2026, 1, 4); // Sunday -> day_of_week 1 -> percents index 0
        let mut percent = crate::analyzers::BusinessDriverPercent::new(BusinessDriverId::from_u128(1), 0);
        percent.percents[0] = 50.0;
        let stub = Stub {
            fny: Some(FnyPeriod {
                year: 2026,
                periods: vec![
                    Some((LocalDate::of(2026, 1, 1), LocalDate::of(2026, 1, 31))),
                    Some((LocalDate::of(2026, 2, 1), LocalDate::of(2026, 2, 28))),
                ],
            }),
            fny_period_count: 2,
            percents: vec![percent],
            base_business_driver_value: Some(200.0),
            ..Default::default()
        };

        let business_driver = BusinessDriver::PercentOfBase(PercentOfBaseBusinessDriverData {
            base: record(1, BusinessDriverType::PercentOfBase),
            base_business_driver_id: Some(BusinessDriverId::from_u128(2)),
        });
        let value = compute_business_driver_value(&business_driver, date, BusinessDriverValueType::Forecasted, &ctx(&stub)).unwrap();
        assert_eq!(value, Some(100.0));
    }
}
