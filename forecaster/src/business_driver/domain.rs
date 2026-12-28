//! `KBI.java` + `InputKBI`/`CalculatedKBI`/`StatisticalKBI`/`PercentOfBaseKBI` — the domain
//! hierarchy collapsed into one `BusinessDriver` enum per `PLAN_FORECASTER.md` §2, dispatched via
//! `BusinessDriverType`/`BusinessDriver::business_driver_type` rather than `instanceof`.
//!
//! `KBI.computeValue()` (and the SQL-driven `load()`/`setRoomsFlags`/`setRevenueFlags`/
//! `loadDaysOpen`) are **not** ported here: every `computeValue` override does nothing but call a
//! method on `KBIReaderWriter` (`computeInputKBI`/`computeCalculatedKBI`/`computeStatisticalKBI`/
//! `computePercentOfBaseKBI`), which is the Phase 3 I/O boundary this crate hasn't built yet. What
//! *is* pure — `isEditableKBI`/`isDanglingKBI`/`isOpen` — is ported below and will back
//! `BusinessDriver::compute_value` once Phase 3/4 exist to drive it.

use std::collections::HashMap;

use crate::business_driver::{BusinessDriverType, StatBusinessDriver};
use ids::{BusinessDriverConfigId, BusinessDriverId, PropertyId};

/// Fields every `KBI` subtype carries — `KBI.java`'s protected fields (minus the two transient
/// `kbiReaderWriter`/`kbiList` collaborators, which belong to the I/O boundary, not the domain
/// record).
#[derive(Debug, Clone, PartialEq)]
pub struct BusinessDriverRecord {
    pub id: BusinessDriverId,
    pub property_id: PropertyId,
    pub name: String,
    pub code: String,
    pub business_driver_config_id: BusinessDriverConfigId,
    pub business_driver_type: BusinessDriverType,
    pub primary: bool,
    pub is_rooms_business_driver: bool,
    pub is_revenue_center_business_driver: bool,
    pub is_departures_business_driver: bool,
    /// `Map<Integer, Boolean> daysOpen` — keyed by `TDate.dayOfWeek()` (1-7), `true` unless a
    /// `RevenueCenterPeriodDay.IsOpen = false` row says otherwise for that day. Missing entries
    /// default to open, matching `daysOpen.getOrDefault(date.dayOfWeek(), true)`.
    pub days_open: HashMap<i32, bool>,
}

impl BusinessDriverRecord {
    /// `KBI.isOpen(TDate date)`.
    pub fn is_open(&self, day_of_week: i32) -> bool {
        *self.days_open.get(&day_of_week).unwrap_or(&true)
    }

    /// `KBI.isDanglingKBI()`.
    pub fn is_dangling_business_driver(&self) -> bool {
        !self.is_rooms_business_driver && !self.is_revenue_center_business_driver
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalculatedBusinessDriverData {
    pub base: BusinessDriverRecord,
    /// `CalculatedKBI.formulaText` — the raw formula source; parsed lazily into a `KBIFormula` in
    /// Java (`getFormula()`), left as the AST-building responsibility of Phase 3/4 call sites here.
    pub formula_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatisticalBusinessDriverData {
    pub base: BusinessDriverRecord,
    /// `StatisticalKBI.statDays` — always exactly 7 entries (one per day-of-week 1-7), each
    /// defaulted to `StatBusinessDriver::of_type(Regression)` when the DB didn't configure that day
    /// (`StatisticalKBI.load()`'s "make sure that all 7 days contain a valid object" pass).
    pub stat_days: [StatBusinessDriver; 7],
}

impl StatisticalBusinessDriverData {
    /// `StatisticalKBI.isTAESKBI(TDate date)`. `day_of_week` is 1-7 (Java `TDate.dayOfWeek()`
    /// convention), matching `statDays.get(date.dayOfWeek() - 1)`.
    pub fn is_taes_business_driver(&self, day_of_week: i32) -> bool {
        self.stat_days[(day_of_week - 1) as usize].stat_type == crate::business_driver::BusinessDriverStatType::Taes
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PercentOfBaseBusinessDriverData {
    pub base: BusinessDriverRecord,
    pub base_business_driver_id: Option<BusinessDriverId>,
}

/// `KBI` + its four subtypes, dispatched by `KBIType` instead of `instanceof`.
#[derive(Debug, Clone, PartialEq)]
pub enum BusinessDriver {
    Input(BusinessDriverRecord),
    Calculated(CalculatedBusinessDriverData),
    Statistical(StatisticalBusinessDriverData),
    PercentOfBase(PercentOfBaseBusinessDriverData),
}

impl BusinessDriver {
    pub fn record(&self) -> &BusinessDriverRecord {
        match self {
            BusinessDriver::Input(r) => r,
            BusinessDriver::Calculated(d) => &d.base,
            BusinessDriver::Statistical(d) => &d.base,
            BusinessDriver::PercentOfBase(d) => &d.base,
        }
    }

    /// `KBI.isEditableKBI()`:
    /// `kbiType == INPUT || ((isRoomsKBI || isRevenueCenterKBI) && !(this instanceof CalculatedKBI))`.
    pub fn is_editable_business_driver(&self) -> bool {
        let record = self.record();
        record.business_driver_type == BusinessDriverType::Input
            || ((record.is_rooms_business_driver || record.is_revenue_center_business_driver)
                && !matches!(self, BusinessDriver::Calculated(_)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::business_driver::{BusinessDriverStatType, StatOpType, StatRelatedBusinessDriver};

    fn record(business_driver_type: BusinessDriverType, is_rooms: bool, is_revenue: bool) -> BusinessDriverRecord {
        BusinessDriverRecord {
            id: BusinessDriverId::from_u128(1),
            property_id: PropertyId::from_u128(1),
            name: "Rooms".to_string(),
            code: "RMS".to_string(),
            business_driver_config_id: BusinessDriverConfigId::from_u128(1),
            business_driver_type,
            primary: false,
            is_rooms_business_driver: is_rooms,
            is_revenue_center_business_driver: is_revenue,
            is_departures_business_driver: false,
            days_open: HashMap::new(),
        }
    }

    #[test]
    fn is_open_defaults_true_when_day_not_configured() {
        let r = record(BusinessDriverType::Input, false, false);
        assert!(r.is_open(3));
    }

    #[test]
    fn is_open_honors_explicit_closed_day() {
        let mut r = record(BusinessDriverType::Input, false, true);
        r.days_open.insert(3, false);
        assert!(!r.is_open(3));
        assert!(r.is_open(4));
    }

    #[test]
    fn is_dangling_business_driver_when_neither_rooms_nor_revenue() {
        assert!(record(BusinessDriverType::Input, false, false).is_dangling_business_driver());
        assert!(!record(BusinessDriverType::Input, true, false).is_dangling_business_driver());
        assert!(!record(BusinessDriverType::Input, false, true).is_dangling_business_driver());
    }

    #[test]
    fn input_business_driver_is_always_editable() {
        let business_driver = BusinessDriver::Input(record(BusinessDriverType::Input, false, false));
        assert!(business_driver.is_editable_business_driver());
    }

    #[test]
    fn calculated_business_driver_is_never_editable_even_if_rooms_or_revenue() {
        let business_driver = BusinessDriver::Calculated(CalculatedBusinessDriverData {
            base: record(BusinessDriverType::Calculated, true, false),
            formula_text: None,
        });
        assert!(!business_driver.is_editable_business_driver());
    }

    #[test]
    fn statistical_business_driver_is_editable_only_when_rooms_or_revenue() {
        let dangling = BusinessDriver::Statistical(StatisticalBusinessDriverData {
            base: record(BusinessDriverType::Statistical, false, false),
            stat_days: std::array::from_fn(|_| StatBusinessDriver::of_type(BusinessDriverStatType::Regression)),
        });
        assert!(!dangling.is_editable_business_driver());

        let rooms = BusinessDriver::Statistical(StatisticalBusinessDriverData {
            base: record(BusinessDriverType::Statistical, true, false),
            stat_days: std::array::from_fn(|_| StatBusinessDriver::of_type(BusinessDriverStatType::Regression)),
        });
        assert!(rooms.is_editable_business_driver());
    }

    #[test]
    fn is_taes_business_driver_checks_the_configured_day_of_week() {
        let mut stat_days: [StatBusinessDriver; 7] =
            std::array::from_fn(|_| StatBusinessDriver::of_type(BusinessDriverStatType::Regression));
        stat_days[2] = StatBusinessDriver::taes(BusinessDriverId::from_u128(7));
        let data = StatisticalBusinessDriverData {
            base: record(BusinessDriverType::Statistical, true, false),
            stat_days,
        };
        assert!(data.is_taes_business_driver(3));
        assert!(!data.is_taes_business_driver(1));
    }

    #[test]
    fn stat_related_business_driver_add_still_constructs() {
        // sanity check the imports above are actually exercised end-to-end
        let related = StatRelatedBusinessDriver::new(BusinessDriverId::from_u128(9), StatOpType::Add);
        assert_eq!(related.business_driver_id, BusinessDriverId::from_u128(9));
    }
}
