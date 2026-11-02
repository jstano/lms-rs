//! Port of `com.unifocus.watson.common.labor.rules.algorithm.holidayeligibility.*RuleConfig`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/common/labor/rules/algorithm/holidayeligibility/`.
//! Names and messages are the English `res_*` bundle strings.
//!
//! `HolidayEligibilityRuleConfig` is the abstract base: its defaults and checks
//! are shared by every config here through [`base_defaults`] and
//! [`base_problems`].

use super::util::{
    AVG_DAY_CALC_PERIOD, AVG_HRS_CAP, DAYS_IN_WORKWEEK, EARNING, ELIGIBLE_NOT_WORKED,
    ELIGIBLE_WORKED, INCLUDE_OT, LAST_X_VALUE, MAX_AVG_HRS, MAX_HRS_PAID, MIN_AVG_HRS,
    MIN_HRS_PAID, MIN_RATE, RATE_FACTOR, START_CALCULATION_FROM,
};
use crate::rules::params::RuleParams;
use crate::rules::rule_class::RuleClass;
use crate::rules::rule_config::{RuleConfig, ValidationResults};

/// `DefaultPropertyFactory.HOLIDAY_TYPES_PROP`.
pub const HOLIDAY_TYPES_PROP: &str = "holidayTypes";
/// `DefaultPropertyFactory.WORK_PRIOR_SCHEDULE`.
pub const WORK_PRIOR_SCHEDULE: &str = "workPriorSchedule";
/// `DefaultPropertyFactory.WORK_FOLLOWING_SCHEDULE`.
pub const WORK_FOLLOWING_SCHEDULE: &str = "workFollowingSchedule";
/// `HolidayFixedHoursRuleConfig.FIXED_HOURS`.
pub const FIXED_HOURS: &str = "fixedHours";
/// `HolidayFixedHoursRuleConfig.NOT_ELIGIBLE_IF_CALLIN_ABSENT`.
pub const NOT_ELIGIBLE_IF_CALLIN_ABSENT: &str = "notEligibleIfCallInAbsent";

/// `NoHolidayRuleConfig.getName()` (`res_noHolidayRuleName`).
pub const NO_HOLIDAY_NAME: &str = "No Holiday";
/// `AvgHrsRuleConfig.getName()` (`res_averageHoursRuleName`).
pub const AVG_HRS_NAME: &str = "Average Hours";
/// `HolidayFixedHoursRuleConfig.getName()` (`res_holidayFixedHoursRuleName`).
pub const HOLIDAY_FIXED_HOURS_NAME: &str = "Holiday Fixed Hours";
/// `HolidayHrsFactorHolidayRuleConfig.getName()` (`res_netHolidayHoursFactorRuleName`).
pub const HRS_FACTOR_NAME: &str = "Net Holiday Hours Factor";

/// `HolidayEligibilityRuleConfig.getDefaultValues()`.
pub(crate) fn base_defaults() -> RuleParams {
    let mut p = RuleParams::new();
    p.set(AVG_DAY_CALC_PERIOD, "PPP");
    p.set(LAST_X_VALUE, "14");
    p.set(INCLUDE_OT, "false");
    p.set(DAYS_IN_WORKWEEK, "5");
    p.set(AVG_HRS_CAP, "12");
    p.set(START_CALCULATION_FROM, "PPP");
    p.set(HOLIDAY_TYPES_PROP, "[]");
    p
}

fn gte_zero(name: &str, display: &str, value: f64, r: &mut ValidationResults) {
    if value < 0.0 {
        r.push(format!(
            "{name}: {display} must be greater than or equal to 0."
        ));
    }
}

/// `HolidayEligibilityRuleConfig.validateProperties`.
pub(crate) fn base_problems(name: &str, p: &RuleParams, r: &mut ValidationResults) {
    gte_zero(name, "Average Hours Cap", p.double_at(AVG_HRS_CAP), r);
    gte_zero(name, "Last X", f64::from(p.int_at(LAST_X_VALUE)), r);
    if p.int_at(DAYS_IN_WORKWEEK) <= 0 {
        r.push(format!("{name}: Days In Work Week must be greater than 0."));
    }
    match serde_json::from_str::<Vec<serde_json::Value>>(p.get(HOLIDAY_TYPES_PROP).unwrap_or("")) {
        Ok(types) if types.is_empty() => {
            r.push(format!("{name}: Holiday Types must not be empty."))
        }
        Ok(_) => {}
        Err(_) => r.push(format!("{name}: Holiday Types is not correctly formatted.")),
    }
}

/// The checks `AvgHrs`, `HolidayFixedHours` and `HrsFactor` share beyond the base.
fn rate_and_earning_problems(name: &str, p: &RuleParams, r: &mut ValidationResults) {
    gte_zero(name, "Factor", p.double_at(RATE_FACTOR), r);
    gte_zero(name, "Minimum Rate", p.double_at(MIN_RATE), r);
    if p.int_at(EARNING) <= 0 {
        r.push(format!("{name}: Earning must be selected."));
    }
}

fn eligibility_defaults(p: &mut RuleParams) {
    p.set(MIN_AVG_HRS, "0");
    p.set(MAX_AVG_HRS, "12");
    p.set(RATE_FACTOR, "0.5");
    p.set(MIN_RATE, "0");
    p.set(EARNING, "0");
    p.set(ELIGIBLE_WORKED, "false");
    p.set(ELIGIBLE_NOT_WORKED, "false");
}

/// `NoHolidayRuleConfig`: the base parameters only.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHolidayRuleConfig;

impl RuleConfig for NoHolidayRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::NoHer
    }
    fn default_values(&self) -> RuleParams {
        base_defaults()
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let mut r = ValidationResults::new();
        base_problems(
            NO_HOLIDAY_NAME,
            &params.fixed(&self.default_values()),
            &mut r,
        );
        r
    }
}

/// `AvgHrsRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct AvgHrsRuleConfig;

impl RuleConfig for AvgHrsRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::AvgHrsHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        eligibility_defaults(&mut p);
        p.set(MIN_HRS_PAID, "0");
        p.set(MAX_HRS_PAID, "8");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        base_problems(AVG_HRS_NAME, &p, &mut r);
        gte_zero(
            AVG_HRS_NAME,
            "Minimum Average Hours",
            p.double_at(MIN_AVG_HRS),
            &mut r,
        );
        gte_zero(
            AVG_HRS_NAME,
            "Maximum Average Hours",
            p.double_at(MAX_AVG_HRS),
            &mut r,
        );
        gte_zero(
            AVG_HRS_NAME,
            "Minimum Hours Paid",
            p.double_at(MIN_HRS_PAID),
            &mut r,
        );
        gte_zero(
            AVG_HRS_NAME,
            "Maximum Hours Paid",
            p.double_at(MAX_HRS_PAID),
            &mut r,
        );
        rate_and_earning_problems(AVG_HRS_NAME, &p, &mut r);
        r
    }
}

/// `HolidayFixedHoursRuleConfig`. It has no `minHrsPaid`/`maxHrsPaid`.
#[derive(Debug, Clone, Copy, Default)]
pub struct HolidayFixedHoursRuleConfig;

impl RuleConfig for HolidayFixedHoursRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::FixHrsHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        eligibility_defaults(&mut p);
        p.set(FIXED_HOURS, "8");
        p.set(WORK_PRIOR_SCHEDULE, "false");
        p.set(WORK_FOLLOWING_SCHEDULE, "false");
        p.set(NOT_ELIGIBLE_IF_CALLIN_ABSENT, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        base_problems(HOLIDAY_FIXED_HOURS_NAME, &p, &mut r);
        gte_zero(
            HOLIDAY_FIXED_HOURS_NAME,
            "Fixed Holiday Hours",
            p.double_at(FIXED_HOURS),
            &mut r,
        );
        gte_zero(
            HOLIDAY_FIXED_HOURS_NAME,
            "Minimum Average Hours",
            p.double_at(MIN_AVG_HRS),
            &mut r,
        );
        gte_zero(
            HOLIDAY_FIXED_HOURS_NAME,
            "Maximum Average Hours",
            p.double_at(MAX_AVG_HRS),
            &mut r,
        );
        rate_and_earning_problems(HOLIDAY_FIXED_HOURS_NAME, &p, &mut r);
        r
    }
}

/// `HolidayHrsFactorHolidayRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct HolidayHrsFactorHolidayRuleConfig;

impl RuleConfig for HolidayHrsFactorHolidayRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::NetHrsFactorHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        eligibility_defaults(&mut p);
        p.set(MIN_HRS_PAID, "0");
        p.set(MAX_HRS_PAID, "8");
        p.set(WORK_PRIOR_SCHEDULE, "false");
        p.set(WORK_FOLLOWING_SCHEDULE, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        base_problems(HRS_FACTOR_NAME, &p, &mut r);
        gte_zero(
            HRS_FACTOR_NAME,
            "Minimum Average Hours",
            p.double_at(MIN_AVG_HRS),
            &mut r,
        );
        gte_zero(
            HRS_FACTOR_NAME,
            "Maximum Average Hours",
            p.double_at(MAX_AVG_HRS),
            &mut r,
        );
        gte_zero(
            HRS_FACTOR_NAME,
            "Minimum Hours Paid",
            p.double_at(MIN_HRS_PAID),
            &mut r,
        );
        gte_zero(
            HRS_FACTOR_NAME,
            "Maximum Hours Paid",
            p.double_at(MAX_HRS_PAID),
            &mut r,
        );
        rate_and_earning_problems(HRS_FACTOR_NAME, &p, &mut r);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(config: &dyn RuleConfig) -> RuleParams {
        let mut p = config.default_values();
        p.set(EARNING, "3");
        p.set(HOLIDAY_TYPES_PROP, "[1]");
        p
    }

    #[test]
    fn defaults_fail_only_on_the_unselected_earning_and_empty_types() {
        let r = AvgHrsRuleConfig.validate(&RuleParams::new());
        assert_eq!(
            r,
            vec![
                "Average Hours: Holiday Types must not be empty.".to_string(),
                "Average Hours: Earning must be selected.".to_string(),
            ]
        );
    }

    #[test]
    fn a_filled_in_config_is_valid() {
        for c in [
            &AvgHrsRuleConfig as &dyn RuleConfig,
            &HolidayFixedHoursRuleConfig,
            &HolidayHrsFactorHolidayRuleConfig,
        ] {
            assert!(c.validate(&valid(c)).is_empty());
        }
        let mut no = NoHolidayRuleConfig.default_values();
        no.set(HOLIDAY_TYPES_PROP, "[2]");
        assert!(NoHolidayRuleConfig.validate(&no).is_empty());
    }

    #[test]
    fn negatives_and_bad_json_are_reported() {
        let mut p = valid(&HolidayFixedHoursRuleConfig);
        p.set(FIXED_HOURS, "-1");
        p.set(AVG_HRS_CAP, "-2");
        p.set(DAYS_IN_WORKWEEK, "0");
        p.set(HOLIDAY_TYPES_PROP, "nope");
        let r = HolidayFixedHoursRuleConfig.validate(&p);
        assert!(
            r.contains(
                &"Holiday Fixed Hours: Fixed Holiday Hours must be greater than or equal to 0."
                    .to_string()
            )
        );
        assert!(
            r.contains(
                &"Holiday Fixed Hours: Average Hours Cap must be greater than or equal to 0."
                    .to_string()
            )
        );
        assert!(r.contains(
            &"Holiday Fixed Hours: Days In Work Week must be greater than 0.".to_string()
        ));
        assert!(r.contains(
            &"Holiday Fixed Hours: Holiday Types is not correctly formatted.".to_string()
        ));
    }

    #[test]
    fn fixed_hours_has_no_paid_hours_bounds_and_the_others_do() {
        assert!(
            !HolidayFixedHoursRuleConfig
                .default_values()
                .contains(MAX_HRS_PAID)
        );
        assert!(AvgHrsRuleConfig.default_values().contains(MAX_HRS_PAID));
        assert!(
            HolidayHrsFactorHolidayRuleConfig
                .default_values()
                .contains(WORK_PRIOR_SCHEDULE)
        );
        assert!(
            !AvgHrsRuleConfig
                .default_values()
                .contains(WORK_PRIOR_SCHEDULE)
        );
    }
}
