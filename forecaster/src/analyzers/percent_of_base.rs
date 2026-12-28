//! `PercentOfBaseKBIAnalyzer.java` — computes a `PercentOfBaseKBI`'s value as
//! `baseKBI.value(date) * dayOfWeekPercent`. Note this class does **not** touch `FNYPeriod` (that
//! reference in `PLAN_FORECASTER.md`'s Phase 2 section pointed at the wrong class — confirmed by
//! reading the file directly; `FNYPeriod` only shows up in `KBICode.java`/`KBIReaderWriter.java`,
//! which are Phase 3 territory). The real I/O here is `LaborKBIReaderWriter.readKBIOverrideValue`/
//! `readKBIValue` (or, for the budget-mode branch, a recursive `KBI.computeValue` call) — modeled
//! behind `PercentOfBaseLookupPort` per the usual narrow-port treatment.
//!
//! Java's `computing` recursion guard only ever matters for the budget-mode branch's recursive
//! `baseKBI.computeValue(...)` call; since that branch collapses into `read_base_business_driver_value` here
//! (per the plan's "`LaborKBIReaderWriter` is the only concrete reader/writer" simplification),
//! there is no recursion left at this layer to guard, so the flag is dropped rather than ported.

use joda_rs::LocalDate;

use crate::engine::ForecasterError;
use ids::BusinessDriverId;

/// `KBIPercent.java` — one business driver's per-day-of-week percentages for a given period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusinessDriverPercent {
    pub business_driver_id: BusinessDriverId,
    pub period_no: i32,
    /// Index 0-6, matching `date.dayOfWeek() - 1` (Java `TDate.dayOfWeek()` returns 1-7 Sun-Sat).
    pub percents: [f64; 7],
}

impl BusinessDriverPercent {
    pub fn new(business_driver_id: BusinessDriverId, period_no: i32) -> Self {
        BusinessDriverPercent {
            business_driver_id,
            period_no,
            percents: [0.0; 7],
        }
    }

    pub fn percent(&self, day_no: usize) -> f64 {
        self.percents[day_no]
    }
}

/// See the module doc comment. `read_base_business_driver_value` collapses Java's mode-conditional read: for
/// `LaborKBIReaderWriter`, override-value-else-plain-value; the non-Labor branch (recursive
/// `baseKBI.computeValue(date, FORECASTED)`) isn't modeled separately since `LaborKBIReaderWriter`
/// is the only concrete reader/writer this engine ever runs with, per `PLAN_FORECASTER.md`.
pub trait PercentOfBaseLookupPort {
    fn read_base_business_driver_value(&self, base_business_driver_id: BusinessDriverId, date: LocalDate) -> Result<Option<f64>, ForecasterError>;
}

pub struct PercentOfBaseBusinessDriverAnalyzer;

impl PercentOfBaseBusinessDriverAnalyzer {
    /// `computeValue(TDate date, int periodNo)`. `day_of_week` is 1-7 (Java `TDate.dayOfWeek()`
    /// convention); `business_driver_code`/`business_driver_id`/`base_business_driver_id` mirror the `KBIComputeException` context Java
    /// attaches at each throw site.
    #[allow(clippy::too_many_arguments)]
    pub fn compute_value(
        port: &dyn PercentOfBaseLookupPort,
        business_driver_code: &str,
        business_driver_id: BusinessDriverId,
        base_business_driver_id: Option<BusinessDriverId>,
        percents: &BusinessDriverPercent,
        day_of_week: i32,
        date: LocalDate,
    ) -> Result<f64, ForecasterError> {
        let Some(base_business_driver_id) = base_business_driver_id else {
            return Ok(0.0);
        };

        if base_business_driver_id == business_driver_id {
            return Err(ForecasterError::BusinessDriverCompute {
                business_driver_code: business_driver_code.to_string(),
                message: "The base business driver cannot be the same as the Percent Of base business driver itself.".to_string(),
            });
        }

        // `dayOfWeek() - 1` indexing into the 0-6 percents array.
        let day_of_week_percent = percents.percent((day_of_week - 1) as usize) / 100.0;

        let day_value = port.read_base_business_driver_value(base_business_driver_id, date)?;

        Ok(match day_value {
            Some(v) => v * day_of_week_percent,
            None => 0.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakePort {
        value: Option<f64>,
    }

    impl PercentOfBaseLookupPort for FakePort {
        fn read_base_business_driver_value(&self, _base_business_driver_id: BusinessDriverId, _date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(self.value)
        }
    }

    fn percents_with(day_index: usize, value: f64) -> BusinessDriverPercent {
        let mut p = BusinessDriverPercent::new(BusinessDriverId::from_u128(2), 1);
        p.percents[day_index] = value;
        p
    }

    #[test]
    fn no_base_business_driver_returns_zero() {
        let port = FakePort { value: Some(100.0) };
        let percents = percents_with(0, 50.0);
        let result = PercentOfBaseBusinessDriverAnalyzer::compute_value(
            &port,
            "PCT",
            BusinessDriverId::from_u128(1),
            None,
            &percents,
            1,
            LocalDate::of(2026, 1, 4),
        )
        .unwrap();
        assert_eq!(result, 0.0);
    }

    #[test]
    fn base_business_driver_same_as_self_is_an_error() {
        let port = FakePort { value: Some(100.0) };
        let percents = percents_with(0, 50.0);
        let result = PercentOfBaseBusinessDriverAnalyzer::compute_value(
            &port,
            "PCT",
            BusinessDriverId::from_u128(1),
            Some(BusinessDriverId::from_u128(1)),
            &percents,
            1,
            LocalDate::of(2026, 1, 4),
        );
        assert!(matches!(result, Err(ForecasterError::BusinessDriverCompute { .. })));
    }

    #[test]
    fn applies_day_of_week_percent_to_base_value() {
        let port = FakePort { value: Some(200.0) };
        // Sunday (dayOfWeek() == 1) -> index 0.
        let percents = percents_with(0, 50.0);
        let result = PercentOfBaseBusinessDriverAnalyzer::compute_value(
            &port,
            "PCT",
            BusinessDriverId::from_u128(1),
            Some(BusinessDriverId::from_u128(2)),
            &percents,
            1,
            LocalDate::of(2026, 1, 4),
        )
        .unwrap();
        assert_eq!(result, 100.0);
    }

    #[test]
    fn missing_base_value_yields_zero() {
        let port = FakePort { value: None };
        let percents = percents_with(0, 50.0);
        let result = PercentOfBaseBusinessDriverAnalyzer::compute_value(
            &port,
            "PCT",
            BusinessDriverId::from_u128(1),
            Some(BusinessDriverId::from_u128(2)),
            &percents,
            1,
            LocalDate::of(2026, 1, 4),
        )
        .unwrap();
        assert_eq!(result, 0.0);
    }
}
