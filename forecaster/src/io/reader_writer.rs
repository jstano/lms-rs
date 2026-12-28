//! `KBIReaderWriter`/`LaborKBIReaderWriter`'s mode-dependent Forecast/Adjusted/Actual value
//! read/write selection logic (`readKBIValue`/`writeKBIValue`), on top of `BusinessDriverStatReaderPort`/
//! `BusinessDriverStatWriterPort`. `LaborKBIReaderWriter` is confirmed (Phase 2's audit note) to be the only
//! concrete `KBIReaderWriter` subtype this engine runs with, so its overrides are ported directly
//! rather than modeling an abstract base + one subclass.
//!
//! `KBI.computeValue(date, statType)` — the actual per-business-driver-type compute dispatch
//! (`BusinessDriver::compute_value`, Phase 4 territory since every Java override just delegates to a
//! `KBIReaderWriter` method) — is not implemented yet, so `read_business_driver_value` takes it as a `compute`
//! callback rather than calling into `BusinessDriver` directly. The in-memory `kbiValueMap` cache
//! (`getKBIStatData`/`putKBIStatData`) is modeled as a plain `HashMap` field, since this crate has
//! no request-scoped object to own it yet.

use std::collections::HashMap;

use joda_rs::LocalDate;

use crate::engine::ForecasterError;
use crate::io::{ForecastMode, BusinessDriverStatData};
use crate::business_driver::{BusinessDriver, BusinessDriverValueType, BusinessDriverType};
use ids::{BusinessDriverId, PropertyId};

pub struct BusinessDriverReaderWriter {
    forecast_mode: ForecastMode,
    default_value_type: BusinessDriverValueType,
    cache: HashMap<(BusinessDriverId, LocalDate), BusinessDriverStatData>,
}

impl BusinessDriverReaderWriter {
    /// `new LaborKBIReaderWriter(...)` — `defaultStatType` is derived from `forecastMode` in the
    /// Java constructor's if/else chain (`ForecastMode::default_value_type`).
    pub fn new(forecast_mode: ForecastMode) -> Self {
        BusinessDriverReaderWriter {
            forecast_mode,
            default_value_type: forecast_mode.default_value_type(),
            cache: HashMap::new(),
        }
    }

    fn cache_key(business_driver: &BusinessDriver, date: LocalDate) -> (BusinessDriverId, LocalDate) {
        (business_driver.record().id, date)
    }

    /// `getKBIStatData(KBI, TDate)` — cache-only lookup, no DB.
    fn cached(&self, business_driver: &BusinessDriver, date: LocalDate) -> Option<&BusinessDriverStatData> {
        self.cache.get(&Self::cache_key(business_driver, date))
    }

    /// `putKBIStatData`.
    fn put(&mut self, data: BusinessDriverStatData) {
        self.cache.insert((data.business_driver_id, data.date), data);
    }

    /// `LaborKBIReaderWriter.readKBIStatData(KBI, TDate)` — cache-then-DB read, caching the
    /// result. `BusinessDriverStatReaderPort::read_business_driver_stat_data` is `readKBIStatData(int kbiID, TDate date)`.
    fn read_business_driver_stat_data(
        &mut self,
        port: &dyn crate::io::BusinessDriverStatReaderPort,
        business_driver: &BusinessDriver,
        date: LocalDate,
        property_id: PropertyId,
    ) -> Result<BusinessDriverStatData, ForecasterError> {
        if let Some(data) = self.cached(business_driver, date) {
            return Ok(*data);
        }

        let data = port.read_business_driver_stat_data(business_driver.record().id, date, property_id)?;
        self.put(data);
        Ok(data)
    }

    /// `KBIReaderWriter.readKBIValue(KBI kbi, TDate date, KBIStatType statType)`.
    ///
    /// `day_of_week`/`range_start` stand in for `TDate.dayOfWeek()`/`getDates().getStartDate()`
    /// (`TDatePeriod`, not ported — Phase 4's orchestrator owns the actual date range). `compute`
    /// stands in for `kbi.computeValue(date, statType)`, which is itself a nullable `Double` in
    /// Java (`BusinessDriver::compute_value`, Phase 4's `engine::compute::compute_business_driver_value`, returns
    /// `Option<f64>` for exactly this reason — `RegressionAnalyzer`/`TAESAnalyzer` can genuinely
    /// return `null`/`None`, e.g. a mis-configured regression with zero independent variables). The
    /// return type here matches: `Option<f64>`, not `f64`, mirroring `readKBIValue`'s own nullable
    /// `Double` return.
    #[allow(clippy::too_many_arguments)]
    pub fn read_business_driver_value(
        &mut self,
        port: &dyn crate::io::BusinessDriverStatReaderPort,
        business_driver: &BusinessDriver,
        date: LocalDate,
        value_type: Option<BusinessDriverValueType>,
        day_of_week: i32,
        range_start: LocalDate,
        property_id: PropertyId,
        compute: impl FnOnce(BusinessDriverValueType) -> Result<Option<f64>, ForecasterError>,
    ) -> Result<Option<f64>, ForecasterError> {
        let value_type = value_type.unwrap_or(self.default_value_type);

        let mut result = self.cached(business_driver, date).and_then(|data| data.value(value_type));

        if result.is_none() && self.cached(business_driver, date).is_none() {
            let before_range = date < range_start;
            let needs_read = match self.forecast_mode {
                ForecastMode::UpdateSys | ForecastMode::UpdateFst => business_driver.is_editable_business_driver() || before_range,
                ForecastMode::UpdateAct => business_driver.is_editable_business_driver() || matches!(business_driver, BusinessDriver::Statistical(_)),
                ForecastMode::Revenue => business_driver.record().is_rooms_business_driver || before_range,
                ForecastMode::Rooms | ForecastMode::Actual => before_range,
            };

            if needs_read {
                let mut data = self.read_business_driver_stat_data(port, business_driver, date, property_id)?;

                result = match self.forecast_mode {
                    ForecastMode::UpdateSys => data.fst_value(),
                    ForecastMode::UpdateFst | ForecastMode::Revenue | ForecastMode::Rooms => data.adj_value(),
                    ForecastMode::UpdateAct => {
                        if data.act_value().is_none() {
                            data.set_act_value(Some(0.0));
                            self.put(data);
                        }
                        data.act_value()
                    }
                    ForecastMode::Actual => data.act_value(),
                };
            }
        }

        if !business_driver.record().is_open(day_of_week) {
            result = Some(0.0);
        }

        if result.is_none() {
            result = if value_type == BusinessDriverValueType::Actual && business_driver.record().business_driver_type == BusinessDriverType::Statistical {
                Some(0.0)
            } else {
                compute(value_type)?
            };

            self.write_business_driver_value_uncached(port, business_driver, date, result, Some(value_type), property_id)?;
        }

        Ok(result)
    }

    /// `KBIReaderWriter.writeKBIValue(KBI, TDate, Double, KBIStatType)`. The "zeroed out" sanity
    /// check in Java (lines 296-323) only ever `System.out.println`s and re-throws into a
    /// `catch (Exception e) { e.printStackTrace(); }` that swallows it — no control-flow or state
    /// effect survives it, so it's not ported (matches this crate's "no logging infra" precedent
    /// elsewhere, e.g. `formula::context`'s dead `@STAT` branch).
    #[allow(clippy::too_many_arguments)]
    pub fn write_business_driver_value(
        &mut self,
        stat_writer: &dyn crate::io::BusinessDriverStatWriterPort,
        stat_reader: &dyn crate::io::BusinessDriverStatReaderPort,
        business_driver: &BusinessDriver,
        date: LocalDate,
        value: Option<f64>,
        value_type: Option<BusinessDriverValueType>,
        property_id: PropertyId,
    ) -> Result<(), ForecasterError> {
        self.write_business_driver_value_uncached(stat_reader, business_driver, date, value, value_type, property_id)?;
        let data = *self.cached(business_driver, date).expect("just written above");
        stat_writer.write_business_driver_stat_data(&data, property_id)
    }

    /// The cache-mutation half of `writeKBIValue`, shared by `read_business_driver_value`'s self-write (which
    /// doesn't have a `BusinessDriverStatWriterPort` handy — Java's `readKBIValue` calls `writeKBIValue`,
    /// which itself calls `writeKBIStatData`, so this really is one call in Java; split here only
    /// because `read_business_driver_value` doesn't take a writer port param) and `write_business_driver_value` above.
    fn write_business_driver_value_uncached(
        &mut self,
        stat_reader: &dyn crate::io::BusinessDriverStatReaderPort,
        business_driver: &BusinessDriver,
        date: LocalDate,
        value: Option<f64>,
        value_type: Option<BusinessDriverValueType>,
        property_id: PropertyId,
    ) -> Result<(), ForecasterError> {
        let _ = value_type.unwrap_or(self.default_value_type);

        let mut data = match self.cached(business_driver, date) {
            Some(data) => *data,
            None => self.read_business_driver_stat_data(stat_reader, business_driver, date, property_id)?,
        };

        match self.forecast_mode {
            ForecastMode::UpdateFst => {
                if !business_driver.is_editable_business_driver() {
                    data.set_adj_value(value);
                }
            }
            ForecastMode::UpdateSys => {
                if !business_driver.is_editable_business_driver() {
                    data.set_fst_value(value);
                }
            }
            ForecastMode::UpdateAct | ForecastMode::Actual => data.set_act_value(value),
            ForecastMode::Revenue => {
                if !business_driver.record().is_rooms_business_driver {
                    data.set_fst_value(value);
                    data.set_adj_value(value);
                }
            }
            ForecastMode::Rooms => {
                data.set_fst_value(value);
                data.set_adj_value(value);
            }
        }

        self.put(data);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::business_driver::{BusinessDriverType, StatBusinessDriver, BusinessDriverStatType};
    use ids::{BusinessDriverConfigId, BusinessDriverId, PropertyId};
    use std::cell::RefCell;
    use std::collections::HashMap as Map;

    fn business_driver(business_driver_type: BusinessDriverType, is_rooms: bool) -> BusinessDriver {
        let record = crate::business_driver::BusinessDriverRecord {
            id: BusinessDriverId::from_u128(1),
            property_id: PropertyId::from_u128(1),
            name: "Rooms".to_string(),
            code: "RMS".to_string(),
            business_driver_config_id: BusinessDriverConfigId::from_u128(1),
            business_driver_type,
            primary: false,
            is_rooms_business_driver: is_rooms,
            is_revenue_center_business_driver: false,
            is_departures_business_driver: false,
            days_open: Map::new(),
        };
        match business_driver_type {
            BusinessDriverType::Statistical => BusinessDriver::Statistical(crate::business_driver::StatisticalBusinessDriverData {
                base: record,
                stat_days: std::array::from_fn(|_| StatBusinessDriver::of_type(BusinessDriverStatType::Regression)),
            }),
            _ => BusinessDriver::Input(record),
        }
    }

    struct FakePort {
        stat_data: RefCell<HashMap<(BusinessDriverId, LocalDate), BusinessDriverStatData>>,
    }

    impl crate::io::BusinessDriverStatReaderPort for FakePort {
        fn read_business_driver_stat_data(&self, business_driver_id: BusinessDriverId, date: LocalDate, _property_id: PropertyId) -> Result<BusinessDriverStatData, ForecasterError> {
            Ok(self
                .stat_data
                .borrow()
                .get(&(business_driver_id, date))
                .copied()
                .unwrap_or_else(|| BusinessDriverStatData::new(business_driver_id, date)))
        }

        fn read_business_driver_override_value(&self, _business_driver_id: BusinessDriverId, _date: LocalDate) -> Result<Option<f64>, ForecasterError> {
            Ok(None)
        }
    }

    fn date() -> LocalDate {
        LocalDate::of(2026, 1, 5)
    }

    #[test]
    fn rooms_mode_reads_adj_value_when_before_range() {
        let mut rw = BusinessDriverReaderWriter::new(ForecastMode::Rooms);
        let k = business_driver(BusinessDriverType::Input, true);
        let mut stored = BusinessDriverStatData::new(BusinessDriverId::from_u128(1), date());
        stored.set_adj_value(Some(42.0));
        let mut map = HashMap::new();
        map.insert((BusinessDriverId::from_u128(1), date()), stored);
        let port = FakePort { stat_data: RefCell::new(map) };

        let before_range = date().plus_days(1);
        let result = rw
            .read_business_driver_value(&port, &k, date(), None, 2, before_range, PropertyId::from_u128(1), |_| {
                panic!("should not need to compute")
            })
            .unwrap();
        assert_eq!(result, Some(42.0));
    }

    #[test]
    fn closed_day_forces_zero_even_with_stored_value() {
        let mut rw = BusinessDriverReaderWriter::new(ForecastMode::Rooms);
        let mut k_record = match business_driver(BusinessDriverType::Input, true) {
            BusinessDriver::Input(r) => r,
            _ => unreachable!(),
        };
        k_record.days_open.insert(2, false);
        let k = BusinessDriver::Input(k_record);

        let mut stored = BusinessDriverStatData::new(BusinessDriverId::from_u128(1), date());
        stored.set_adj_value(Some(42.0));
        let mut map = HashMap::new();
        map.insert((BusinessDriverId::from_u128(1), date()), stored);
        let port = FakePort { stat_data: RefCell::new(map) };

        let result = rw
            .read_business_driver_value(&port, &k, date(), None, 2, date().plus_days(1), PropertyId::from_u128(1), |_| panic!("no compute"))
            .unwrap();
        assert_eq!(result, Some(0.0));
    }

    #[test]
    fn missing_value_falls_through_to_compute_and_caches() {
        let mut rw = BusinessDriverReaderWriter::new(ForecastMode::Rooms);
        let k = business_driver(BusinessDriverType::Input, true);
        let port = FakePort {
            stat_data: RefCell::new(HashMap::new()),
        };

        // date is not before range_start, so no read happens and compute is required.
        let result = rw
            .read_business_driver_value(&port, &k, date(), None, 2, date(), PropertyId::from_u128(1), |value_type| {
                assert_eq!(value_type, BusinessDriverValueType::Adjusted);
                Ok(Some(7.0))
            })
            .unwrap();
        assert_eq!(result, Some(7.0));

        // second call hits the cache and does not invoke compute again.
        let result2 = rw
            .read_business_driver_value(&port, &k, date(), None, 2, date(), PropertyId::from_u128(1), |_| panic!("cached, should not recompute"))
            .unwrap();
        assert_eq!(result2, Some(7.0));
    }

    #[test]
    fn compute_returning_none_propagates_as_none() {
        let mut rw = BusinessDriverReaderWriter::new(ForecastMode::Rooms);
        let k = business_driver(BusinessDriverType::Statistical, false);
        let port = FakePort {
            stat_data: RefCell::new(HashMap::new()),
        };

        // `RegressionAnalyzer`/`TAESAnalyzer` can genuinely return `None` (e.g. a mis-configured
        // regression with zero independent variables); `readKBIValue`'s own return is nullable
        // `Double` in Java, so this must surface as `None`, not `Some(0.0)`.
        let result = rw
            .read_business_driver_value(&port, &k, date(), None, 2, date(), PropertyId::from_u128(1), |_| Ok(None))
            .unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn actual_value_type_on_statistical_business_driver_short_circuits_to_zero() {
        let mut rw = BusinessDriverReaderWriter::new(ForecastMode::Actual);
        let k = business_driver(BusinessDriverType::Statistical, false);
        let port = FakePort {
            stat_data: RefCell::new(HashMap::new()),
        };

        let result = rw
            .read_business_driver_value(&port, &k, date(), Some(BusinessDriverValueType::Actual), 2, date(), PropertyId::from_u128(1), |_| {
                panic!("should short-circuit before compute")
            })
            .unwrap();
        assert_eq!(result, Some(0.0));
    }

    struct FakeWriter {
        written: RefCell<Vec<BusinessDriverStatData>>,
    }

    impl crate::io::BusinessDriverStatWriterPort for FakeWriter {
        fn write_business_driver_stat_data(&self, data: &BusinessDriverStatData, _property_id: PropertyId) -> Result<(), ForecasterError> {
            self.written.borrow_mut().push(*data);
            Ok(())
        }
    }

    #[test]
    fn write_business_driver_value_in_rooms_mode_sets_fst_and_adj() {
        let mut rw = BusinessDriverReaderWriter::new(ForecastMode::Rooms);
        let k = business_driver(BusinessDriverType::Input, true);
        let reader = FakePort {
            stat_data: RefCell::new(HashMap::new()),
        };
        let writer = FakeWriter { written: RefCell::new(vec![]) };

        rw.write_business_driver_value(&writer, &reader, &k, date(), Some(10.0), None, PropertyId::from_u128(1)).unwrap();

        let written = writer.written.borrow();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].fst_value(), Some(10.0));
        assert_eq!(written[0].adj_value(), Some(10.0));
    }

    #[test]
    fn write_business_driver_value_in_revenue_mode_skips_rooms_business_driver() {
        let mut rw = BusinessDriverReaderWriter::new(ForecastMode::Revenue);
        let k = business_driver(BusinessDriverType::Input, true);
        let reader = FakePort {
            stat_data: RefCell::new(HashMap::new()),
        };
        let writer = FakeWriter { written: RefCell::new(vec![]) };

        rw.write_business_driver_value(&writer, &reader, &k, date(), Some(10.0), None, PropertyId::from_u128(1)).unwrap();

        let written = writer.written.borrow();
        assert_eq!(written[0].fst_value(), None);
        assert_eq!(written[0].adj_value(), None);
    }
}
