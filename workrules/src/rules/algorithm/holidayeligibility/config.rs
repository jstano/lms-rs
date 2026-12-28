//! Port of `com.unifocus.watson.common.labor.rules.algorithm.holidayeligibility.*RuleConfig`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/common/labor/rules/algorithm/holidayeligibility/`.
//! Names and messages are the English `res_*` bundle strings.
//!
//! `HolidayEligibilityRuleConfig` is the abstract base: its defaults and checks
//! are shared by every config here through [`base_defaults`] and
//! [`base_problems`].

use ids::EarningTypeId;
use super::util::{
    AVG_DAY_CALC_PERIOD, AVG_HRS_CAP, DAYS_IN_WORKWEEK, EARNING, ELIGIBLE_NOT_WORKED,
    ELIGIBLE_WORKED, INCLUDE_OT, LAST_X_VALUE, MAX_AVG_HRS, MAX_HRS_PAID, MIN_AVG_HRS,
    MIN_HRS_PAID, MIN_RATE, RATE_FACTOR, START_CALCULATION_FROM,
};
use crate::common::json_range_array::is_valid_json;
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

/// `DefaultPropertyFactory.HOLIDAY_EARNING_PROP`.
pub const HOLIDAY_EARNING_PROP: &str = "holidayEarning";
/// `AvgWeeklyHoursRuleConfig.WEEKS_BACK`.
pub const WEEKS_BACK: &str = "weeksBack";
/// `AvgWeeklyHoursRuleConfig.PAYMENT_BASIS`.
pub const PAYMENT_BASIS: &str = "paymentBasis";
/// `AvgHrsWithBeforeAndAfterRuleConfig.FACTOR`.
pub const FACTOR: &str = "factor";
/// `AvgHrsWithBeforeAndAfterRuleConfig.OTHER_EARNINGS`.
pub const OTHER_EARNINGS: &str = "otherEarnings";
/// `DefaultPropertyFactory.PRIMARY_FACTOR`.
pub const PRIMARY_FACTOR: &str = "primaryFactor";
/// `MIN_HRS_WORKED` of the two min/max-hours-worked configs.
pub const MIN_HRS_WORKED: &str = "minHrsWorked";
/// `MAX_HRS_WORKED` of the two min/max-hours-worked configs.
pub const MAX_HRS_WORKED: &str = "maxHrsWorked";
/// `HolidayNetMinMaxHrsWorkedRuleConfig.PAY_AT_RATE_WORKED`.
pub const PAY_AT_RATE_WORKED: &str = "payAtRateWorked";
/// `HolidayAvgHrsMinMaxHrsWorkedRuleConfig.MIN_HRS_WORKED_RANGE`.
pub const MIN_HRS_WORKED_RANGE: &str = "minHrsWorkedRange";

/// `AvgWeeklyHoursRuleConfig.getName()` (`res_avgWeeklyHours`).
pub const AVG_WEEKLY_HOURS_NAME: &str = "Average Weekly Hours";
/// `AvgHrsWithBeforeAndAfterRuleConfig.getName()`.
pub const AVG_HRS_BEFORE_AFTER_NAME: &str = "Average Hours with Worked Before and After Check";
/// `HolidayNetMinMaxHrsWorkedRuleConfig.getName()`.
pub const NET_MIN_MAX_NAME: &str = "Holiday Net Minimum Maximum Hours Worked";
/// `HolidayAvgHrsMinMaxHrsWorkedRuleConfig.getName()`.
pub const AVG_MIN_MAX_NAME: &str = "Holiday Average Hours Minimum Maximum Hours Worked";

/// `DefaultPropertyFactory.OTHER_PAY`.
pub const OTHER_PAY: &str = "otherPay";
/// `DefaultPropertyFactory.SECONDARY_FACTOR`.
pub const SECONDARY_FACTOR: &str = "secondaryFactor";
/// `DefaultPropertyFactory.SECONDARY_FACTOR_THRESHOLD`.
pub const SECONDARY_FACTOR_THRESHOLD: &str = "secondaryFactorThreshold";
/// `DefaultPropertyFactory.MIN_DAYS_PAID`.
pub const MIN_DAYS_PAID: &str = "minDaysPaid";
/// `MinDaysRuleConfig.MIN_DAYS_PAID_DAY_RANGE`.
pub const MIN_DAYS_PAID_DAY_RANGE: &str = "minDaysPaidRng";
/// `PercentOfPayRuleConfig.USE_DAILY_AVERAGE`.
pub const USE_DAILY_AVERAGE: &str = "useDailyAverage";
/// `MinMonthlyHrsRuleConfig.LAST_X_MONTHS`.
pub const LAST_X_MONTHS: &str = "lastXMonths";
/// `MinMonthlyHrsRuleConfig.MIN_MONTHLY_HRS`.
pub const MIN_MONTHLY_HRS: &str = "minMonthlyHrs";

/// `MinDaysRuleConfig.getName()` (`res_minDaysWorked`).
pub const MIN_DAYS_NAME: &str = "Minimum Days Worked";
/// `MinDaysPaidRuleConfig.getName()`.
pub const MIN_DAYS_PAID_NAME: &str = "Minimum Days Paid";
/// `MinMonthlyHrsRuleConfig.getName()`.
pub const MIN_MONTHLY_HRS_NAME: &str = "Minimum Monthly Hours";
/// `PercentOfPayRuleConfig.getName()`.
pub const PERCENT_OF_PAY_NAME: &str = "Percent of Pay";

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
fn earning_selected(name: &str, key: &str, p: &RuleParams, r: &mut ValidationResults) {
    if p.try_id_at::<EarningTypeId>(key).is_none() {
        r.push(format!("{name}: Earning must be selected."));
    }
}

/// `validateDoubleGreaterThanZero`: at least 0.01, not strictly positive.
fn gt_zero_double(name: &str, display: &str, value: f64, r: &mut ValidationResults) {
    if value < 0.01 {
        r.push(format!(
            "{name}: {display} must be greater than or equal to 0.01"
        ));
    }
}

fn gt_zero_int(name: &str, display: &str, value: i32, r: &mut ValidationResults) {
    if value <= 0 {
        r.push(format!("{name}: {display} must be greater than 0."));
    }
}

fn rate_and_earning_problems(name: &str, p: &RuleParams, r: &mut ValidationResults) {
    gte_zero(name, "Factor", p.double_at(RATE_FACTOR), r);
    gte_zero(name, "Minimum Rate", p.double_at(MIN_RATE), r);
    if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
        r.push(format!("{name}: Earning must be selected."));
    }
}

fn eligibility_defaults(p: &mut RuleParams) {
    p.set(MIN_AVG_HRS, "0");
    p.set(MAX_AVG_HRS, "12");
    p.set(RATE_FACTOR, "0.5");
    p.set(MIN_RATE, "0");
    p.set(EARNING, "");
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

/// `AvgWeeklyHoursRuleConfig`. Unlike its siblings it does **not** run the base
/// checks: it validates only the properties it lists, plus the days-per-week and
/// holiday types.
#[derive(Debug, Clone, Copy, Default)]
pub struct AvgWeeklyHoursRuleConfig;

impl RuleConfig for AvgWeeklyHoursRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::AvgWeeklyHoursHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        p.set(WEEKS_BACK, "13");
        p.set(HOLIDAY_EARNING_PROP, "");
        p.set(ELIGIBLE_WORKED, "true");
        p.set(ELIGIBLE_NOT_WORKED, "true");
        p.set(RATE_FACTOR, "1");
        p.set(PAYMENT_BASIS, "[[0,100,8]]");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let name = AVG_WEEKLY_HOURS_NAME;
        let mut r = ValidationResults::new();
        // Java tests `<= 0` but reports "greater than or equal to 0".
        if p.int_at(WEEKS_BACK) <= 0 {
            r.push(format!(
                "{name}: Weeks Back must be greater than or equal to 0."
            ));
        }
        if p.try_id_at::<EarningTypeId>(HOLIDAY_EARNING_PROP).is_none() {
            r.push(format!("{name}: Earning must be selected."));
        }
        gte_zero(name, "Factor", p.double_at(RATE_FACTOR), &mut r);
        if !is_valid_json(p.get(PAYMENT_BASIS).unwrap_or("")) {
            r.push(format!("{name}: Payment Basis is not in a valid format"));
        }
        if p.int_at(DAYS_IN_WORKWEEK) <= 0 {
            r.push(format!("{name}: Days In Work Week must be greater than 0."));
        }
        holiday_types_problem(name, &p, &mut r);
        r
    }
}

/// `AvgHrsWithBeforeAndAfterRuleConfig`. Its messages carry no rule-name prefix.
#[derive(Debug, Clone, Copy, Default)]
pub struct AvgHrsWithBeforeAndAfterRuleConfig;

impl RuleConfig for AvgHrsWithBeforeAndAfterRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::AvgHrsWithWorkedBeforeAndAfterHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        p.set(EARNING, "");
        p.set(ELIGIBLE_WORKED, "true");
        p.set(ELIGIBLE_NOT_WORKED, "true");
        p.set(FACTOR, "1");
        p.set(WORK_PRIOR_SCHEDULE, "true");
        p.set(WORK_FOLLOWING_SCHEDULE, "true");
        p.set(MIN_HRS_PAID, "0");
        p.set(MAX_HRS_PAID, "8");
        p.set(OTHER_EARNINGS, "[]");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        base_problems(AVG_HRS_BEFORE_AFTER_NAME, &p, &mut r);
        if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
            r.push("A valid earning type must be selected".to_string());
        }
        if p.double_at(FACTOR) <= 0.0 {
            r.push("Factor must be greater than 0".to_string());
        }
        let (min, max) = (p.double_at(MIN_HRS_PAID), p.double_at(MAX_HRS_PAID));
        if min < 0.0 {
            r.push("Minimum Hours Paid cannot be less than 0".to_string());
        }
        if max <= 0.0 || max < min {
            r.push(
                "Maximum Hours Paid must be greater than 0 and cannot be less than Minimum Hours Paid"
                    .to_string(),
            );
        }
        r
    }
}

fn holiday_types_problem(name: &str, p: &RuleParams, r: &mut ValidationResults) {
    match serde_json::from_str::<Vec<serde_json::Value>>(p.get(HOLIDAY_TYPES_PROP).unwrap_or("")) {
        Ok(types) if types.is_empty() => {
            r.push(format!("{name}: Holiday Types must not be empty."))
        }
        Ok(_) => {}
        Err(_) => r.push(format!("{name}: Holiday Types is not correctly formatted.")),
    }
}

/// The checks the two min/max-hours-worked configs share after the base ones.
fn min_max_problems(name: &str, p: &RuleParams, r: &mut ValidationResults) {
    if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
        r.push(format!("{name}: Earning must be selected."));
    }
    gte_zero(name, "Primary Factor", p.double_at(PRIMARY_FACTOR), r);
    let (min_paid, max_paid) = (p.double_at(MIN_HRS_PAID), p.double_at(MAX_HRS_PAID));
    gte_zero(name, "Minimum Hours Paid", min_paid, r);
    gte_zero(name, "Maximum Hours Paid", max_paid, r);
    if max_paid < min_paid {
        r.push(format!(
            "{name}: Maximum Hours Paid should be greater or equal to Minimum Hours Paid"
        ));
    }
    let (min_worked, max_worked) = (p.double_at(MIN_HRS_WORKED), p.double_at(MAX_HRS_WORKED));
    gte_zero(name, "Minimum Hours Worked", min_worked, r);
    gte_zero(name, "Maximum Hours Worked", max_worked, r);
    if max_worked < min_worked {
        r.push(format!(
            "{name}: Maximum Hours Worked should be greater or equal to Minimum Hours Worked"
        ));
    }
}

fn min_max_defaults(p: &mut RuleParams) {
    p.set(EARNING, "");
    p.set(PRIMARY_FACTOR, "0.5");
    p.set(MIN_HRS_PAID, "0.0");
    p.set(MAX_HRS_PAID, "8.0");
    p.set(MIN_HRS_WORKED, "0.0");
    p.set(MAX_HRS_WORKED, "0.0");
    p.set(WORK_PRIOR_SCHEDULE, "true");
    p.set(WORK_FOLLOWING_SCHEDULE, "true");
}

/// `HolidayNetMinMaxHrsWorkedRuleConfig`. Averages over `lastXDaysValue` = 365 by
/// default, and has no eligible-worked flags: the rule forces them.
#[derive(Debug, Clone, Copy, Default)]
pub struct HolidayNetMinMaxHrsWorkedRuleConfig;

impl RuleConfig for HolidayNetMinMaxHrsWorkedRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::NetMinMaxHoursWorkedHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        min_max_defaults(&mut p);
        p.set(LAST_X_VALUE, "365");
        p.set(PAY_AT_RATE_WORKED, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        base_problems(NET_MIN_MAX_NAME, &p, &mut r);
        min_max_problems(NET_MIN_MAX_NAME, &p, &mut r);
        r
    }
}

/// `HolidayAvgHrsMinMaxHrsWorkedRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct HolidayAvgHrsMinMaxHrsWorkedRuleConfig;

impl RuleConfig for HolidayAvgHrsMinMaxHrsWorkedRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::AvgHrsMinMaxHoursWorkedHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        min_max_defaults(&mut p);
        p.set(ELIGIBLE_WORKED, "true");
        p.set(ELIGIBLE_NOT_WORKED, "true");
        p.set(MIN_HRS_WORKED_RANGE, "365");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        base_problems(AVG_MIN_MAX_NAME, &p, &mut r);
        min_max_problems(AVG_MIN_MAX_NAME, &p, &mut r);
        gte_zero(
            AVG_MIN_MAX_NAME,
            "Hours Worked Range",
            f64::from(p.int_at(MIN_HRS_WORKED_RANGE)),
            &mut r,
        );
        r
    }
}

/// `MinDaysRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MinDaysRuleConfig;

impl RuleConfig for MinDaysRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::MinDaysWorkedHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        p.set(HOLIDAY_EARNING_PROP, "");
        p.set(ELIGIBLE_WORKED, "true");
        p.set(ELIGIBLE_NOT_WORKED, "true");
        p.set(RATE_FACTOR, "1");
        p.set(MIN_DAYS_PAID_DAY_RANGE, "365");
        p.set(MIN_DAYS_PAID, "30");
        p.set(MIN_HRS_PAID, "0");
        p.set(MAX_HRS_PAID, "8");
        p.set(WORK_PRIOR_SCHEDULE, "false");
        p.set(WORK_FOLLOWING_SCHEDULE, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let name = MIN_DAYS_NAME;
        let mut r = ValidationResults::new();
        base_problems(name, &p, &mut r);
        earning_selected(name, HOLIDAY_EARNING_PROP, &p, &mut r);
        if p.int_at(MIN_DAYS_PAID_DAY_RANGE) < p.int_at(MIN_DAYS_PAID) {
            r.push(format!(
                "{name}: Minimum Days Paid Day Range must be greater than or equal to Minimum Days Paid"
            ));
        }
        gte_zero(name, "Factor", p.double_at(RATE_FACTOR), &mut r);
        gt_zero_int(name, "Minimum Days Paid", p.int_at(MIN_DAYS_PAID), &mut r);
        gte_zero(
            name,
            "Minimum Hours Paid",
            p.double_at(MIN_HRS_PAID),
            &mut r,
        );
        gt_zero_double(
            name,
            "Maximum Hours Paid",
            p.double_at(MAX_HRS_PAID),
            &mut r,
        );
        r
    }
}

/// `MinDaysPaidRuleConfig`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MinDaysPaidRuleConfig;

impl RuleConfig for MinDaysPaidRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::MinDaysPaidHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        p.set(EARNING, "");
        p.set(ELIGIBLE_WORKED, "true");
        p.set(ELIGIBLE_NOT_WORKED, "true");
        p.set(OTHER_PAY, "[]");
        p.set(MIN_DAYS_PAID, "1");
        p.set(MIN_HRS_PAID, "6.0");
        p.set(PRIMARY_FACTOR, "0.5");
        p.set(SECONDARY_FACTOR, "1.0");
        p.set(SECONDARY_FACTOR_THRESHOLD, "8.0");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let name = MIN_DAYS_PAID_NAME;
        let mut r = ValidationResults::new();
        base_problems(name, &p, &mut r);
        earning_selected(name, EARNING, &p, &mut r);
        gt_zero_int(name, "Minimum Days Paid", p.int_at(MIN_DAYS_PAID), &mut r);
        gte_zero(
            name,
            "Minimum Hours Paid",
            p.double_at(MIN_HRS_PAID),
            &mut r,
        );
        gte_zero(name, "Primary Factor", p.double_at(PRIMARY_FACTOR), &mut r);
        gte_zero(
            name,
            "Secondary Factor",
            p.double_at(SECONDARY_FACTOR),
            &mut r,
        );
        gte_zero(
            name,
            "Secondary Factor Threshold",
            p.double_at(SECONDARY_FACTOR_THRESHOLD),
            &mut r,
        );
        r
    }
}

/// `MinMonthlyHrsRuleConfig`. It builds its defaults from scratch rather than
/// from the base: there is no `avgDayCalcPeriod`, `lastXDaysValue`,
/// `daysInWorkWeek` or `startCalculationFrom`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MinMonthlyHrsRuleConfig;

impl RuleConfig for MinMonthlyHrsRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::MinMonthlyHrsHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(LAST_X_MONTHS, "3");
        p.set(MIN_MONTHLY_HRS, "90");
        p.set(INCLUDE_OT, "false");
        p.set(AVG_HRS_CAP, "12");
        p.set(MIN_AVG_HRS, "0");
        p.set(MAX_AVG_HRS, "12");
        p.set(MIN_HRS_PAID, "0");
        p.set(MAX_HRS_PAID, "8");
        p.set(RATE_FACTOR, "0.5");
        p.set(MIN_RATE, "0");
        p.set(EARNING, "");
        p.set(ELIGIBLE_WORKED, "false");
        p.set(ELIGIBLE_NOT_WORKED, "false");
        p.set(HOLIDAY_TYPES_PROP, "[]");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let name = MIN_MONTHLY_HRS_NAME;
        let mut r = ValidationResults::new();
        gte_zero(
            name,
            "Minimum Monthly Hours",
            p.double_at(MIN_MONTHLY_HRS),
            &mut r,
        );
        gte_zero(name, "Average Hours Cap", p.double_at(AVG_HRS_CAP), &mut r);
        gte_zero(
            name,
            "Minimum Average Hours",
            p.double_at(MIN_AVG_HRS),
            &mut r,
        );
        gte_zero(
            name,
            "Maximum Average Hours",
            p.double_at(MAX_AVG_HRS),
            &mut r,
        );
        gte_zero(
            name,
            "Minimum Hours Paid",
            p.double_at(MIN_HRS_PAID),
            &mut r,
        );
        gte_zero(
            name,
            "Maximum Hours Paid",
            p.double_at(MAX_HRS_PAID),
            &mut r,
        );
        gte_zero(name, "Factor", p.double_at(RATE_FACTOR), &mut r);
        gte_zero(name, "Minimum Rate", p.double_at(MIN_RATE), &mut r);
        holiday_types_problem(name, &p, &mut r);
        gt_zero_int(name, "Last X Months", p.int_at(LAST_X_MONTHS), &mut r);
        earning_selected(name, EARNING, &p, &mut r);
        r
    }
}

/// `PercentOfPayRuleConfig`. The earning may be an hours or a cost type.
#[derive(Debug, Clone, Copy, Default)]
pub struct PercentOfPayRuleConfig;

impl RuleConfig for PercentOfPayRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::PercentOfPayHer
    }
    fn default_values(&self) -> RuleParams {
        let mut p = base_defaults();
        p.set(EARNING, "");
        p.set(ELIGIBLE_WORKED, "true");
        p.set(ELIGIBLE_NOT_WORKED, "true");
        p.set(RATE_FACTOR, ".05");
        p.set(OTHER_PAY, "[]");
        p.set(MIN_DAYS_PAID, "1");
        p.set(USE_DAILY_AVERAGE, "false");
        p.set(WORK_PRIOR_SCHEDULE, "true");
        p.set(WORK_FOLLOWING_SCHEDULE, "true");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = params.fixed(&self.default_values());
        let name = PERCENT_OF_PAY_NAME;
        let mut r = ValidationResults::new();
        base_problems(name, &p, &mut r);
        earning_selected(name, EARNING, &p, &mut r);
        gt_zero_double(name, "Factor", p.double_at(RATE_FACTOR), &mut r);
        gt_zero_int(name, "Minimum Days Paid", p.int_at(MIN_DAYS_PAID), &mut r);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(config: &dyn RuleConfig) -> RuleParams {
        let mut p = config.default_values();
        p.set(EARNING, "00000000-0000-0000-0000-000000000003");
        p.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");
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
        no.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000002\"]");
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

    #[test]
    fn weekly_hours_skips_the_base_checks_and_reports_its_own() {
        let mut p = AvgWeeklyHoursRuleConfig.default_values();
        p.set(HOLIDAY_EARNING_PROP, "00000000-0000-0000-0000-000000000004");
        p.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");

        assert!(
            AvgWeeklyHoursRuleConfig.validate(&p).is_empty(),
            "average hours cap is not checked"
        );
        p.set(WEEKS_BACK, "0");
        p.set(PAYMENT_BASIS, "oops");
        let r = AvgWeeklyHoursRuleConfig.validate(&p);
        assert_eq!(
            r,
            vec![
                "Average Weekly Hours: Weeks Back must be greater than or equal to 0.".to_string(),
                "Average Weekly Hours: Payment Basis is not in a valid format".to_string(),
            ]
        );
    }

    #[test]
    fn before_and_after_messages_have_no_name_prefix() {
        let mut p = AvgHrsWithBeforeAndAfterRuleConfig.default_values();
        p.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");
        p.set(MAX_HRS_PAID, "0");
        let r = AvgHrsWithBeforeAndAfterRuleConfig.validate(&p);
        assert_eq!(
            r,
            vec![
                "A valid earning type must be selected".to_string(),
                "Maximum Hours Paid must be greater than 0 and cannot be less than Minimum Hours Paid".to_string(),
            ]
        );
    }

    #[test]
    fn min_max_configs_compare_paid_and_worked_bounds() {
        for (config, name) in [
            (
                &HolidayNetMinMaxHrsWorkedRuleConfig as &dyn RuleConfig,
                NET_MIN_MAX_NAME,
            ),
            (&HolidayAvgHrsMinMaxHrsWorkedRuleConfig, AVG_MIN_MAX_NAME),
        ] {
            let mut p = config.default_values();
            p.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");
            p.set(EARNING, "00000000-0000-0000-0000-000000000002");
            assert!(config.validate(&p).is_empty());
            p.set(MIN_HRS_PAID, "9");
            p.set(MIN_HRS_WORKED, "5");
            p.set(MAX_HRS_WORKED, "4");
            let r = config.validate(&p);
            assert_eq!(
                r,
                vec![
                    format!(
                        "{name}: Maximum Hours Paid should be greater or equal to Minimum Hours Paid"
                    ),
                    format!(
                        "{name}: Maximum Hours Worked should be greater or equal to Minimum Hours Worked"
                    ),
                ]
            );
        }
        assert_eq!(
            HolidayNetMinMaxHrsWorkedRuleConfig
                .default_values()
                .get(LAST_X_VALUE),
            Some("365")
        );
        assert!(
            !HolidayNetMinMaxHrsWorkedRuleConfig
                .default_values()
                .contains(ELIGIBLE_WORKED)
        );
    }

    #[test]
    fn min_days_checks_the_range_against_the_days_and_the_max_paid() {
        let mut p = MinDaysRuleConfig.default_values();
        p.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");
        p.set(HOLIDAY_EARNING_PROP, "00000000-0000-0000-0000-000000000003");
        assert!(MinDaysRuleConfig.validate(&p).is_empty());
        p.set(MIN_DAYS_PAID_DAY_RANGE, "10");
        p.set(MAX_HRS_PAID, "0");
        assert_eq!(
            MinDaysRuleConfig.validate(&p),
            vec![
                "Minimum Days Worked: Minimum Days Paid Day Range must be greater than or equal to Minimum Days Paid".to_string(),
                "Minimum Days Worked: Maximum Hours Paid must be greater than or equal to 0.01".to_string(),
            ]
        );
    }

    #[test]
    fn min_days_paid_and_percent_of_pay_validate() {
        let mut p = MinDaysPaidRuleConfig.default_values();
        p.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");
        p.set(EARNING, "00000000-0000-0000-0000-000000000003");
        assert!(MinDaysPaidRuleConfig.validate(&p).is_empty());
        p.set(SECONDARY_FACTOR_THRESHOLD, "-1");
        p.set(MIN_DAYS_PAID, "0");
        assert_eq!(
            MinDaysPaidRuleConfig.validate(&p),
            vec![
                "Minimum Days Paid: Minimum Days Paid must be greater than 0.".to_string(),
                "Minimum Days Paid: Secondary Factor Threshold must be greater than or equal to 0."
                    .to_string(),
            ]
        );
        let mut q = PercentOfPayRuleConfig.default_values();
        q.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");
        q.set(EARNING, "00000000-0000-0000-0000-000000000003");
        assert!(PercentOfPayRuleConfig.validate(&q).is_empty());
        q.set(RATE_FACTOR, "0");
        assert_eq!(
            PercentOfPayRuleConfig.validate(&q),
            vec!["Percent of Pay: Factor must be greater than or equal to 0.01".to_string()]
        );
    }

    #[test]
    fn min_monthly_hours_has_its_own_defaults_and_checks() {
        let d = MinMonthlyHrsRuleConfig.default_values();
        assert!(!d.contains(START_CALCULATION_FROM) && !d.contains(DAYS_IN_WORKWEEK));
        assert_eq!(d.get(MIN_MONTHLY_HRS), Some("90"));
        let mut p = d;
        p.set(HOLIDAY_TYPES_PROP, "[\"00000000-0000-0000-0000-000000000001\"]");
        p.set(EARNING, "00000000-0000-0000-0000-000000000003");
        assert!(MinMonthlyHrsRuleConfig.validate(&p).is_empty());
        p.set(LAST_X_MONTHS, "0");
        assert_eq!(
            MinMonthlyHrsRuleConfig.validate(&p),
            vec!["Minimum Monthly Hours: Last X Months must be greater than 0.".to_string()]
        );
    }
}
