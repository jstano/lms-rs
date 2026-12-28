//! `StatKBIType.java`, `StatRelatedKBI.java`, `StatKBI.java` — per-day-of-week configuration of how
//! a `StatisticalKBI` computes its value: either TAES against one related business driver, or a regression
//! against a list of related business drivers (each `Independent`/`Add`/`Subtract`).

use ids::BusinessDriverId;
use crate::business_driver::StatOpType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BusinessDriverStatType {
    Taes,
    Regression,
}

impl BusinessDriverStatType {
    pub fn code(self) -> &'static str {
        match self {
            BusinessDriverStatType::Taes => "T",
            BusinessDriverStatType::Regression => "R",
        }
    }

    /// `StatKBIType.getValue(code)`. Returns `None` instead of throwing
    /// `IllegalArgumentException` on an unrecognized code.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "T" => Some(BusinessDriverStatType::Taes),
            "R" => Some(BusinessDriverStatType::Regression),
            _ => None,
        }
    }
}

/// `StatRelatedKBI.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatRelatedBusinessDriver {
    pub business_driver_id: BusinessDriverId,
    pub op_type: StatOpType,
}

impl StatRelatedBusinessDriver {
    pub fn new(business_driver_id: BusinessDriverId, op_type: StatOpType) -> Self {
        StatRelatedBusinessDriver { business_driver_id, op_type }
    }
}

/// `StatKBI.java` — one day-of-week's statistical configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatBusinessDriver {
    pub stat_type: BusinessDriverStatType,
    pub related_business_drivers: Vec<StatRelatedBusinessDriver>,
    /// Only meaningful when `stat_type == PastAverage` in the Java doc comment, but Java never
    /// actually sets a `PAST_AVERAGE` variant on `StatKBIType` (only `TAES`/`REGRESSION` exist) —
    /// `numberDataPoints` is dead state on this class. Kept for parity/documentation, unused.
    pub number_data_points: i32,
}

impl StatBusinessDriver {
    /// `StatKBI(StatKBIType type)`.
    pub fn of_type(stat_type: BusinessDriverStatType) -> Self {
        StatBusinessDriver {
            stat_type,
            related_business_drivers: Vec::new(),
            number_data_points: 0,
        }
    }

    /// `StatKBI(int kbiId)` — the TAES constructor: wraps a single related business driver as `Independent`.
    pub fn taes(business_driver_id: BusinessDriverId) -> Self {
        StatBusinessDriver {
            stat_type: BusinessDriverStatType::Taes,
            related_business_drivers: vec![StatRelatedBusinessDriver::new(business_driver_id, StatOpType::Independent)],
            number_data_points: 0,
        }
    }

    pub fn add_related_business_driver(&mut self, business_driver: StatRelatedBusinessDriver) {
        self.related_business_drivers.push(business_driver);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taes_constructor_wraps_single_independent_related_business_driver() {
        let stat = StatBusinessDriver::taes(BusinessDriverId::from_u128(42));
        assert_eq!(stat.stat_type, BusinessDriverStatType::Taes);
        assert_eq!(stat.related_business_drivers, vec![StatRelatedBusinessDriver::new(BusinessDriverId::from_u128(42), StatOpType::Independent)]);
    }

    #[test]
    fn business_driver_stat_type_round_trips() {
        for t in [BusinessDriverStatType::Taes, BusinessDriverStatType::Regression] {
            assert_eq!(BusinessDriverStatType::from_code(t.code()), Some(t));
        }
    }
}
