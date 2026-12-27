//! Phase 2 — the `BusinessDriver` domain enum (`Input`/`Calculated`/`Statistical`/`PercentOfBase`) and
//! supporting enums (`BusinessDriverType`, `BusinessDriverMode`, `StatOpType`, `BusinessDriverValueType`). See `../DATA_MODEL.md`.
//!
//! `ForecastMode` is deliberately not ported here — `DATA_MODEL.md` §2 scopes it to the Phase 4
//! orchestrator (`ForecastThread`'s mode dispatch), not the business driver domain model.

mod domain;
mod business_driver_mode;
mod business_driver_type;
mod stat_business_driver;
mod stat_op_type;
mod value_type;

pub use domain::{CalculatedBusinessDriverData, BusinessDriver, BusinessDriverRecord, PercentOfBaseBusinessDriverData, StatisticalBusinessDriverData};
pub use business_driver_mode::BusinessDriverMode;
pub use business_driver_type::BusinessDriverType;
pub use stat_business_driver::{StatBusinessDriver, BusinessDriverStatType, StatRelatedBusinessDriver};
pub use stat_op_type::StatOpType;
pub use value_type::BusinessDriverValueType;
