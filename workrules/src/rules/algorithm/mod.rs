//! The rule algorithms, one module per family.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/labor/rules/algorithm/`.
//!
//! Thirty-two families, 225 rules. Each family defines its own rule trait —
//! Java's `RuleImpl` is an empty marker and every family declares its own
//! `execute` shape beneath it.

pub mod closepayperiod;
pub mod dailyearning;
pub mod doubletimerate;
pub mod earningrate;
pub mod holidayeligibility;
pub mod hoursdistribution;
pub mod mealpunch;
pub mod overtimerate;
pub mod postcalc;
pub mod postpunch;
pub mod punchrounding;
pub mod punchvalidation;
pub mod reconcileemployee;
pub mod regularhoursdistribution;
pub mod regularrate;
pub mod schedulechangevalidation;
pub mod schedulelabel;
pub mod schedulelabeladdendum;
pub mod schedulelunch;
pub mod schedulerestriction;
pub mod shiftadjustment;
pub mod shiftcorrection;
pub mod shiftdifferenceot;
pub mod shiftearning;
pub mod single_distribution_type_config;
pub mod timeoffdistribution;
pub mod utility;
pub mod weeklyearning;
