//! `KBIList.java` — the in-memory id-indexed collection `ForecastThread`/`checkMarketSegments`/
//! `checkRevenueCenters` all use (`kbiList.getKBI(kbiID)`). The DB load
//! (`KBIList.loadKBIs`/`KBI.createKBI`) is `BusinessDriverSetPort::load_business_driver_list` (`engine::ports`); this type
//! is purely the resulting collection, built once and indexed by id thereafter.
//!
//! `getKBI(String code)` (the code-keyed lookup) is not ported: nothing in `ForecastThread`'s own
//! code calls it — only `formula::context::FormulaContext::business_driver_id_for_code` needs a code-to-id
//! lookup, and that's a real implementation's concern (Phase 1's `PARITY_AUDIT.md` note on
//! `KBIList.getKBI(code)`'s SQL-fallback collapse already covers it).

use std::collections::HashMap;

use crate::business_driver::BusinessDriver;
use ids::BusinessDriverId;

pub struct BusinessDriverList {
    business_drivers: Vec<BusinessDriver>,
    by_id: HashMap<BusinessDriverId, usize>,
}

impl BusinessDriverList {
    /// `KBIList.addKBI`, applied to every row `BusinessDriverSetPort::load_business_driver_list` hands back.
    pub fn new(business_drivers: Vec<BusinessDriver>) -> Self {
        let by_id = business_drivers.iter().enumerate().map(|(i, business_driver)| (business_driver.record().id, i)).collect();
        BusinessDriverList { business_drivers, by_id }
    }

    /// `KBIList.getKBIIterator()`.
    pub fn iter(&self) -> impl Iterator<Item = &BusinessDriver> {
        self.business_drivers.iter()
    }

    /// `KBIList.getKBI(int kbiID)`.
    pub fn get(&self, business_driver_id: BusinessDriverId) -> Option<&BusinessDriver> {
        self.by_id.get(&business_driver_id).map(|&i| &self.business_drivers[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::business_driver::BusinessDriverType;
    use ids::{BusinessDriverConfigId, PropertyId};
    use std::collections::HashMap as Map;

    fn record(id: u128) -> crate::business_driver::BusinessDriverRecord {
        crate::business_driver::BusinessDriverRecord {
            id: BusinessDriverId::from_u128(id),
            property_id: PropertyId::from_u128(1),
            name: format!("Business driver {id}"),
            code: format!("K{id}"),
            business_driver_config_id: BusinessDriverConfigId::from_u128(1),
            business_driver_type: BusinessDriverType::Input,
            primary: false,
            is_rooms_business_driver: false,
            is_revenue_center_business_driver: false,
            is_departures_business_driver: false,
            days_open: Map::new(),
        }
    }

    #[test]
    fn looks_up_by_id_after_construction() {
        let list = BusinessDriverList::new(vec![BusinessDriver::Input(record(1)), BusinessDriver::Input(record(2))]);
        assert_eq!(list.get(BusinessDriverId::from_u128(2)).unwrap().record().code, "K2");
        assert!(list.get(BusinessDriverId::from_u128(99)).is_none());
    }

    #[test]
    fn iterates_in_insertion_order() {
        let list = BusinessDriverList::new(vec![BusinessDriver::Input(record(3)), BusinessDriver::Input(record(1))]);
        let codes: Vec<_> = list.iter().map(|k| k.record().code.clone()).collect();
        assert_eq!(codes, vec!["K3".to_string(), "K1".to_string()]);
    }
}
