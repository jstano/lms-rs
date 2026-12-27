//! Phase 3 — the Reader/Writer I/O boundary, modeled as narrow port traits
//! (`BusinessDriverLoaderPort`, `BusinessDriverStatReaderPort`, `BusinessDriverStatWriterPort`, `FinancialYearPeriodPort`),
//! following `scheduler::engine::io::ports`. See `../DATA_MODEL.md` and `../PARITY_AUDIT.md`
//! Phase 3 for why `RevenueCenterConfigPort`/`MarketSegmentConfigPort` collapsed into
//! `BusinessDriverLoaderPort` and `CalendarPlanPort` stayed deferred to Phase 4.

mod financial_year_period;
mod forecast_mode;
mod business_driver_stat_data;
mod loader;
mod ports;
mod reader_writer;

pub use financial_year_period::FnyPeriod;
pub use forecast_mode::ForecastMode;
pub use business_driver_stat_data::BusinessDriverStatData;
pub use loader::{check_period_for_date, find_period_for_date, load_business_driver_flags, BusinessDriverFlags};
pub use ports::{FinancialYearPeriodPort, BusinessDriverLoaderPort, BusinessDriverStatReaderPort, BusinessDriverStatWriterPort};
pub use reader_writer::BusinessDriverReaderWriter;
