//! Phase 4 — the orchestrator (`run_forecast`, replacing `ForecastThread`) and
//! `ForecasterError`. See `../DATA_MODEL.md`.

pub mod compute;
mod error;
pub mod business_driver_list;
mod orchestrator;
pub mod ports;

pub use compute::{compute_business_driver_value, java_day_of_week, ComputeContext};
pub use error::ForecasterError;
pub use business_driver_list::BusinessDriverList;
pub use orchestrator::{run_forecast, ForecastOutcome, ForecastParams, ForecastPorts};
pub use ports::{CalendarPlan, CalendarPlanDateRange, BusinessDriverSetPort, MarketSegmentCheckPort, MarketSegmentRow, RevenueCenterCheckPort, RevenueCenterBusinessDriverRow};
