//! `ForecastThread.java` — the top-level driver, ported as a plain function
//! (`run_forecast`) rather than a `Thread`/`Progress`/`IThreadListener` object, per
//! `PLAN_FORECASTER.md`'s Phase 4 scoping. Interruption/progress reporting is left as a TBD hook
//! (nothing in this crate calls `isInterrupted()`/`getProgress().ping()` — there is no cooperative-
//! cancellation infrastructure here to hook them into), same treatment `scheduler` gave Hibernate/
//! session concerns at its own I/O boundary.
//!
//! Error handling: Java's `run()` catches `KBIComputeException`/`Exception`, wraps/logs them, and
//! always calls `fireThreadFinished(success)` in a `finally` block, with `success` staying `false`
//! on any failure. `run_forecast` returns `Result<ForecastOutcome, ForecasterError>` instead —
//! `Err` is the failure case Java modeled as "`success = false`, exception propagated to
//! `Progress`", and `Ok(ForecastOutcome { success: true })` is the only way to reach the end of
//! Java's `try` block. `KBIReaderWriter.close()`'s base implementation is an empty method body (no
//! override in `LaborKBIReaderWriter` either) — there is nothing to close here, so it's not ported.

use joda_rs::LocalDate;

use crate::engine::compute::{compute_business_driver_value, java_day_of_week, ComputeContext};
use crate::engine::business_driver_list::BusinessDriverList;
use crate::engine::ports::{BusinessDriverSetPort, MarketSegmentCheckPort, RevenueCenterCheckPort};
use crate::engine::ForecasterError;
use crate::formula::FormulaContext;
use crate::analyzers::{PercentOfBaseLookupPort, RegressionLookupPort, StatisticalDispatch, TaesLookupPort};
use crate::io::{ForecastMode, BusinessDriverLoaderPort, BusinessDriverReaderWriter, BusinessDriverStatReaderPort, BusinessDriverStatWriterPort};
use crate::business_driver::{BusinessDriver, BusinessDriverMode, BusinessDriverValueType, BusinessDriverType};
use ids::{BusinessDriverId, PropertyId, StandardSetId};

/// `ForecastThread`'s constructor arguments (`mode`/`startDate`/`endDate`/`standardSetId`/
/// `kbiIds`), plus `property_id`/`business_driver_mode`/`period_start_year` — values `IWatsonData`/`Property`
/// supplied implicitly in Java (`getWatsonData().getProperty()`) that this crate has no session
/// object to derive them from.
pub struct ForecastParams {
    pub mode: ForecastMode,
    pub start_date: LocalDate,
    pub end_date: LocalDate,
    pub standard_set_id: StandardSetId,
    pub property_id: PropertyId,
    pub business_driver_mode: BusinessDriverMode,
    /// `Collection<Integer> kbiIds` — `null` (no filter) maps to `None`.
    pub business_driver_ids: Option<Vec<BusinessDriverId>>,
    /// `Property.getPeriodStartDate().year()` — only consulted by `check_revenue_centers`
    /// (`mode == Revenue`)'s 3-year calendar-plan-date rebase.
    pub period_start_year: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForecastOutcome {
    pub success: bool,
}

/// Every port trait `run_forecast` needs, bundled by reference. Mirrors
/// `KBIReaderWriter`/`LaborKBIReaderWriter`'s own constructor dependencies
/// (`IWatsonData`/`Connection`) collapsed into the narrow port traits Phases 1-4 each defined.
pub struct ForecastPorts<'a> {
    pub business_driver_set: &'a dyn BusinessDriverSetPort,
    pub stat_reader: &'a dyn BusinessDriverStatReaderPort,
    pub stat_writer: &'a dyn BusinessDriverStatWriterPort,
    pub business_driver_loader: &'a dyn BusinessDriverLoaderPort,
    pub fny: &'a dyn crate::io::FinancialYearPeriodPort,
    pub formula_ctx: &'a dyn FormulaContext,
    pub stat_dispatch: &'a dyn StatisticalDispatch,
    pub regression: &'a dyn RegressionLookupPort,
    pub taes: &'a dyn TaesLookupPort,
    pub percent_of_base: &'a dyn PercentOfBaseLookupPort,
    pub market_segments: &'a dyn MarketSegmentCheckPort,
    pub revenue_centers: &'a dyn RevenueCenterCheckPort,
}

/// `ForecastThread.run()`.
pub fn run_forecast(params: &ForecastParams, ports: &ForecastPorts) -> Result<ForecastOutcome, ForecasterError> {
    // `if (mode == ForecastMode.ACTUAL) mode = ForecastMode.UPDATE_ACT;`
    let mode = if params.mode == ForecastMode::Actual {
        ForecastMode::UpdateAct
    } else {
        params.mode
    };

    let business_driver_set_id = ports.business_driver_set.business_driver_set_id_for_standard_set(params.standard_set_id)?;
    let business_driver_list = BusinessDriverList::new(ports.business_driver_set.load_business_driver_list(params.property_id, business_driver_set_id)?);

    let mut reader_writer = BusinessDriverReaderWriter::new(mode);

    process_business_drivers(
        &business_driver_list,
        &mut reader_writer,
        mode,
        params.start_date,
        params.end_date,
        params.business_driver_ids.as_deref(),
        params.property_id,
        params.business_driver_mode,
        ports,
    )?;

    match mode {
        ForecastMode::Rooms => check_market_segments(
            &mut reader_writer,
            &business_driver_list,
            ports.stat_reader,
            ports.stat_writer,
            ports.market_segments,
            params.property_id,
            params.start_date,
            params.end_date,
        )?,
        ForecastMode::Revenue => check_revenue_centers(
            &mut reader_writer,
            &business_driver_list,
            ports.stat_reader,
            ports.stat_writer,
            ports.revenue_centers,
            params.property_id,
            params.standard_set_id,
            params.start_date,
            params.end_date,
            params.period_start_year,
        )?,
        _ => {}
    }

    Ok(ForecastOutcome { success: true })
}

/// `ForecastThread.processKBIs(TDate startDate, TDate endDate)`.
#[allow(clippy::too_many_arguments)]
fn process_business_drivers(
    business_driver_list: &BusinessDriverList,
    reader_writer: &mut BusinessDriverReaderWriter,
    mode: ForecastMode,
    start_date: LocalDate,
    end_date: LocalDate,
    business_driver_ids: Option<&[BusinessDriverId]>,
    property_id: PropertyId,
    business_driver_mode: BusinessDriverMode,
    ports: &ForecastPorts,
) -> Result<(), ForecasterError> {
    let mut date = start_date;
    while date <= end_date {
        for business_driver in business_driver_list.iter() {
            if skip_if_business_driver_is_not_supposed_to_be_generated(business_driver, business_driver_ids) {
                continue;
            }

            let record = business_driver.record();
            // `ForecastMode.ACTUAL && kbi.getKBIType() == CALCULATED && kbi.getKBIType() ==
            // CALCULATED` is Java's literal (redundant-but-harmless) condition — ported as the
            // single check it actually reduces to.
            let should_process = match mode {
                ForecastMode::Rooms => record.is_rooms_business_driver,
                ForecastMode::Revenue => record.is_revenue_center_business_driver || record.is_dangling_business_driver(),
                ForecastMode::UpdateSys | ForecastMode::UpdateFst | ForecastMode::UpdateAct => {
                    matches!(record.business_driver_type, BusinessDriverType::Calculated | BusinessDriverType::PercentOfBase)
                }
                ForecastMode::Actual => record.business_driver_type == BusinessDriverType::Calculated,
            };

            if should_process {
                process_business_driver(business_driver, date, reader_writer, start_date, property_id, business_driver_mode, ports)?;
            }
        }
        date = date.plus_days(1);
    }
    Ok(())
}

/// `ForecastThread.skipIfKbiIsNotSupposedToBeGenerated`.
fn skip_if_business_driver_is_not_supposed_to_be_generated(business_driver: &BusinessDriver, business_driver_ids: Option<&[BusinessDriverId]>) -> bool {
    match business_driver_ids {
        Some(ids) => !ids.contains(&business_driver.record().id),
        None => false,
    }
}

/// `ForecastThread.processKBI(KBI kbi, TDate date)`.
fn process_business_driver(
    business_driver: &BusinessDriver,
    date: LocalDate,
    reader_writer: &mut BusinessDriverReaderWriter,
    range_start: LocalDate,
    property_id: PropertyId,
    business_driver_mode: BusinessDriverMode,
    ports: &ForecastPorts,
) -> Result<(), ForecasterError> {
    let day_of_week = java_day_of_week(date);
    let ctx = ComputeContext {
        property_id,
        business_driver_mode,
        stat_reader: ports.stat_reader,
        formula_ctx: ports.formula_ctx,
        stat_dispatch: ports.stat_dispatch,
        regression: ports.regression,
        taes: ports.taes,
        percent_of_base: ports.percent_of_base,
        business_driver_loader: ports.business_driver_loader,
        fny: ports.fny,
    };

    let value = reader_writer.read_business_driver_value(ports.stat_reader, business_driver, date, None, day_of_week, range_start, property_id, |value_type| {
        compute_business_driver_value(business_driver, date, value_type, &ctx)
    })?;

    reader_writer.write_business_driver_value(ports.stat_writer, ports.stat_reader, business_driver, date, value, None, property_id)
}

/// `ForecastThread.checkMarketSegments`.
#[allow(clippy::too_many_arguments)]
fn check_market_segments(
    reader_writer: &mut BusinessDriverReaderWriter,
    business_driver_list: &BusinessDriverList,
    stat_reader: &dyn BusinessDriverStatReaderPort,
    stat_writer: &dyn BusinessDriverStatWriterPort,
    market_segments: &dyn MarketSegmentCheckPort,
    property_id: PropertyId,
    start_date: LocalDate,
    end_date: LocalDate,
) -> Result<(), ForecasterError> {
    for row in market_segments.market_segments(property_id)? {
        let rooms_business_driver = business_driver_list.get(row.rooms_business_driver_id).ok_or_else(|| ForecasterError::DataAccess {
            message: format!("MarketSegment rooms business driver {} not found in the loaded business driver list", row.rooms_business_driver_id.uuid()),
        })?;
        // `arrivalsKBIID > 0 ? kbiList.getKBI(arrivalsKBIID) : null` — a configured id that isn't
        // in the loaded list also resolves to `null` in Java (a plain `Map` miss), so a missing
        // lookup collapses to `None` exactly like an unconfigured (`<= 0`) id.
        let arrivals_business_driver = row.arrivals_business_driver_id.and_then(|id| business_driver_list.get(id));
        let guests_business_driver = row.guests_business_driver_id.and_then(|id| business_driver_list.get(id));
        let departures_business_driver = row.departures_business_driver_id.and_then(|id| business_driver_list.get(id));

        let mut date = start_date;
        while date <= end_date {
            let yesterday = date.plus_days(-1);

            let rooms = stat_reader.read_business_driver_stat_data(row.rooms_business_driver_id, date, property_id)?.fst_value().unwrap_or(0.0);

            let mut yrooms = stat_reader.read_business_driver_override_value(row.rooms_business_driver_id, yesterday)?.unwrap_or(0.0);
            if yrooms == 0.0 {
                yrooms = stat_reader.read_business_driver_stat_data(row.rooms_business_driver_id, yesterday, property_id)?.fst_value().unwrap_or(yrooms);
            }

            let mut guests = read_fst_value_or_zero(stat_reader, row.guests_business_driver_id, date, property_id)?;
            let mut arrivals = read_fst_value_or_zero(stat_reader, row.arrivals_business_driver_id, date, property_id)?;
            let mut departs = read_fst_value_or_zero(stat_reader, row.departures_business_driver_id, date, property_id)?;

            if arrivals > rooms {
                arrivals = rooms;
                departs = yrooms - rooms + arrivals;
            }

            if departs < 0.0 {
                arrivals += rooms - yrooms;
                departs = yrooms - rooms + arrivals;

                reader_writer.write_business_driver_value(stat_writer, stat_reader, rooms_business_driver, date, Some(rooms), Some(BusinessDriverValueType::Forecasted), property_id)?;

                if let Some(arrivals_business_driver) = arrivals_business_driver {
                    reader_writer.write_business_driver_value(stat_writer, stat_reader, arrivals_business_driver, date, Some(arrivals), Some(BusinessDriverValueType::Forecasted), property_id)?;
                }
            }

            if guests < rooms {
                if let Some(guests_business_driver) = guests_business_driver {
                    guests = rooms;
                    reader_writer.write_business_driver_value(stat_writer, stat_reader, guests_business_driver, date, Some(guests), Some(BusinessDriverValueType::Forecasted), property_id)?;
                }
            }

            if let Some(departures_business_driver) = departures_business_driver {
                reader_writer.write_business_driver_value(stat_writer, stat_reader, departures_business_driver, date, Some(departs), Some(BusinessDriverValueType::Forecasted), property_id)?;
            }

            date = date.plus_days(1);
        }
    }

    Ok(())
}

fn read_fst_value_or_zero(
    stat_reader: &dyn BusinessDriverStatReaderPort,
    business_driver_id: Option<BusinessDriverId>,
    date: LocalDate,
    property_id: PropertyId,
) -> Result<f64, ForecasterError> {
    match business_driver_id {
        Some(id) => Ok(stat_reader.read_business_driver_stat_data(id, date, property_id)?.fst_value().unwrap_or(0.0)),
        None => Ok(0.0),
    }
}

/// `ForecastThread.checkRevenueCenters`.
#[allow(clippy::too_many_arguments)]
fn check_revenue_centers(
    reader_writer: &mut BusinessDriverReaderWriter,
    business_driver_list: &BusinessDriverList,
    stat_reader: &dyn BusinessDriverStatReaderPort,
    stat_writer: &dyn BusinessDriverStatWriterPort,
    revenue_centers: &dyn RevenueCenterCheckPort,
    property_id: PropertyId,
    standard_set_id: StandardSetId,
    start_date: LocalDate,
    end_date: LocalDate,
    period_start_year: i32,
) -> Result<(), ForecasterError> {
    let years = [period_start_year - 1, period_start_year, period_start_year + 1];

    for row in revenue_centers.revenue_center_business_drivers(property_id, standard_set_id)? {
        let business_driver = business_driver_list.get(row.business_driver_id).ok_or_else(|| ForecasterError::DataAccess {
            message: format!("RevenueCenterPeriod business driver {} not found in the loaded business driver list", row.business_driver_id.uuid()),
        })?;

        if let Some(calendar_plan_id) = row.calendar_plan_id {
            if let Some(plan) = revenue_centers.calendar_plan(calendar_plan_id)? {
                let calendar_dates = revenue_centers.calendar_plan_dates(calendar_plan_id)?;

                let mut date = start_date;
                while date <= end_date {
                    let mut in_closed_range = false;
                    'ranges: for range in &calendar_dates {
                        for &year in &years {
                            if range.contains_in_year(date, year) {
                                in_closed_range = true;
                                break 'ranges;
                            }
                        }
                    }

                    let day_index = (java_day_of_week(date) - 1) as usize;
                    if in_closed_range || !plan.days_open[day_index] {
                        reader_writer.write_business_driver_value(stat_writer, stat_reader, business_driver, date, Some(0.0), Some(BusinessDriverValueType::Forecasted), property_id)?;
                    }

                    date = date.plus_days(1);
                }
            }
        }

        // `RevenueCenterPeriodDay`: zeroes out the *first* date in range matching a closed
        // `DayNo` (`break` inside the Java `for (TDate date = ...)` loop exits after one write,
        // not every matching date in the range) — a Java quirk, ported verbatim rather than
        // "fixed" into zeroing every occurrence.
        for (day_no, is_open) in revenue_centers.revenue_center_period_days(row.revenue_center_period_standard_set_id)? {
            if !is_open {
                let mut date = start_date;
                while date <= end_date {
                    if java_day_of_week(date) == day_no {
                        reader_writer.write_business_driver_value(stat_writer, stat_reader, business_driver, date, Some(0.0), Some(BusinessDriverValueType::Forecasted), property_id)?;
                        break;
                    }
                    date = date.plus_days(1);
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ids::{BusinessDriverSetId, CalendarPlanId, EnvironmentId, RevenueCenterPeriodId, RevenueCenterPeriodStandardSetId, SeasonId};
    use crate::engine::ports::{CalendarPlan, CalendarPlanDateRange, MarketSegmentRow, RevenueCenterBusinessDriverRow};
    use crate::io::BusinessDriverStatData;
    use crate::business_driver::{BusinessDriverRecord, BusinessDriverType};
    use ids::{BusinessDriverConfigId};
    use std::cell::RefCell;
    use std::collections::HashMap;

    fn record(id: u128, business_driver_type: BusinessDriverType, is_rooms: bool, is_revenue: bool) -> BusinessDriverRecord {
        BusinessDriverRecord {
            id: BusinessDriverId::from_u128(id),
            property_id: PropertyId::from_u128(1),
            name: format!("K{id}"),
            code: format!("K{id}"),
            business_driver_config_id: BusinessDriverConfigId::from_u128(1),
            business_driver_type,
            primary: false,
            is_rooms_business_driver: is_rooms,
            is_revenue_center_business_driver: is_revenue,
            is_departures_business_driver: false,
            days_open: HashMap::new(),
        }
    }

    struct FakeStore {
        stat_data: RefCell<HashMap<(BusinessDriverId, LocalDate), BusinessDriverStatData>>,
        overrides: HashMap<(BusinessDriverId, LocalDate), f64>,
        written: RefCell<Vec<BusinessDriverStatData>>,
    }

    impl FakeStore {
        fn new() -> Self {
            FakeStore {
                stat_data: RefCell::new(HashMap::new()),
                overrides: HashMap::new(),
                written: RefCell::new(vec![]),
            }
        }

        fn with_fst(self, business_driver_id: u128, date: LocalDate, value: f64) -> Self {
            let mut data = BusinessDriverStatData::new(BusinessDriverId::from_u128(business_driver_id), date);
            data.set_fst_value(Some(value));
            self.stat_data.borrow_mut().insert((BusinessDriverId::from_u128(business_driver_id), date), data);
            self
        }
    }

    impl BusinessDriverStatReaderPort for FakeStore {
        fn read_business_driver_stat_data(&self, business_driver_id: BusinessDriverId, date: LocalDate, _property_id: PropertyId) -> Result<BusinessDriverStatData, ForecasterError> {
            Ok(self
                .stat_data
                .borrow()
                .get(&(business_driver_id, date))
                .copied()
                .unwrap_or_else(|| BusinessDriverStatData::new(business_driver_id, date)))
        }

        fn read_business_driver_override_value(&self, business_driver_id: BusinessDriverId, date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(self.overrides.get(&(business_driver_id, date)).copied())
        }
    }

    impl BusinessDriverStatWriterPort for FakeStore {
        fn write_business_driver_stat_data(&self, data: &BusinessDriverStatData, _property_id: PropertyId) -> Result<(), ForecasterError> {
            self.written.borrow_mut().push(*data);
            self.stat_data.borrow_mut().insert((data.business_driver_id, data.date), *data);
            Ok(())
        }
    }

    fn business_driver_list_with(records: Vec<BusinessDriverRecord>) -> BusinessDriverList {
        BusinessDriverList::new(records.into_iter().map(BusinessDriver::Input).collect())
    }

    struct FakeMarketSegments(Vec<MarketSegmentRow>);
    impl MarketSegmentCheckPort for FakeMarketSegments {
        fn market_segments(&self, _property_id: PropertyId) -> Result<Vec<MarketSegmentRow>, ForecasterError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn market_segments_caps_arrivals_at_rooms_without_touching_departures_when_nonnegative() {
        // rooms=10 today, yesterday's rooms(fallback FstValue)=8; arrivals read as 15 (> rooms)
        // forces arrivals down to 10 and recomputes departs = yrooms - rooms + arrivals =
        // 8-10+10=8, which is >= 0 so the "departs < 0" rewrite branch never fires.
        let date = LocalDate::of(2026, 1, 5);
        let yesterday = date.plus_days(-1);
        let store = FakeStore::new()
            .with_fst(1, date, 10.0)
            .with_fst(1, yesterday, 8.0)
            .with_fst(3, date, 15.0)
            .with_fst(4, date, 3.0);

        let business_driver_list = business_driver_list_with(vec![
            record(1, BusinessDriverType::Input, true, false),
            record(3, BusinessDriverType::Input, false, false),
            record(4, BusinessDriverType::Input, false, false),
        ]);

        let market_segments = FakeMarketSegments(vec![MarketSegmentRow {
            rooms_business_driver_id: BusinessDriverId::from_u128(1),
            arrivals_business_driver_id: Some(BusinessDriverId::from_u128(3)),
            guests_business_driver_id: None,
            departures_business_driver_id: Some(BusinessDriverId::from_u128(4)),
        }]);

        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Rooms);
        check_market_segments(&mut reader_writer, &business_driver_list, &store, &store, &market_segments, PropertyId::from_u128(1), date, date).unwrap();

        // rooms/arrivals are only re-written inside the `departs < 0.0` branch, which doesn't
        // fire here (recomputed departs = 8-10+10 = 8 >= 0) — but the departures business driver's write at
        // the bottom of `checkMarketSegments` is unconditional whenever a departures business driver exists,
        // so it still gets the recapped value (8.0).
        let written = store.written.borrow();
        assert!(written.iter().all(|d| d.business_driver_id != BusinessDriverId::from_u128(1) && d.business_driver_id != BusinessDriverId::from_u128(3)));
        let departs_write = written.iter().find(|d| d.business_driver_id == BusinessDriverId::from_u128(4)).unwrap();
        assert_eq!(departs_write.fst_value(), Some(8.0));
    }

    #[test]
    fn market_segments_rewrites_rooms_and_arrivals_when_departures_go_negative() {
        // rooms=5, yesterday's rooms=10 (yrooms), arrivals=5, departs stored as -20 so the
        // "departs < 0" branch fires: arrivals += (rooms - yrooms) = 5 + (5-10) = 0, departs =
        // yrooms - rooms + arrivals = 10-5+0=5, and roomsKBI/arrivalsKBI get rewritten.
        let date = LocalDate::of(2026, 1, 5);
        let yesterday = date.plus_days(-1);
        let store = FakeStore::new()
            .with_fst(1, date, 5.0)
            .with_fst(1, yesterday, 10.0)
            .with_fst(3, date, 5.0)
            .with_fst(4, date, -20.0);

        let business_driver_list = business_driver_list_with(vec![
            record(1, BusinessDriverType::Input, true, false),
            record(3, BusinessDriverType::Input, false, false),
            record(4, BusinessDriverType::Input, false, false),
        ]);

        let market_segments = FakeMarketSegments(vec![MarketSegmentRow {
            rooms_business_driver_id: BusinessDriverId::from_u128(1),
            arrivals_business_driver_id: Some(BusinessDriverId::from_u128(3)),
            guests_business_driver_id: None,
            departures_business_driver_id: Some(BusinessDriverId::from_u128(4)),
        }]);

        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Rooms);
        check_market_segments(&mut reader_writer, &business_driver_list, &store, &store, &market_segments, PropertyId::from_u128(1), date, date).unwrap();

        let written = store.written.borrow();
        let rooms_write = written.iter().find(|d| d.business_driver_id == BusinessDriverId::from_u128(1)).unwrap();
        let arrivals_write = written.iter().find(|d| d.business_driver_id == BusinessDriverId::from_u128(3)).unwrap();
        assert_eq!(rooms_write.fst_value(), Some(5.0));
        assert_eq!(arrivals_write.fst_value(), Some(0.0));
    }

    struct FakeRevenueCenters {
        rows: Vec<RevenueCenterBusinessDriverRow>,
        plan: Option<CalendarPlan>,
        dates: Vec<CalendarPlanDateRange>,
        period_days: Vec<(i32, bool)>,
    }

    impl RevenueCenterCheckPort for FakeRevenueCenters {
        fn revenue_center_business_drivers(&self, _property_id: PropertyId, _standard_set_id: StandardSetId) -> Result<Vec<RevenueCenterBusinessDriverRow>, ForecasterError> {
            Ok(self.rows.clone())
        }

        fn calendar_plan(&self, _calendar_plan_id: CalendarPlanId) -> Result<Option<CalendarPlan>, ForecasterError> {
            Ok(self.plan)
        }

        fn calendar_plan_dates(&self, _calendar_plan_id: CalendarPlanId) -> Result<Vec<CalendarPlanDateRange>, ForecasterError> {
            Ok(self.dates.clone())
        }

        fn revenue_center_period_days(&self, _revenue_center_period_standard_set_id: RevenueCenterPeriodStandardSetId) -> Result<Vec<(i32, bool)>, ForecasterError> {
            Ok(self.period_days.clone())
        }
    }

    #[test]
    fn revenue_centers_zeroes_dates_inside_the_closed_calendar_range() {
        // A calendar plan closed Jan 1-10 every year, all days otherwise open; Jan 5 falls inside
        // the closed range and should get zeroed even though its day-of-week is "open".
        let date = LocalDate::of(2026, 1, 5);
        let store = FakeStore::new();

        let business_driver_list = business_driver_list_with(vec![record(9, BusinessDriverType::Input, false, true)]);

        let revenue_centers = FakeRevenueCenters {
            rows: vec![RevenueCenterBusinessDriverRow {
                business_driver_id: BusinessDriverId::from_u128(9),
                revenue_center_period_standard_set_id: RevenueCenterPeriodStandardSetId::from_u128(1),
                calendar_plan_id: Some(CalendarPlanId::from_u128(42)),
            }],
            plan: Some(CalendarPlan { days_open: [true; 7] }),
            dates: vec![CalendarPlanDateRange {
                start_month: 1,
                start_day: 1,
                end_month: 1,
                end_day: 10,
            }],
            period_days: vec![],
        };

        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Revenue);
        check_revenue_centers(
            &mut reader_writer,
            &business_driver_list,
            &store,
            &store,
            &revenue_centers,
            PropertyId::from_u128(1),
            StandardSetId::from_u128(1),
            date,
            date,
            2026,
        )
        .unwrap();

        let written = store.written.borrow();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].fst_value(), Some(0.0));
        assert_eq!(written[0].adj_value(), Some(0.0));
    }

    #[test]
    fn revenue_centers_period_day_quirk_only_zeroes_the_first_matching_date() {
        // `RevenueCenterPeriodDay` with DayNo=2 (Monday, Java's Sun=1..Sat=7 convention) closed;
        // the date range spans two Mondays, but Java's `break` after the first write means only
        // the first Monday gets zeroed — ported verbatim, not "fixed" to zero every occurrence.
        let first_monday = LocalDate::of(2026, 1, 5);
        let second_monday = first_monday.plus_days(7);
        let store = FakeStore::new();

        let business_driver_list = business_driver_list_with(vec![record(9, BusinessDriverType::Input, false, true)]);

        let revenue_centers = FakeRevenueCenters {
            rows: vec![RevenueCenterBusinessDriverRow {
                business_driver_id: BusinessDriverId::from_u128(9),
                revenue_center_period_standard_set_id: RevenueCenterPeriodStandardSetId::from_u128(1),
                calendar_plan_id: None,
            }],
            plan: None,
            dates: vec![],
            period_days: vec![(2, false)],
        };

        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Revenue);
        check_revenue_centers(
            &mut reader_writer,
            &business_driver_list,
            &store,
            &store,
            &revenue_centers,
            PropertyId::from_u128(1),
            StandardSetId::from_u128(1),
            first_monday,
            second_monday,
            2026,
        )
        .unwrap();

        let written = store.written.borrow();
        assert_eq!(written.len(), 1, "only the first matching Monday should be zeroed, matching Java's break");
    }

    // --- run_forecast / process_business_drivers / process_business_driver -----------------------------------------

    use crate::analyzers::{BusinessDriverStatSnapshot, PercentOfBaseLookupPort, RegressionLookupPort, StatisticalDispatch, TaesLookupPort};
    use crate::formula::MarketSegmentType;
    use crate::io::{FinancialYearPeriodPort, FnyPeriod, BusinessDriverLoaderPort};
    use crate::business_driver::CalculatedBusinessDriverData;
    use ids::BusinessDriverId as Kid;

    /// No-op stand-ins for the port traits `compute_business_driver_value` only reaches for `Statistical`/
    /// `PercentOfBase` business drivers or formula functions that hit the network — none of which these tests
    /// exercise (every business driver here is `Input` or a formula-less `Calculated`).
    struct Noop;

    impl FormulaContext for Noop {
        fn business_driver_id_for_code(&self, _code: &str) -> Result<Option<Kid>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_stat_value(&self, _business_driver_id: Kid, _date: LocalDate, _value_type: BusinessDriverValueType) -> Result<f64, ForecasterError> {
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
        fn past_average(&self, _business_driver_id: Kid, _number_data_points: i32, _date: LocalDate) -> Result<f64, ForecasterError> {
            Ok(0.0)
        }
    }

    impl StatisticalDispatch for Noop {
        fn absolute_day_index(&self, _date: LocalDate) -> Result<usize, ForecasterError> {
            Ok(0)
        }
    }

    impl RegressionLookupPort for Noop {
        fn days_out(&self) -> Result<i32, ForecasterError> {
            Ok(0)
        }
        fn find_season_id(&self, _date: LocalDate) -> Result<Option<SeasonId>, ForecasterError> {
            Ok(None)
        }
        fn find_environment_id(&self, _business_driver_id: Kid, _date: LocalDate, _actual_env: bool) -> Result<Option<EnvironmentId>, ForecasterError> {
            Ok(None)
        }
        fn is_global_environment(&self, _date: LocalDate) -> Result<bool, ForecasterError> {
            Ok(false)
        }
        fn ignore_environment_dow(&self, _environment_id: EnvironmentId) -> Result<bool, ForecasterError> {
            Ok(false)
        }
        fn min_stat_date(&self, _business_driver_id: Kid) -> Result<LocalDate, ForecasterError> {
            Ok(LocalDate::of(2020, 1, 1))
        }
        fn read_business_driver_stat_value(&self, _business_driver_id: Kid, _date: LocalDate, _value_type: Option<BusinessDriverValueType>) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_value(&self, _business_driver_id: Kid, _date: LocalDate, _value_type: BusinessDriverValueType) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_override_value(&self, _business_driver_id: Kid, _date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
        fn read_business_driver_stat_data(&self, _business_driver_id: Kid, _date: LocalDate) -> Result<BusinessDriverStatSnapshot, ForecasterError> {
            Ok(BusinessDriverStatSnapshot { est: None, adj: None, act: None, fst: None })
        }
        fn is_taes_business_driver(&self, _business_driver_id: Kid, _date: LocalDate) -> Result<bool, ForecasterError> {
            Ok(false)
        }
        fn is_actual_mode(&self) -> bool {
            false
        }
    }

    impl TaesLookupPort for Noop {
        fn recent_actuals(&self, _business_driver_id: Kid, _property_id: PropertyId, _requested_date: LocalDate) -> Result<Option<(Vec<i32>, LocalDate)>, ForecasterError> {
            Ok(None)
        }
        fn should_log_taes_calculation(&self) -> bool {
            false
        }
        fn insert_taes_calculation_log(&self, _business_driver_id: Kid, _date: LocalDate, _message: &str) {}
    }

    impl PercentOfBaseLookupPort for Noop {
        fn read_base_business_driver_value(&self, _base_business_driver_id: Kid, _date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
    }

    impl BusinessDriverLoaderPort for Noop {
        fn rooms_and_departures_flags(&self, _business_driver_id: Kid) -> Result<(bool, bool), ForecasterError> {
            Ok((false, false))
        }
        fn revenue_center_period_id(&self, _business_driver_id: Kid) -> Result<Option<RevenueCenterPeriodId>, ForecasterError> {
            Ok(None)
        }
        fn days_open(&self, _property_id: PropertyId, _period_id: RevenueCenterPeriodId, _standard_set_id: StandardSetId) -> Result<HashMap<i32, bool>, ForecasterError> {
            Ok(HashMap::new())
        }
        fn load_business_driver_percents(&self, _business_driver_id: Kid, _business_driver_config_id: BusinessDriverConfigId, _business_driver_mode_code: &str) -> Result<Vec<crate::analyzers::BusinessDriverPercent>, ForecasterError> {
            Ok(vec![])
        }
    }

    impl FinancialYearPeriodPort for Noop {
        fn fny_period(&self, _date: LocalDate) -> Result<Option<FnyPeriod>, ForecasterError> {
            Ok(None)
        }
        fn financial_year_period_count(&self) -> Result<i32, ForecasterError> {
            Ok(0)
        }
    }

    struct FakeBusinessDriverSet {
        business_driver_set_id: BusinessDriverSetId,
        business_drivers: Vec<BusinessDriver>,
    }

    impl BusinessDriverSetPort for FakeBusinessDriverSet {
        fn business_driver_set_id_for_standard_set(&self, _standard_set_id: StandardSetId) -> Result<BusinessDriverSetId, ForecasterError> {
            Ok(self.business_driver_set_id)
        }
        fn load_business_driver_list(&self, _property_id: PropertyId, _business_driver_set_id: BusinessDriverSetId) -> Result<Vec<BusinessDriver>, ForecasterError> {
            Ok(self.business_drivers.clone())
        }
    }

    fn calculated(id: u128, is_rooms: bool, is_revenue: bool) -> BusinessDriver {
        BusinessDriver::Calculated(CalculatedBusinessDriverData {
            base: record(id, BusinessDriverType::Calculated, is_rooms, is_revenue),
            formula_text: None,
        })
    }

    fn business_driver_list_with_business_drivers(business_drivers: Vec<BusinessDriver>) -> BusinessDriverList {
        BusinessDriverList::new(business_drivers)
    }

    #[test]
    fn skip_respects_an_optional_business_driver_id_filter() {
        let business_driver = BusinessDriver::Input(record(1, BusinessDriverType::Input, false, false));
        assert!(!skip_if_business_driver_is_not_supposed_to_be_generated(&business_driver, None));
        assert!(!skip_if_business_driver_is_not_supposed_to_be_generated(&business_driver, Some(&[BusinessDriverId::from_u128(1), BusinessDriverId::from_u128(2)])));
        assert!(skip_if_business_driver_is_not_supposed_to_be_generated(&business_driver, Some(&[BusinessDriverId::from_u128(2)])));
    }

    #[allow(clippy::too_many_arguments)]
    fn ports<'a>(
        stat_reader: &'a FakeStore,
        stat_writer: &'a FakeStore,
        market_segments: &'a FakeMarketSegments,
        revenue_centers: &'a FakeRevenueCenters,
        noop: &'a Noop,
    ) -> ForecastPorts<'a> {
        ForecastPorts {
            business_driver_set: noop_business_driver_set(),
            stat_reader,
            stat_writer,
            business_driver_loader: noop,
            fny: noop,
            formula_ctx: noop,
            stat_dispatch: noop,
            regression: noop,
            taes: noop,
            percent_of_base: noop,
            market_segments,
            revenue_centers,
        }
    }

    fn noop_business_driver_set() -> &'static FakeBusinessDriverSet {
        // Only needed by `run_forecast`, not `process_business_drivers` — leaked once per test binary is fine.
        Box::leak(Box::new(FakeBusinessDriverSet { business_driver_set_id: BusinessDriverSetId::from_u128(1), business_drivers: vec![] }))
    }

    fn empty_market_segments() -> FakeMarketSegments {
        FakeMarketSegments(vec![])
    }

    fn empty_revenue_centers() -> FakeRevenueCenters {
        FakeRevenueCenters { rows: vec![], plan: None, dates: vec![], period_days: vec![] }
    }

    #[test]
    fn process_business_drivers_rooms_mode_only_processes_rooms_business_drivers() {
        let date = LocalDate::of(2026, 1, 5);
        let store = FakeStore::new();
        let noop = Noop;
        let market_segments = empty_market_segments();
        let revenue_centers = empty_revenue_centers();
        let p = ports(&store, &store, &market_segments, &revenue_centers, &noop);

        let business_driver_list = business_driver_list_with(vec![
            record(1, BusinessDriverType::Input, true, false),
            record(2, BusinessDriverType::Input, false, false),
        ]);
        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Rooms);

        process_business_drivers(&business_driver_list, &mut reader_writer, ForecastMode::Rooms, date, date, None, PropertyId::from_u128(1), BusinessDriverMode::Labor, &p).unwrap();

        let written = store.written.borrow();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].business_driver_id, BusinessDriverId::from_u128(1));
    }

    #[test]
    fn process_business_drivers_revenue_mode_includes_dangling_business_drivers() {
        let date = LocalDate::of(2026, 1, 5);
        let store = FakeStore::new();
        let noop = Noop;
        let market_segments = empty_market_segments();
        let revenue_centers = empty_revenue_centers();
        let p = ports(&store, &store, &market_segments, &revenue_centers, &noop);

        let business_driver_list = business_driver_list_with(vec![
            record(1, BusinessDriverType::Input, false, true),  // revenue-center business driver
            record(2, BusinessDriverType::Input, false, false), // dangling (neither rooms nor revenue)
            record(3, BusinessDriverType::Input, true, false),  // rooms-only: excluded
        ]);
        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Revenue);

        process_business_drivers(&business_driver_list, &mut reader_writer, ForecastMode::Revenue, date, date, None, PropertyId::from_u128(1), BusinessDriverMode::Labor, &p).unwrap();

        let written = store.written.borrow();
        let processed: std::collections::HashSet<BusinessDriverId> = written.iter().map(|d| d.business_driver_id).collect();
        assert_eq!(processed, std::collections::HashSet::from([BusinessDriverId::from_u128(1), BusinessDriverId::from_u128(2)]));
    }

    #[test]
    fn process_business_drivers_update_modes_process_calculated_and_percent_of_base_only() {
        let date = LocalDate::of(2026, 1, 5);
        let noop = Noop;
        let market_segments = empty_market_segments();
        let revenue_centers = empty_revenue_centers();

        let business_driver_list = business_driver_list_with_business_drivers(vec![
            calculated(1, false, false),
            BusinessDriver::PercentOfBase(crate::business_driver::PercentOfBaseBusinessDriverData {
                base: record(2, BusinessDriverType::PercentOfBase, false, false),
                base_business_driver_id: None,
            }),
            BusinessDriver::Input(record(3, BusinessDriverType::Input, false, false)),
        ]);

        for mode in [ForecastMode::UpdateSys, ForecastMode::UpdateFst, ForecastMode::UpdateAct] {
            let store = FakeStore::new();
            let p = ports(&store, &store, &market_segments, &revenue_centers, &noop);
            let mut reader_writer = BusinessDriverReaderWriter::new(mode);
            process_business_drivers(&business_driver_list, &mut reader_writer, mode, date, date, None, PropertyId::from_u128(1), BusinessDriverMode::Labor, &p).unwrap();
            let written = store.written.borrow();
            let processed: std::collections::HashSet<BusinessDriverId> = written.iter().map(|d| d.business_driver_id).collect();
            assert_eq!(processed, std::collections::HashSet::from([BusinessDriverId::from_u128(1), BusinessDriverId::from_u128(2)]), "mode {mode:?}");
        }
    }

    #[test]
    fn process_business_drivers_actual_mode_processes_only_calculated_not_percent_of_base() {
        // `ForecastThread.processKBIs`'s literal ACTUAL branch is only reachable by calling this
        // function directly with `mode == Actual` — `run_forecast` always normalizes ACTUAL to
        // UPDATE_ACT before this point, matching Java's `if (mode == ACTUAL) mode = UPDATE_ACT`.
        let date = LocalDate::of(2026, 1, 5);
        let store = FakeStore::new();
        let noop = Noop;
        let market_segments = empty_market_segments();
        let revenue_centers = empty_revenue_centers();
        let p = ports(&store, &store, &market_segments, &revenue_centers, &noop);

        let business_driver_list = business_driver_list_with_business_drivers(vec![
            calculated(1, false, false),
            BusinessDriver::PercentOfBase(crate::business_driver::PercentOfBaseBusinessDriverData {
                base: record(2, BusinessDriverType::PercentOfBase, false, false),
                base_business_driver_id: None,
            }),
        ]);
        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Actual);

        process_business_drivers(&business_driver_list, &mut reader_writer, ForecastMode::Actual, date, date, None, PropertyId::from_u128(1), BusinessDriverMode::Labor, &p).unwrap();

        let written = store.written.borrow();
        let processed: Vec<BusinessDriverId> = written.iter().map(|d| d.business_driver_id).collect();
        assert_eq!(processed, vec![BusinessDriverId::from_u128(1)]);
    }

    #[test]
    fn process_business_drivers_respects_the_business_driver_id_filter() {
        let date = LocalDate::of(2026, 1, 5);
        let store = FakeStore::new();
        let noop = Noop;
        let market_segments = empty_market_segments();
        let revenue_centers = empty_revenue_centers();
        let p = ports(&store, &store, &market_segments, &revenue_centers, &noop);

        let business_driver_list = business_driver_list_with(vec![record(1, BusinessDriverType::Input, true, false), record(2, BusinessDriverType::Input, true, false)]);
        let mut reader_writer = BusinessDriverReaderWriter::new(ForecastMode::Rooms);

        process_business_drivers(
            &business_driver_list,
            &mut reader_writer,
            ForecastMode::Rooms,
            date,
            date,
            Some(&[BusinessDriverId::from_u128(2)]),
            PropertyId::from_u128(1),
            BusinessDriverMode::Labor,
            &p,
        )
        .unwrap();

        let written = store.written.borrow();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].business_driver_id, BusinessDriverId::from_u128(2));
    }

    #[test]
    fn run_forecast_normalizes_actual_mode_and_returns_success() {
        let date = LocalDate::of(2026, 1, 5);
        let store = FakeStore::new();
        let noop = Noop;
        let market_segments = empty_market_segments();
        let revenue_centers = empty_revenue_centers();
        let business_driver_set = FakeBusinessDriverSet {
            business_driver_set_id: BusinessDriverSetId::from_u128(7),
            business_drivers: vec![calculated(1, false, false)],
        };

        let params = ForecastParams {
            mode: ForecastMode::Actual,
            start_date: date,
            end_date: date,
            standard_set_id: StandardSetId::from_u128(1),
            property_id: PropertyId::from_u128(1),
            business_driver_mode: BusinessDriverMode::Labor,
            business_driver_ids: None,
            period_start_year: 2026,
        };
        let p = ForecastPorts {
            business_driver_set: &business_driver_set,
            stat_reader: &store,
            stat_writer: &store,
            business_driver_loader: &noop,
            fny: &noop,
            formula_ctx: &noop,
            stat_dispatch: &noop,
            regression: &noop,
            taes: &noop,
            percent_of_base: &noop,
            market_segments: &market_segments,
            revenue_centers: &revenue_centers,
        };

        let outcome = run_forecast(&params, &p).unwrap();
        assert_eq!(outcome, ForecastOutcome { success: true });

        // `ForecastMode::Actual` set act_value via the UPDATE_ACT-normalized reader/writer, not
        // the literal ACTUAL branch (which would also set act_value, so this only distinguishes
        // that *a* write happened; `process_kbis_actual_mode_*` above covers the mode-selection
        // difference directly).
        let written = store.written.borrow();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].act_value(), Some(0.0));
    }
}
