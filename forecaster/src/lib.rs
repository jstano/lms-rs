//! Port of the Java KBI (Key Business Indicator) forecasting engine. A Java
//! KBI is a business driver here.
//! (`taps/forecaster/.../server/labor/forecaster/engine/`).
//!
//! See `DATA_MODEL.md` for the id strategy, enum translations, and module layout, and
//! `PARITY_AUDIT.md` for the running port log.

pub mod analyzers;
pub mod engine;
pub mod formula;
pub mod io;
pub mod business_driver;
