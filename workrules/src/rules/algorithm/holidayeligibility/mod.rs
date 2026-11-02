//! `RuleType::HolidayEligibility` — twelve rules that decide whether, and for how
//! many hours, an employee is paid for a holiday.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/holidayeligibility/`,
//! configs at `.../watson/common/labor/rules/algorithm/holidayeligibility/`.
//!
//! Slice 1 holds the pure shared helpers only — the hours record, the
//! average-day calculator and the parameter-driven predicates in [`util`]. The
//! rules themselves, and the helpers that need a time card, an employee's pay
//! group or the property's work week, follow in later slices; see
//! `PARITY_AUDIT.md`, "`holidayeligibility` — slice 1".

pub mod avg_day_calculator;
pub mod hours;
pub mod period;
pub mod util;
