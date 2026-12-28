//! Port of `com.unifocus.watson.common.labor.rules.algorithm.postcalc.*RuleConfig`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/common/labor/rules/algorithm/postcalc/`.
//! Names are the English `res_*` bundle strings.

use ids::EarningTypeId;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::algorithm::shiftearning::config::{
    ACTUAL_PUNCH_PROP, DEFAULT_RATE, EARNING_TYPES, FIRST_BREAK_LIMIT, FIRST_MIN_SHIFT_LENGTH,
    HOURS_PER_PENALTY, MAX_DAILY_PENALTY, MIN_BREAK_LENGTH, SEC_BREAK_LIMIT, SEC_MIN_SHIFT_LENGTH,
};
use crate::rules::params::RuleParams;
use crate::rules::rule_class::RuleClass;
use crate::rules::rule_config::{RuleConfig, ValidationResults};

/// `TipMakeUpRuleConfig.getName()` (`res_tipMakeUp`).
pub const TIP_MAKE_UP_NAME: &str = "Tip Make Up";
/// `MinWageComplianceRuleConfig.getName()` (`res_minimumWageCompliance`).
pub const MIN_WAGE_COMPLIANCE_NAME: &str = "Minimum Wage Compliance";

/// `GuaranteedHoursInPayPeriodRuleConfig.PRORATE`.
pub const PRORATE: &str = "prorate";
/// `GuaranteedHoursInPayPeriodRuleConfig.GTD_PAY_PERIOD_HOURS`.
pub const GTD_PAY_PERIOD_HOURS: &str = "guaranteedPayPeriodHours";
/// `GuaranteedHoursInPayPeriodRuleConfig.getName()` (`res_guaranteedHoursInPayPeriodRuleName`).
pub const GTD_HOURS_IN_PAY_PERIOD_NAME: &str = "Guaranteed Hours In Pay Period";

/// `PremiumHoursRoundingRuleConfig.OT_HOURS`.
pub const OT_HOURS: &str = "otHours";
/// `PremiumHoursRoundingRuleConfig.ROUND_UP_ONLY_OT`.
pub const ROUND_UP_ONLY_OT: &str = "roundUpOnlyOt";
/// `PremiumHoursRoundingRuleConfig.DT_HOURS`.
pub const DT_HOURS: &str = "dtHours";
/// `PremiumHoursRoundingRuleConfig.ROUND_UP_ONLY_DT`.
pub const ROUND_UP_ONLY_DT: &str = "roundUpOnlyDt";

/// `ContractGuaranteePostCalcRuleConfig.getName()` (`res_contractGuarantee`).
pub const CONTRACT_GUARANTEE_NAME: &str = "Contract Guarantee Rule";

/// `BreakPeriodPenalty*PostCalcRuleConfig.OTHER_EARNINGS`.
pub const OTHER_EARNINGS: &str = "otherEarnings";
/// `BreakPeriodPenalty*PostCalcRuleConfig.FLSA_RATE`.
pub const FLSA_RATE: &str = "flsaRate";
/// `BreakPeriodPenaltyPostCalcRuleConfig.CHECK_MISSING_BREAKS`.
pub const CHECK_MISSING_BREAKS: &str = "checkMissingBreaks";
/// `BreakPeriodPenalty*PostCalcRuleConfig.MAX_HOURS_WORKED`.
pub const MAX_HOURS_WORKED: &str = "maxHoursWorked";
/// `BreakPeriodPenaltyGroupByDayPostCalcRuleConfig.MIN_HOURS_WORKED`.
pub const MIN_HOURS_WORKED: &str = "minHoursWorked";
/// `BreakPeriodPenalty*PostCalcRuleConfig.CHECK_FOR_ONLY_ONE_EARNING`.
pub const CHECK_FOR_ONLY_ONE_EARNING: &str = "checkForOnlyOneEarning";
/// `BreakPeriodPenaltyPostCalcRuleConfig.getName()`
/// (`res_breakPeriodPenaltyGroupByShiftRuleName`).
pub const BREAK_PERIOD_PENALTY_NAME: &str = "Break Period Penalty (Group by Shift)";
/// `BreakPeriodPenaltyGroupByDayPostCalcRuleConfig.getName()`
/// (`res_breakPeriodPenaltyGroupByDayRuleName`).
pub const BREAK_PERIOD_PENALTY_GROUP_BY_DAY_NAME: &str = "Break Period Penalty (Group by Day)";
/// `AbstractRuleConfig.SMALLEST_VALID_DOUBLE`.
const SMALLEST_VALID_DOUBLE: f64 = 0.01;

fn at_least_a_cent(p: &RuleParams, key: &str, label: &str, name: &str, r: &mut ValidationResults) {
    if p.double_at(key) < SMALLEST_VALID_DOUBLE {
        r.push(format!(
            "{name}: {label} must be greater than or equal to {SMALLEST_VALID_DOUBLE}"
        ));
    }
}

/// `ApproveByScheduleRuleConfig.GRACE_PRE_START_PROP`.
pub const GRACE_PRE_START_PROP: &str = "gracePreSchedStart";
/// `ApproveByScheduleRuleConfig.GRACE_POST_START_PROP`.
pub const GRACE_POST_START_PROP: &str = "gracePostSchedStart";
/// `ApproveByScheduleRuleConfig.GRACE_PRE_END_PROP`.
pub const GRACE_PRE_END_PROP: &str = "gracePreSchedEnd";
/// `ApproveByScheduleRuleConfig.GRACE_POST_END_PROP`.
pub const GRACE_POST_END_PROP: &str = "gracePostSchedEnd";
/// `ApproveByScheduleRuleConfig.ACTUAL_PUNCH_PROP` (not the break-penalty `actualPunchTime`'s sibling constant).
pub const APPROVE_ACTUAL_PUNCH_PROP: &str = "actualPunchTime";
/// `ApproveByScheduleRuleConfig.MAX_LENGTH_OVER`.
pub const MAX_LENGTH_OVER: &str = "maxLengthOver";
/// `ApproveByScheduleRuleConfig.MIN_LENGTH_UNDER`.
pub const MIN_LENGTH_UNDER: &str = "minLengthUnder";
/// `ApproveByScheduleRuleConfig.APPROVE_OT`.
pub const APPROVE_OT: &str = "approveOT";
/// `ApproveByScheduleRuleConfig.MATCH_JOB`.
pub const MATCH_JOB: &str = "matchJob";
/// `ApproveByScheduleRuleConfig.getName()` (`res_approveByScheduleRuleName`).
pub const APPROVE_BY_SCHEDULE_NAME: &str = "Approve By Schedule";

fn earning_only_defaults() -> RuleParams {
    let mut p = RuleParams::new();
    p.set(EARNING, "");
    p
}

fn earning_must_be_selected(name: &str, params: &RuleParams) -> ValidationResults {
    let p = &params.fixed(&earning_only_defaults());
    let mut r = ValidationResults::new();
    if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
        r.push(format!("{name}: Earning must be selected."));
    }
    r
}

/// `TipMakeUpRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TipMakeUpRuleConfig;

impl RuleConfig for TipMakeUpRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::TipMakeUpPcr
    }
    fn default_values(&self) -> RuleParams {
        earning_only_defaults()
    }
    fn validate(&self, p: &RuleParams) -> ValidationResults {
        earning_must_be_selected(TIP_MAKE_UP_NAME, p)
    }
}

/// `MinWageComplianceRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MinWageComplianceRuleConfig;

impl RuleConfig for MinWageComplianceRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::MinWageCompliancePcr
    }
    fn default_values(&self) -> RuleParams {
        earning_only_defaults()
    }
    fn validate(&self, p: &RuleParams) -> ValidationResults {
        earning_must_be_selected(MIN_WAGE_COMPLIANCE_NAME, p)
    }
}

/// `GuaranteedHoursInPayPeriodRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GuaranteedHoursInPayPeriodRuleConfig;

impl RuleConfig for GuaranteedHoursInPayPeriodRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::GtdHoursInPayPeriod
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(EARNING, "");
        p.set(PRORATE, "true");
        p.set(GTD_PAY_PERIOD_HOURS, "86.67");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
            r.push(format!(
                "{GTD_HOURS_IN_PAY_PERIOD_NAME}: Earning must be selected."
            ));
        }
        if p.double_at(GTD_PAY_PERIOD_HOURS) <= 0.0 {
            r.push(format!(
                "{GTD_HOURS_IN_PAY_PERIOD_NAME}: Guaranteed Pay Period Hours must be greater than zero."
            ));
        }
        r
    }
}

/// `PremiumHoursRoundingRuleConfig`.
///
/// `validateProperties` only checks that the two interval selections are not null,
/// which a fixed parameter map never violates, so [`validate`](RuleConfig::validate)
/// is the default (no errors).
#[derive(Debug, Clone, Copy, Default)]
pub struct PremiumHoursRoundingRuleConfig;

impl PremiumHoursRoundingRuleConfig {
    /// `getRoundingOptionMinutes(option)`: 1 → 15, 2 → 30, 3 → 60, anything else 0.
    pub fn rounding_option_minutes(option: i32) -> i32 {
        match option {
            1 => 15,
            2 => 30,
            3 => 60,
            _ => 0,
        }
    }
}

impl RuleConfig for PremiumHoursRoundingRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::PremiumHoursRounding
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(OT_HOURS, "0");
        p.set(ROUND_UP_ONLY_OT, "true");
        p.set(DT_HOURS, "0");
        p.set(ROUND_UP_ONLY_DT, "true");
        p
    }
}

/// `ContractGuaranteePostCalcRuleConfig`. Same parameters as the shift-stage
/// `ContractGuaranteeRuleConfig` (`earning`, `earningTypes`, `defaultRate`), a
/// different rule class and the validation message uses this config's name.
#[derive(Debug, Clone, Copy, Default)]
pub struct ContractGuaranteePostCalcRuleConfig;

impl RuleConfig for ContractGuaranteePostCalcRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::ContractGuaranteePcr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(EARNING, "");
        p.set(EARNING_TYPES, "[]");
        p.set(DEFAULT_RATE, "false");
        p
    }
    fn validate(&self, p: &RuleParams) -> ValidationResults {
        earning_must_be_selected(CONTRACT_GUARANTEE_NAME, p)
    }
}

/// `BreakPeriodPenaltyPostCalcRuleConfig` (the "group by shift" rule).
#[derive(Debug, Clone, Copy, Default)]
pub struct BreakPeriodPenaltyPostCalcRuleConfig;

impl RuleConfig for BreakPeriodPenaltyPostCalcRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::BreakPeriodPenaltyPcr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(FIRST_BREAK_LIMIT, "5.0");
        p.set(FIRST_MIN_SHIFT_LENGTH, "5.0");
        p.set(MIN_BREAK_LENGTH, "0.5");
        p.set(SEC_BREAK_LIMIT, "10.0");
        p.set(SEC_MIN_SHIFT_LENGTH, "10.0");
        p.set(MAX_DAILY_PENALTY, "1");
        p.set(HOURS_PER_PENALTY, "1.0");
        p.set(EARNING, "");
        p.set(ACTUAL_PUNCH_PROP, "true");
        p.set(OTHER_EARNINGS, "[]");
        p.set(FLSA_RATE, "false");
        p.set(CHECK_MISSING_BREAKS, "true");
        p.set(MAX_HOURS_WORKED, "24.0");
        p.set(CHECK_FOR_ONLY_ONE_EARNING, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let name = BREAK_PERIOD_PENALTY_NAME;
        let mut r = ValidationResults::new();
        if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
            r.push(format!("{name}: Earning must be selected."));
        }
        at_least_a_cent(p, MAX_HOURS_WORKED, "Maximum Hours Worked", name, &mut r);
        r
    }
}

/// `BreakPeriodPenaltyGroupByDayPostCalcRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct BreakPeriodPenaltyGroupByDayPostCalcRuleConfig;

impl RuleConfig for BreakPeriodPenaltyGroupByDayPostCalcRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::BreakPeriodPenaltyGroupByDayPcr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(MAX_DAILY_PENALTY, "1");
        p.set(HOURS_PER_PENALTY, "1.0");
        p.set(EARNING, "");
        p.set(ACTUAL_PUNCH_PROP, "true");
        p.set(OTHER_EARNINGS, "[]");
        p.set(FLSA_RATE, "false");
        p.set(MAX_HOURS_WORKED, "24.0");
        p.set(MIN_HOURS_WORKED, "1.0");
        p.set(CHECK_FOR_ONLY_ONE_EARNING, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let name = BREAK_PERIOD_PENALTY_GROUP_BY_DAY_NAME;
        let mut r = ValidationResults::new();
        if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
            r.push(format!("{name}: Earning must be selected."));
        }
        at_least_a_cent(p, MAX_HOURS_WORKED, "Maximum Hours Worked", name, &mut r);
        at_least_a_cent(p, MIN_HOURS_WORKED, "Minimum Hours Worked", name, &mut r);
        let (min, max) = (p.double_at(MIN_HOURS_WORKED), p.double_at(MAX_HOURS_WORKED));
        if min <= 0.0 || min > max {
            r.push(format!(
                "{name}: Minimum Hours Worked must be in the range (0, {max:?}]"
            ));
        }
        r
    }
}

/// `ApproveByScheduleRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApproveByScheduleRuleConfig;

impl RuleConfig for ApproveByScheduleRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::ApproveBySchedPcr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(GRACE_PRE_START_PROP, "15");
        p.set(GRACE_PRE_END_PROP, "15");
        p.set(GRACE_POST_START_PROP, "15");
        p.set(GRACE_POST_END_PROP, "15");
        p.set(APPROVE_ACTUAL_PUNCH_PROP, "true");
        p.set(MAX_LENGTH_OVER, "15");
        p.set(MIN_LENGTH_UNDER, "15");
        p.set(APPROVE_OT, "false");
        p.set(MATCH_JOB, "true");
        p
    }
    /// Each of the six minute settings must be `>= 0`; the message names the
    /// parameter key, as `prop.getName()` does.
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        for key in [
            GRACE_PRE_START_PROP,
            GRACE_POST_START_PROP,
            GRACE_PRE_END_PROP,
            GRACE_POST_END_PROP,
            MAX_LENGTH_OVER,
            MIN_LENGTH_UNDER,
        ] {
            if p.int_at(key) < 0 {
                r.push(format!(
                    "{APPROVE_BY_SCHEDULE_NAME}: {key} must be greater than or equal to 0."
                ));
            }
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_params;

    #[test]
    fn both_configs_default_to_no_earning_and_require_one() {
        for (cfg, name) in [
            (&TipMakeUpRuleConfig as &dyn RuleConfig, TIP_MAKE_UP_NAME),
            (&MinWageComplianceRuleConfig, MIN_WAGE_COMPLIANCE_NAME),
        ] {
            assert_eq!(cfg.default_values().get(EARNING), Some(""));
            let errors = cfg.validate(&RuleParams::new());
            assert_eq!(errors.len(), 1);
            assert!(errors[0].starts_with(name));
            assert!(cfg.validate(&rule_params! { EARNING => "00000000-0000-0000-0000-000000000003" }).is_empty());
        }
    }

    /// `GuaranteedHoursInPayPeriodRuleConfigTest`: defaults and validation.
    #[test]
    fn guaranteed_hours_defaults_and_validation() {
        let c = GuaranteedHoursInPayPeriodRuleConfig;
        let d = c.default_values();
        assert_eq!(
            (d.get(EARNING), d.get(PRORATE), d.get(GTD_PAY_PERIOD_HOURS)),
            (Some(""), Some("true"), Some("86.67"))
        );
        let ok = rule_params! { EARNING => "00000000-0000-0000-0000-000000000001", GTD_PAY_PERIOD_HOURS => "86.67" };
        assert!(c.validate(&ok).is_empty());
        let mut no_earning = ok.clone();
        no_earning.set(EARNING, "");
        assert_eq!(c.validate(&no_earning).len(), 1);
        let mut no_hours = ok;
        no_hours.set(GTD_PAY_PERIOD_HOURS, "0");
        assert_eq!(c.validate(&no_hours).len(), 1);
    }

    #[test]
    fn premium_rounding_defaults_and_option_minutes() {
        let d = PremiumHoursRoundingRuleConfig.default_values();
        assert_eq!(
            (
                d.get(OT_HOURS),
                d.get(ROUND_UP_ONLY_OT),
                d.get(DT_HOURS),
                d.get(ROUND_UP_ONLY_DT)
            ),
            (Some("0"), Some("true"), Some("0"), Some("true"))
        );
        let m = PremiumHoursRoundingRuleConfig::rounding_option_minutes;
        assert_eq!([m(0), m(1), m(2), m(3), m(4), m(-1)], [0, 15, 30, 60, 0, 0]);
    }

    #[test]
    fn contract_guarantee_defaults_and_validation() {
        let c = ContractGuaranteePostCalcRuleConfig;
        let d = c.default_values();
        assert_eq!(
            (d.get(EARNING), d.get(EARNING_TYPES), d.get(DEFAULT_RATE)),
            (Some(""), Some("[]"), Some("false"))
        );
        assert_eq!(c.validate(&RuleParams::new()).len(), 1);
        assert!(c.validate(&rule_params! { EARNING => "00000000-0000-0000-0000-000000000002" }).is_empty());
    }

    #[test]
    fn break_period_penalty_defaults_and_validation() {
        let c = BreakPeriodPenaltyPostCalcRuleConfig;
        let d = c.default_values();
        assert_eq!(d.len(), 14);
        assert_eq!(
            (
                d.get(CHECK_MISSING_BREAKS),
                d.get(MAX_HOURS_WORKED),
                d.get(FIRST_BREAK_LIMIT)
            ),
            (Some("true"), Some("24.0"), Some("5.0"))
        );
        // Defaults fail only on the unselected earning.
        assert_eq!(c.validate(&d).len(), 1);
        let bad = rule_params! { EARNING => "00000000-0000-0000-0000-000000000001", MAX_HOURS_WORKED => "0" };
        assert_eq!(c.validate(&bad).len(), 1);
    }

    #[test]
    fn group_by_day_defaults_and_validation() {
        let c = BreakPeriodPenaltyGroupByDayPostCalcRuleConfig;
        let d = c.default_values();
        assert_eq!(d.len(), 9);
        assert_eq!(
            (d.get(MIN_HOURS_WORKED), d.get(MAX_HOURS_WORKED)),
            (Some("1.0"), Some("24.0"))
        );
        assert_eq!(c.validate(&d).len(), 1);
        let ok = rule_params! { EARNING => "00000000-0000-0000-0000-000000000001" };
        assert!(c.validate(&ok).is_empty());
        // min above max trips the range check only.
        let inverted =
            rule_params! { EARNING => "00000000-0000-0000-0000-000000000001", MIN_HOURS_WORKED => "9", MAX_HOURS_WORKED => "8" };
        assert_eq!(c.validate(&inverted).len(), 1);
        // min of zero trips both the cent check and the range check, as in Java.
        let zero = rule_params! { EARNING => "00000000-0000-0000-0000-000000000001", MIN_HOURS_WORKED => "0" };
        assert_eq!(c.validate(&zero).len(), 2);
    }

    #[test]
    fn approve_by_schedule_defaults_and_validation() {
        let c = ApproveByScheduleRuleConfig;
        let d = c.default_values();
        assert_eq!(d.len(), 9);
        assert_eq!(
            (
                d.get(GRACE_PRE_START_PROP),
                d.get(APPROVE_OT),
                d.get(MATCH_JOB)
            ),
            (Some("15"), Some("false"), Some("true"))
        );
        assert!(c.validate(&d).is_empty());
        let bad = rule_params! { GRACE_PRE_START_PROP => "-1", MIN_LENGTH_UNDER => "-5" };
        let errors = c.validate(&bad);
        assert_eq!(errors.len(), 2);
        assert_eq!(
            errors[0],
            "Approve By Schedule: gracePreSchedStart must be greater than or equal to 0."
        );
    }
}
