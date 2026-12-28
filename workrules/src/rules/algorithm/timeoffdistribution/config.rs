//! Port of `com.unifocus.watson.common.labor.rules.algorithm.timeoffdistribution.*RuleConfig`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/common/labor/rules/algorithm/timeoffdistribution/`.
//! Names are the English `res_*` bundle strings.

use ids::EarningTypeId;
use crate::common::json_ids::ints_for_key;
use crate::rules::algorithm::dailyearning::config::MAX_HRS_PAID;
use crate::rules::algorithm::weeklyearning::config::DOW_PROP;
use crate::rules::params::RuleParams;
use crate::rules::rule_class::RuleClass;
use crate::rules::rule_config::{RuleConfig, ValidationResults};

/// `DefaultPropertyFactory.DEFAULT_EARNING`.
pub const DEFAULT_EARNING: &str = "defaultEarning";
/// `EvenSpreadTimeOffDistributionRuleConfig.getName()` (`res_evenSpreadTimeOff`).
pub const EVEN_SPREAD_NAME: &str = "Even Spread Time Off";
/// `FrontLoadTimeOffDistributionRuleConfig.getName()` (`res_frontLoadTimeOff`).
pub const FRONT_LOAD_NAME: &str = "Front Load Time Off";
const DAYS_OF_WEEK_DISPLAY: &str = "Days of Week";
const SMALLEST_VALID_DOUBLE: f64 = 0.01;

fn days_and_earning_problems(name: &str, p: &RuleParams, r: &mut ValidationResults) {
    if ints_for_key(DOW_PROP, p).is_empty() {
        r.push(format!("{name}: {DAYS_OF_WEEK_DISPLAY} must not be empty."));
    }
    if p.try_id_at::<EarningTypeId>(DEFAULT_EARNING).is_none() {
        r.push(format!("{name}: Default Earning must be selected."));
    }
}

/// `NoTimeOffEarningDistributionRuleConfig`: no parameters.
///
/// Java sets its rule class to `NO_TOE` — the time-off-**earning** class — not
/// `NO_TOED`, a copy-paste from the sibling family; reproduced here.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTimeOffEarningDistributionRuleConfig;

impl RuleConfig for NoTimeOffEarningDistributionRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::NoToe
    }
    fn default_values(&self) -> RuleParams {
        RuleParams::new()
    }
}

/// `EvenSpreadTimeOffDistributionRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EvenSpreadTimeOffDistributionRuleConfig;

impl RuleConfig for EvenSpreadTimeOffDistributionRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::EvenSpreadToed
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(DOW_PROP, "[1,2,3,4,5,6,7]");
        p.set(DEFAULT_EARNING, "");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let mut r = ValidationResults::new();
        days_and_earning_problems(
            EVEN_SPREAD_NAME,
            &params.fixed(&self.default_values()),
            &mut r,
        );
        r
    }
}

/// `FrontLoadTimeOffDistributionRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrontLoadTimeOffDistributionRuleConfig;

impl RuleConfig for FrontLoadTimeOffDistributionRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::FrontLoadToed
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(DOW_PROP, "[1,2,3,4,5,6,7]");
        p.set(MAX_HRS_PAID, "8.0");
        p.set(DEFAULT_EARNING, "");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        if p.double_at(MAX_HRS_PAID) < SMALLEST_VALID_DOUBLE {
            r.push(format!(
                "{FRONT_LOAD_NAME}: Maximum Hours Paid must be greater than or equal to {SMALLEST_VALID_DOUBLE}"
            ));
        }
        days_and_earning_problems(FRONT_LOAD_NAME, p, &mut r);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_params;

    #[test]
    fn defaults() {
        let es = EvenSpreadTimeOffDistributionRuleConfig.default_values();
        assert_eq!(
            (es.get(DOW_PROP), es.get(DEFAULT_EARNING), es.len()),
            (Some("[1,2,3,4,5,6,7]"), Some(""), 2)
        );
        let fl = FrontLoadTimeOffDistributionRuleConfig.default_values();
        assert_eq!((fl.get(MAX_HRS_PAID), fl.len()), (Some("8.0"), 3));
        assert!(
            NoTimeOffEarningDistributionRuleConfig
                .default_values()
                .is_empty()
        );
    }

    #[test]
    fn validation_wants_days_an_earning_and_for_front_load_positive_hours() {
        // Defaults fail only on the unselected earning.
        for c in [
            &EvenSpreadTimeOffDistributionRuleConfig as &dyn RuleConfig,
            &FrontLoadTimeOffDistributionRuleConfig,
        ] {
            assert_eq!(c.validate(&c.default_values()).len(), 1);
            let no_days = rule_params! { DEFAULT_EARNING => "00000000-0000-0000-0000-000000000004", DOW_PROP => "[]" };
            assert_eq!(c.validate(&no_days).len(), 1);
            assert!(
                c.validate(&rule_params! { DEFAULT_EARNING => "00000000-0000-0000-0000-000000000004" })
                    .is_empty()
            );
        }
        let zero = rule_params! { DEFAULT_EARNING => "00000000-0000-0000-0000-000000000004", MAX_HRS_PAID => "0" };
        assert_eq!(
            FrontLoadTimeOffDistributionRuleConfig.validate(&zero).len(),
            1
        );
        assert!(
            NoTimeOffEarningDistributionRuleConfig
                .validate(&RuleParams::new())
                .is_empty()
        );
    }

    /// Java's `NoTimeOffEarningDistributionRuleConfig` reports the time-off-earning class.
    #[test]
    fn the_no_distribution_config_reports_the_earning_class_as_java_does() {
        assert_eq!(
            NoTimeOffEarningDistributionRuleConfig.rule_class(),
            RuleClass::NoToe
        );
    }
}
