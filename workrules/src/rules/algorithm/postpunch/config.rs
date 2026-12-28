//! Port of `com.unifocus.watson.common.labor.rules.algorithm.postpunch.*RuleConfig`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/common/labor/rules/algorithm/postpunch/`.
//! Names are the English `res_*` bundle strings.

use ids::EarningTypeId;
use crate::common::json_resource_map::is_valid_resource_map;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::algorithm::shiftearning::config::{
    ACTUAL_PUNCH_PROP, FIRST_BREAK_LIMIT, FIRST_MIN_SHIFT_LENGTH, MIN_BREAK_LENGTH,
    SEC_BREAK_LIMIT, SEC_MIN_SHIFT_LENGTH,
};
use crate::rules::params::RuleParams;
use crate::rules::rule_class::RuleClass;
use crate::rules::rule_config::{
    RuleConfig, ValidationResults, priority_default_values, priority_of,
};

/// `NoOpPostPunchRuleConfig.getName()` (`res_noOpPostPunch`).
pub const NO_OP_POST_PUNCH_NAME: &str = "No Op Post Punch";

/// `ShortBreakPostPunchRuleConfig.MIN_BREAK_TIME_PROP`.
pub const MIN_BREAK_TIME_PROP: &str = "minBreakTime";
/// `ShortBreakPostPunchRuleConfig.MESSAGE_PROP`.
pub const MESSAGE_PROP: &str = "message";
/// `ShortBreakPostPunchRuleConfig.EARNING_HOURS_PROP`.
pub const EARNING_HOURS_PROP: &str = "earningHours";
/// `ShortBreakPostPunchRuleConfig.CHECK_FOR_ONLY_ONE_EARNING`.
pub const CHECK_FOR_ONLY_ONE_EARNING: &str = "checkForOnlyOneEarning";
/// `ShortBreakPostPunchRuleConfig.getName()` (`res_shortBreakPostPunch`).
pub const SHORT_BREAK_NAME: &str = "Short Break Post Punch";
/// `AbstractRuleConfig.SMALLEST_VALID_DOUBLE`.
const SMALLEST_VALID_DOUBLE: f64 = 0.01;

/// `MissingMealBreakRuleConfig.FIRST_MISSING_BREAK_MESSAGE`.
pub const FIRST_MISSING_BREAK_MESSAGE: &str = "firstMissingBreakMessage";
/// `MissingMealBreakRuleConfig.SECOND_MISSING_BREAK_MESSAGE`.
pub const SECOND_MISSING_BREAK_MESSAGE: &str = "secondMissingBreakMessage";
/// `MissingMealBreakRuleConfig.NO_BREAK_VIOLATION_MESSAGE`.
pub const NO_BREAK_VIOLATION_MESSAGE: &str = "noBreakViolationMessage";
/// `MissingMealBreakRuleConfig.BREAK_TIME_VIOLATION_MESSAGE`.
pub const BREAK_TIME_VIOLATION_MESSAGE: &str = "breakTimeViolationMessage";
/// `MissingMealBreakRuleConfig.getName()` (`res_missingMealBreakRuleName`).
pub const MISSING_MEAL_BREAK_NAME: &str = "Missing Meal Break";

/// `MissingMealBreakRuleConfig` (a `PriorityRuleConfig`).
#[derive(Debug, Clone, Copy, Default)]
pub struct MissingMealBreakRuleConfig;

impl RuleConfig for MissingMealBreakRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::MissingMealBreakPpr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = priority_default_values();
        p.set(FIRST_BREAK_LIMIT, "5.0");
        p.set(FIRST_MIN_SHIFT_LENGTH, "5.0");
        p.set(MIN_BREAK_LENGTH, "0.5");
        p.set(SEC_BREAK_LIMIT, "10.0");
        p.set(SEC_MIN_SHIFT_LENGTH, "10.0");
        p.set(ACTUAL_PUNCH_PROP, "true");
        p.set(FIRST_MISSING_BREAK_MESSAGE, "");
        p.set(SECOND_MISSING_BREAK_MESSAGE, "");
        p.set(NO_BREAK_VIOLATION_MESSAGE, "");
        p.set(BREAK_TIME_VIOLATION_MESSAGE, "");
        p
    }
    /// Each of the four messages must be non-empty; like the other post-punch configs
    /// that check strings, the message is not prefixed with the rule's name.
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        for (key, label) in [
            (FIRST_MISSING_BREAK_MESSAGE, "First Missing Break Message"),
            (SECOND_MISSING_BREAK_MESSAGE, "Second Missing Break Message"),
            (NO_BREAK_VIOLATION_MESSAGE, "No Break Violation Message"),
            (BREAK_TIME_VIOLATION_MESSAGE, "Break Time Violation Message"),
        ] {
            if p.get(key).unwrap_or("").is_empty() {
                r.push(format!(
                    "{MISSING_MEAL_BREAK_NAME}: {label} must not be empty."
                ));
            }
        }
        r
    }
    fn priority(&self, params: &RuleParams) -> Option<i32> {
        Some(priority_of(self, params))
    }
}

/// `AssignmentSelectionRuleConfig.getName()` (`res_assignmentSelectionRuleName`).
pub const LABOR_STRUCTURE_SELECTION_NAME: &str = "Job Selection";

/// `AssignmentSelectionRuleConfig`: a `PriorityRuleConfig` with no settings of its own.
///
/// The rule it configures is not ported yet; the config exists so the runner can sort
/// its rule items by priority.
#[derive(Debug, Clone, Copy, Default)]
pub struct LaborStructureSelectionRuleConfig;

impl RuleConfig for LaborStructureSelectionRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::LaborStructureSelectionPpr
    }
    fn default_values(&self) -> RuleParams {
        priority_default_values()
    }
    fn priority(&self, params: &RuleParams) -> Option<i32> {
        Some(priority_of(self, params))
    }
}

/// `ScheduleValidationAttestationPostPunchRuleConfig.LONG_SHIFT_ENABLED`.
pub const LONG_SHIFT_ENABLED: &str = "longShiftEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.LONG_SHIFT_THRESHOLD`.
pub const LONG_SHIFT_THRESHOLD: &str = "longShiftThreshold";
/// `ScheduleValidationAttestationPostPunchRuleConfig.SHORT_SHIFT_ENABLED`.
pub const SHORT_SHIFT_ENABLED: &str = "shortShiftEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.SHORT_SHIFT_THRESHOLD`.
pub const SHORT_SHIFT_THRESHOLD: &str = "shortShiftThreshold";
/// `ScheduleValidationAttestationPostPunchRuleConfig.EARLY_IN_ENABLED`.
pub const EARLY_IN_ENABLED: &str = "earlyInEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.EARLY_IN_THRESHOLD`.
pub const EARLY_IN_THRESHOLD: &str = "earlyInThreshold";
/// `ScheduleValidationAttestationPostPunchRuleConfig.LATE_IN_ENABLED`.
pub const LATE_IN_ENABLED: &str = "lateInEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.LATE_IN_THRESHOLD`.
pub const LATE_IN_THRESHOLD: &str = "lateInThreshold";
/// `ScheduleValidationAttestationPostPunchRuleConfig.EARLY_OUT_ENABLED`.
pub const EARLY_OUT_ENABLED: &str = "earlyOutEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.EARLY_OUT_THRESHOLD`.
pub const EARLY_OUT_THRESHOLD: &str = "earlyOutThreshold";
/// `ScheduleValidationAttestationPostPunchRuleConfig.LATE_OUT_ENABLED`.
pub const LATE_OUT_ENABLED: &str = "lateOutEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.LATE_OUT_THRESHOLD`.
pub const LATE_OUT_THRESHOLD: &str = "lateOutThreshold";
/// `ScheduleValidationAttestationPostPunchRuleConfig.SHORT_BREAK_ENABLED`.
pub const SHORT_BREAK_ENABLED: &str = "shortBreakEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.MISSED_BREAK_ENABLED`.
pub const MISSED_BREAK_ENABLED: &str = "missedBreakEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.NOT_SCHEDULED_ENABLED`.
pub const NOT_SCHEDULED_ENABLED: &str = "notScheduledEnabled";
/// `ScheduleValidationAttestationPostPunchRuleConfig.PRE_PUNCH_LIMIT`.
pub const PRE_PUNCH_LIMIT: &str = "prePunchLimit";
/// `ScheduleValidationAttestationPostPunchRuleConfig.POST_PUNCH_LIMIT`.
pub const POST_PUNCH_LIMIT: &str = "postPunchLimit";
/// `ScheduleValidationAttestationPostPunchRuleConfig.CUSTOM_PROMPT`.
pub const CUSTOM_PROMPT: &str = "customPrompt";
/// `ScheduleValidationAttestationPostPunchRuleConfig.getName()`.
pub const SCHEDULE_VALIDATION_ATTESTATION_NAME: &str = "Schedule Validation Attestation";

/// `ScheduleValidationAttestationPostPunchRuleConfig`. Unlike the other post-punch
/// prompts it is **not** a priority config: no `priority` setting.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScheduleValidationAttestationPostPunchRuleConfig;

impl RuleConfig for ScheduleValidationAttestationPostPunchRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::ScheduleValidationAttestationPpr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = RuleParams::new();
        for key in [
            LONG_SHIFT_ENABLED,
            SHORT_SHIFT_ENABLED,
            EARLY_IN_ENABLED,
            EARLY_OUT_ENABLED,
            LATE_IN_ENABLED,
            LATE_OUT_ENABLED,
            SHORT_BREAK_ENABLED,
            MISSED_BREAK_ENABLED,
            NOT_SCHEDULED_ENABLED,
        ] {
            p.set(key, "false");
        }
        for key in [
            LONG_SHIFT_THRESHOLD,
            SHORT_SHIFT_THRESHOLD,
            EARLY_IN_THRESHOLD,
            EARLY_OUT_THRESHOLD,
            LATE_IN_THRESHOLD,
            LATE_OUT_THRESHOLD,
        ] {
            p.set(key, "0.0");
        }
        p.set(MIN_BREAK_LENGTH, "0.5");
        p.set(MIN_SHIFT_LENGTH_PROP, "3.0");
        p.set(FIRST_BREAK_LIMIT, "5.0");
        p.set(FIRST_MIN_SHIFT_LENGTH, "5.0");
        p.set(SEC_BREAK_LIMIT, "10.0");
        p.set(SEC_MIN_SHIFT_LENGTH, "10.0");
        p.set(ACTUAL_PUNCH_PROP, "true");
        p.set(PRE_PUNCH_LIMIT, "4.0");
        p.set(POST_PUNCH_LIMIT, "4.0");
        p.set(CUSTOM_PROMPT, "");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let name = SCHEDULE_VALIDATION_ATTESTATION_NAME;
        let mut r = ValidationResults::new();
        for (key, label) in [
            (LONG_SHIFT_THRESHOLD, "Long Shift Threshold"),
            (SHORT_SHIFT_THRESHOLD, "Short Shift Threshold"),
            (EARLY_IN_THRESHOLD, "Early In Threshold"),
            (LATE_IN_THRESHOLD, "Late In Threshold"),
            (EARLY_OUT_THRESHOLD, "Early Out Threshold"),
            (LATE_OUT_THRESHOLD, "Late Out Threshold"),
            (MIN_BREAK_LENGTH, "Minimum Break Length"),
            (MIN_SHIFT_LENGTH_PROP, "Minimum Shift Length"),
            (FIRST_BREAK_LIMIT, "First Break Limit"),
            (FIRST_MIN_SHIFT_LENGTH, "First Minimum Shift Length"),
            (SEC_BREAK_LIMIT, "Second Break Limit"),
            (SEC_MIN_SHIFT_LENGTH, "Second Minimum Shift Length"),
            (PRE_PUNCH_LIMIT, "Pre Punch Limit"),
            (POST_PUNCH_LIMIT, "Post Punch Limit"),
        ] {
            if p.double_at(key) < 0.0 {
                r.push(format!(
                    "{name}: {label} must be greater than or equal to 0."
                ));
            }
        }
        if p.double_at(MIN_SHIFT_LENGTH_PROP) < SMALLEST_VALID_DOUBLE {
            r.push(format!(
                "{name}: Minimum Shift Length must be greater than or equal to {SMALLEST_VALID_DOUBLE}"
            ));
        }
        if p.get(CUSTOM_PROMPT).unwrap_or("").is_empty() {
            r.push(format!("{name}: Custom Prompt must not be empty."));
        }
        r
    }
}

/// `MissingBreakPostPunchRuleConfig.MIN_SHIFT_LENGTH_PROP`.
pub const MIN_SHIFT_LENGTH_PROP: &str = "minShiftLength";
/// `MissingBreakPostPunchRuleConfig.CHECK_MISSING_BREAKS_PROP`.
pub const CHECK_MISSING_BREAKS_PROP: &str = "checkMissingBreaks";
/// `MissingBreakPostPunchRuleConfig.FIRST_LATE_BREAK_MESSAGE_PROP`.
pub const FIRST_LATE_BREAK_MESSAGE_PROP: &str = "firstLateBreakMessage";
/// `MissingBreakPostPunchRuleConfig.SECOND_LATE_BREAK_MESSAGE_PROP`.
pub const SECOND_LATE_BREAK_MESSAGE_PROP: &str = "secondLateBreakMessage";
/// `MissingBreakPostPunchRuleConfig.CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE`.
pub const CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE: &str = "checkForInBackPunches";
/// `MissingBreakPostPunchRuleConfig.getName()` (`res_missingBreakPostPunch`).
pub const MISSING_BREAK_NAME: &str = "Missing Break Post Punch";

/// `MissingBreakPostPunchRuleConfig` (a `PriorityRuleConfig`).
#[derive(Debug, Clone, Copy, Default)]
pub struct MissingBreakPostPunchRuleConfig;

impl RuleConfig for MissingBreakPostPunchRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::MissingBreakPpr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = priority_default_values();
        p.set(EARNING, "");
        p.set(EARNING_HOURS_PROP, "0");
        p.set(MIN_SHIFT_LENGTH_PROP, "3.0");
        p.set(MAX_HOURS_WORKED_PROP, "24.0");
        p.set(FIRST_BREAK_LIMIT, "5.0");
        p.set(FIRST_MIN_SHIFT_LENGTH, "5.0");
        p.set(MIN_BREAK_LENGTH, "0.5");
        p.set(SEC_BREAK_LIMIT, "10.0");
        p.set(SEC_MIN_SHIFT_LENGTH, "10.0");
        p.set(ACTUAL_PUNCH_PROP, "true");
        p.set(FIRST_MISSING_BREAK_MESSAGE, "");
        p.set(SECOND_MISSING_BREAK_MESSAGE, "");
        p.set(CHECK_MISSING_BREAKS_PROP, "true");
        p.set(CHECK_FOR_REJECTED_PUNCHES, "false");
        p.set(CHECK_FOR_ONLY_ONE_EARNING, "false");
        p.set(FIRST_LATE_BREAK_MESSAGE_PROP, "");
        p.set(SECOND_LATE_BREAK_MESSAGE_PROP, "");
        p.set(CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let name = MISSING_BREAK_NAME;
        let mut r = ValidationResults::new();
        if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
            r.push(format!("{name}: Earning must be greater than 0."));
        }
        for (key, label) in [
            (EARNING_HOURS_PROP, "Earning Hours"),
            (MIN_SHIFT_LENGTH_PROP, "Minimum Shift Length"),
            (MAX_HOURS_WORKED_PROP, "Maximum Hours Worked"),
        ] {
            if p.double_at(key) < SMALLEST_VALID_DOUBLE {
                r.push(format!(
                    "{name}: {label} must be greater than or equal to {SMALLEST_VALID_DOUBLE}"
                ));
            }
        }
        for (key, label) in [
            (FIRST_MISSING_BREAK_MESSAGE, "First Missing Break Message"),
            (SECOND_MISSING_BREAK_MESSAGE, "Second Missing Break Message"),
            (FIRST_LATE_BREAK_MESSAGE_PROP, "First Late Break Message"),
            (SECOND_LATE_BREAK_MESSAGE_PROP, "Second Late Break Message"),
        ] {
            if p.get(key).unwrap_or("").is_empty() {
                r.push(format!("{name}: {label} must not be empty."));
            }
        }
        r
    }
    fn priority(&self, params: &RuleParams) -> Option<i32> {
        Some(priority_of(self, params))
    }
}

/// `CertificationExpirationRuleConfig.START_DAYS_UNTIL_EXPIRATION`.
pub const START_DAYS_UNTIL_EXPIRATION: &str = "startDaysUntilExpiration";
/// `CertificationExpirationRuleConfig.STOP_DAYS_UNTIL_EXPIRATION`.
pub const STOP_DAYS_UNTIL_EXPIRATION: &str = "stopDaysUntilExpiration";
/// `CertificationExpirationRuleConfig.getName()` (`res_certificationExpiration`).
pub const CERTIFICATION_EXPIRATION_NAME: &str = "Certification Expiration";
/// `CertificationExpirationRuleConfig.DESCRIPTION`.
pub const CERTIFICATION_EXPIRATION_DESCRIPTION: &str = "Notify employee that they have a certification that expires within configured days for selected punches";

/// `CertificationExpirationRuleConfig` (a `PriorityRuleConfig`). The four
/// `notifyOn…Punch` settings are shared with `PromptForFixedHoursEarning` but default
/// to **true** here.
#[derive(Debug, Clone, Copy, Default)]
pub struct CertificationExpirationRuleConfig;

impl RuleConfig for CertificationExpirationRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::CertExpirationPpr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = priority_default_values();
        p.set(NOTIFY_ON_IN_PUNCH, "true");
        p.set(NOTIFY_ON_BREAK_PUNCH, "true");
        p.set(NOTIFY_ON_BACK_PUNCH, "true");
        p.set(NOTIFY_ON_OUT_PUNCH, "true");
        p.set(START_DAYS_UNTIL_EXPIRATION, "0");
        p.set(STOP_DAYS_UNTIL_EXPIRATION, "15");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let name = CERTIFICATION_EXPIRATION_NAME;
        let (start, stop) = (
            p.int_at(START_DAYS_UNTIL_EXPIRATION),
            p.int_at(STOP_DAYS_UNTIL_EXPIRATION),
        );
        let mut r = ValidationResults::new();
        if start < 0 {
            r.push(format!(
                "{name}: Start Days Until Expiration must be greater than or equal to 0."
            ));
        }
        if stop < 0 {
            r.push(format!(
                "{name}: Stop Days Until Expiration must be greater than or equal to 0."
            ));
        }
        if stop < start {
            r.push(format!(
                "{name}: Stop Days Until Expiration must be greater than or equal to Start Days Until Expiration"
            ));
        }
        r
    }
    fn priority(&self, params: &RuleParams) -> Option<i32> {
        Some(priority_of(self, params))
    }
}

/// `PromptForFixedHoursEarningRuleConfig.EARNING_TO_BE_ASSIGNED`.
pub const EARNING_TO_BE_ASSIGNED: &str = "earningToBeAssigned";
/// `PromptForFixedHoursEarningRuleConfig.HOURS_TO_ASSIGN_TO_EARNING`.
pub const HOURS_TO_ASSIGN_TO_EARNING: &str = "valueOfEarningToBeAssigned";
/// `PromptForFixedHoursEarningRuleConfig.MIN_HOURS`.
pub const MIN_HOURS: &str = "minHours";
/// `PromptForFixedHoursEarningRuleConfig.MAX_HOURS_WORKED_PROP`.
pub const MAX_HOURS_WORKED_PROP: &str = "maxHoursWorked";
/// `PromptForFixedHoursEarningRuleConfig.NOTIFY_ON_IN_PUNCH`.
pub const NOTIFY_ON_IN_PUNCH: &str = "notifyOnInPunch";
/// `PromptForFixedHoursEarningRuleConfig.NOTIFY_ON_OUT_PUNCH`.
pub const NOTIFY_ON_OUT_PUNCH: &str = "notifyOnOutPunch";
/// `PromptForFixedHoursEarningRuleConfig.NOTIFY_ON_BREAK_PUNCH`.
pub const NOTIFY_ON_BREAK_PUNCH: &str = "notifyOnBreakPunch";
/// `PromptForFixedHoursEarningRuleConfig.NOTIFY_ON_BACK_PUNCH`.
pub const NOTIFY_ON_BACK_PUNCH: &str = "notifyOnBackPunch";
/// `PromptForFixedHoursEarningRuleConfig.SHIFT_HOURS_FOR_OUT_PUNCH`.
pub const SHIFT_HOURS_FOR_OUT_PUNCH: &str = "shiftHoursForOutPunch";
/// `PromptForFixedHoursEarningRuleConfig.USE_SHIFT_DATE`.
pub const USE_SHIFT_DATE: &str = "useShiftDate";
/// `PromptForFixedHoursEarningRuleConfig.PRE_SCREEN_VALIDATION`.
pub const PRE_SCREEN_VALIDATION: &str = "preScreenValidation";
/// `PromptForFixedHoursEarningRuleConfig.CHECK_FOR_REJECTED_PUNCHES`.
pub const CHECK_FOR_REJECTED_PUNCHES: &str = "checkForRejectedPunches";
/// `PromptForFixedHoursEarningRuleConfig.getName()` (`res_promptFixedHoursEarningPostPunch`).
pub const PROMPT_FIXED_HOURS_NAME: &str = "Prompt For Fixed Hours Earning";

/// `PromptForFixedHoursEarningRuleConfig` (a `PriorityRuleConfig`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PromptForFixedHoursEarningRuleConfig;

impl RuleConfig for PromptForFixedHoursEarningRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::PromptFixedHrsEarnPpr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = priority_default_values();
        p.set(EARNING_TO_BE_ASSIGNED, "");
        p.set(HOURS_TO_ASSIGN_TO_EARNING, "1");
        p.set(DEFAULT_MESSAGE, "");
        p.set(RESOURCE_MESSAGE_MAP, "{}");
        p.set(MIN_HOURS, "3.5");
        p.set(NOTIFY_ON_IN_PUNCH, "false");
        p.set(NOTIFY_ON_BREAK_PUNCH, "false");
        p.set(NOTIFY_ON_BACK_PUNCH, "false");
        p.set(NOTIFY_ON_OUT_PUNCH, "true");
        p.set(SHIFT_HOURS_FOR_OUT_PUNCH, "false");
        p.set(USE_SHIFT_DATE, "false");
        p.set(PRE_SCREEN_VALIDATION, "false");
        p.set(CHECK_FOR_REJECTED_PUNCHES, "false");
        p.set(MAX_HOURS_WORKED_PROP, "24.0");
        p.set(CHECK_FOR_ONLY_ONE_EARNING, "false");
        p
    }
    /// Messages carry no rule-name prefix, as for the other post-punch prompts.
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        if p.try_id_at::<EarningTypeId>(EARNING_TO_BE_ASSIGNED).is_none() {
            r.push("Earning Type must be selected.".to_string());
        }
        if p.double_at(HOURS_TO_ASSIGN_TO_EARNING) <= 0.0 {
            r.push("Earning Hours must be greater than 0.".to_string());
        }
        if p.double_at(MIN_HOURS) < 0.0 {
            r.push("Min Hours Worked must be greater than or equal to 0.".to_string());
        }
        if p.get(DEFAULT_MESSAGE).unwrap_or("").is_empty() {
            r.push("Default Message must not be empty.".to_string());
        }
        if !is_valid_resource_map(p.get(RESOURCE_MESSAGE_MAP)) {
            r.push(
                "Resource Message Map must be a valid JSON map with supported language as key \
                 and non empty message as value.  ex. {\"en\":\"Hello\", \"es\":\"Hola\"}"
                    .to_string(),
            );
        }
        if p.double_at(MAX_HOURS_WORKED_PROP) < SMALLEST_VALID_DOUBLE {
            r.push(format!(
                "Maximum Hours Worked must be greater than or equal to {SMALLEST_VALID_DOUBLE}"
            ));
        }
        r
    }
    fn priority(&self, params: &RuleParams) -> Option<i32> {
        Some(priority_of(self, params))
    }
}

/// `UnderReportedTipsOnOutRuleConfig.DEFAULT_MESSAGE`.
pub const DEFAULT_MESSAGE: &str = "defaultMessage";
/// `UnderReportedTipsOnOutRuleConfig.RESOURCE_MESSAGE_MAP`.
pub const RESOURCE_MESSAGE_MAP: &str = "resourceMessageMap";
/// `UnderReportedTipsOnOutRuleConfig.getName()` (`res_underReportedTipsOnOutPunch`).
pub const UNDER_REPORTED_TIPS_NAME: &str = "Under-Reported Tips On Out Punch";

/// `UnderReportedTipsOnOutRuleConfig` (a `PriorityRuleConfig`).
#[derive(Debug, Clone, Copy, Default)]
pub struct UnderReportedTipsOnOutRuleConfig;

impl RuleConfig for UnderReportedTipsOnOutRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::UnderReportedTipsOnOutPpr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = priority_default_values();
        p.set(DEFAULT_MESSAGE, "");
        p.set(RESOURCE_MESSAGE_MAP, "{}");
        p
    }
    /// Unlike most configs the messages carry no rule-name prefix.
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let mut r = ValidationResults::new();
        if p.get(DEFAULT_MESSAGE).unwrap_or("").is_empty() {
            r.push("Default Message must not be empty.".to_string());
        }
        if !is_valid_resource_map(p.get(RESOURCE_MESSAGE_MAP)) {
            r.push(
                "Resource Message Map must be a valid JSON map with supported language as key \
                 and non empty message as value.  ex. {\"en\":\"Hello\", \"es\":\"Hola\"}"
                    .to_string(),
            );
        }
        r
    }
    fn priority(&self, params: &RuleParams) -> Option<i32> {
        Some(priority_of(self, params))
    }
}

/// `ShortBreakPostPunchRuleConfig` (a `PriorityRuleConfig`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ShortBreakPostPunchRuleConfig;

impl RuleConfig for ShortBreakPostPunchRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::ShortBreakPpr
    }
    fn default_values(&self) -> RuleParams {
        let mut p = priority_default_values();
        p.set(MIN_BREAK_TIME_PROP, "0.5");
        p.set(MESSAGE_PROP, "");
        p.set(ACTUAL_PUNCH_PROP, "true");
        p.set(EARNING, "");
        p.set(EARNING_HOURS_PROP, "0");
        p.set(CHECK_FOR_ONLY_ONE_EARNING, "false");
        p
    }
    fn validate(&self, params: &RuleParams) -> ValidationResults {
        let p = &params.fixed(&self.default_values());
        let name = SHORT_BREAK_NAME;
        let mut r = ValidationResults::new();
        if p.double_at(MIN_BREAK_TIME_PROP) < SMALLEST_VALID_DOUBLE {
            r.push(format!(
                "{name}: Minimum Break Time must be greater than or equal to {SMALLEST_VALID_DOUBLE}"
            ));
        }
        if p.get(MESSAGE_PROP).unwrap_or("").is_empty() {
            r.push(format!("{name}: Text to Display must not be empty."));
        }
        if p.try_id_at::<EarningTypeId>(EARNING).is_none() {
            r.push(format!("{name}: Earning must be greater than 0."));
        }
        if p.double_at(EARNING_HOURS_PROP) < SMALLEST_VALID_DOUBLE {
            r.push(format!(
                "{name}: Earning Hours must be greater than or equal to {SMALLEST_VALID_DOUBLE}"
            ));
        }
        r
    }
    fn priority(&self, params: &RuleParams) -> Option<i32> {
        Some(priority_of(self, params))
    }
}

/// `NoOpPostPunchRuleConfig`: no parameters, nothing to validate.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpPostPunchRuleConfig;

impl RuleConfig for NoOpPostPunchRuleConfig {
    fn rule_class(&self) -> RuleClass {
        RuleClass::NoOpPpr
    }
    fn default_values(&self) -> RuleParams {
        RuleParams::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_params;

    #[test]
    fn the_no_op_config_has_no_parameters_and_never_fails_validation() {
        let c = NoOpPostPunchRuleConfig;
        assert!(c.default_values().is_empty());
        assert!(c.validate(&RuleParams::new()).is_empty());
        assert_eq!(c.rule_class(), RuleClass::NoOpPpr);
    }

    // ---- java_parity_tests: ShortBreakPostPunchRuleConfigTest.groovy ----

    fn props(
        min_break: &str,
        message: &str,
        earning: &str,
        hours: &str,
        priority: &str,
    ) -> RuleParams {
        rule_params! {
            MIN_BREAK_TIME_PROP => min_break, MESSAGE_PROP => message, EARNING => earning,
            EARNING_HOURS_PROP => hours, "priority" => priority
        }
    }

    #[test]
    fn short_break_name_class_and_defaults() {
        let c = ShortBreakPostPunchRuleConfig;
        assert_eq!(c.rule_class(), RuleClass::ShortBreakPpr);
        let d = c.default_values();
        assert_eq!(d.len(), 7, "the six own settings plus priority");
        assert_eq!(
            (
                d.get(MIN_BREAK_TIME_PROP),
                d.get(MESSAGE_PROP),
                d.get(ACTUAL_PUNCH_PROP),
                d.get(EARNING)
            ),
            (Some("0.5"), Some(""), Some("true"), Some(""))
        );
        assert_eq!(
            (d.get(EARNING_HOURS_PROP), d.get(CHECK_FOR_ONLY_ONE_EARNING)),
            (Some("0"), Some("false"))
        );
        assert_eq!(c.priority(&RuleParams::new()), Some(5));
    }

    #[test]
    fn validate_properties_checks_min_break_time_message_earning_and_earning_hours() {
        let c = ShortBreakPostPunchRuleConfig;
        for (has_errors, p, scenario) in [
            (false, props("0.5", "message", "00000000-0000-0000-0000-000000000001", "1.0", "1"), "no errors"),
            (
                true,
                props("0", "message", "00000000-0000-0000-0000-000000000001", "1.0", "1"),
                "invalid minBreakTime",
            ),
            (true, props("0.5", "", "00000000-0000-0000-0000-000000000001", "1.0", "1"), "invalid message"),
            (
                true,
                props("0.5", "message", "", "1.0", "1"),
                "invalid earning type",
            ),
            (
                true,
                props("0.5", "message", "00000000-0000-0000-0000-000000000001", "0.0", "1"),
                "invalid earning hours",
            ),
        ] {
            assert_eq!(!c.validate(&p).is_empty(), has_errors, "{scenario}");
        }
        // The defaults fail on three counts: message, earning and earning hours.
        assert_eq!(c.validate(&c.default_values()).len(), 3);
    }

    // ---- java_parity_tests: UnderReportedTipsOnOutRuleConfigTest.groovy ----

    #[test]
    fn under_reported_tips_name_class_defaults_and_priority() {
        let c = UnderReportedTipsOnOutRuleConfig;
        assert_eq!(c.rule_class(), RuleClass::UnderReportedTipsOnOutPpr);
        let d = c.default_values();
        assert_eq!(
            (d.get(DEFAULT_MESSAGE), d.get(RESOURCE_MESSAGE_MAP)),
            (Some(""), Some("{}"))
        );
        assert_eq!(d.len(), 3, "the two settings plus priority");
        assert_eq!(c.priority(&RuleParams::new()), Some(5));
    }

    #[test]
    fn under_reported_tips_validation() {
        let c = UnderReportedTipsOnOutRuleConfig;
        let p = |message: &str, map: &str| rule_params! { DEFAULT_MESSAGE => message, RESOURCE_MESSAGE_MAP => map };
        assert!(c.validate(&p("Default", r#"{"en":"Message"}"#)).is_empty());
        assert_eq!(c.validate(&p("", r#"{"en":"Message"}"#)).len(), 1);
        assert_eq!(c.validate(&p("Default", r#"{"":"Message"}"#)).len(), 1);
        assert_eq!(c.validate(&p("", "{'xx':'y'}")).len(), 2);
    }

    // ---- java_parity_tests: MissingMealBreakRuleConfigTest.groovy ----

    #[test]
    fn missing_meal_break_defaults_contain_the_expected_values() {
        let d = MissingMealBreakRuleConfig.default_values();
        for (key, value) in [
            ("firstBreakLimit", "5.0"),
            ("firstMinShiftLength", "5.0"),
            ("minBreakLength", "0.5"),
            ("secBreakLimit", "10.0"),
            ("secMinShiftLength", "10.0"),
            ("actualPunchTime", "true"),
            ("firstMissingBreakMessage", ""),
            ("secondMissingBreakMessage", ""),
            ("noBreakViolationMessage", ""),
            ("breakTimeViolationMessage", ""),
        ] {
            assert_eq!(d.get(key), Some(value), "{key}");
        }
        assert_eq!(d.len(), 11, "the ten settings plus priority");
        assert_eq!(
            MissingMealBreakRuleConfig.rule_class(),
            RuleClass::MissingMealBreakPpr
        );
    }

    #[test]
    fn missing_meal_break_validation_needs_all_four_messages() {
        let c = MissingMealBreakRuleConfig;
        let p = |a: &str, b: &str, n: &str, t: &str| {
            rule_params! {
                FIRST_MISSING_BREAK_MESSAGE => a, SECOND_MISSING_BREAK_MESSAGE => b,
                NO_BREAK_VIOLATION_MESSAGE => n, BREAK_TIME_VIOLATION_MESSAGE => t
            }
        };
        assert!(c.validate(&p("text", "text", "text", "text")).is_empty());
        assert_eq!(c.validate(&p("", "text", "text", "text")).len(), 1);
        assert_eq!(c.validate(&p("text", "", "text", "text")).len(), 1);
        assert_eq!(c.validate(&p("text", "text", "", "text")).len(), 1);
        assert_eq!(c.validate(&p("text", "text", "text", "")).len(), 1);
        assert_eq!(c.validate(&c.default_values()).len(), 4);
    }

    // ---- java_parity_tests: PromptForFixedHoursEarningRuleConfigTest.groovy ----

    #[test]
    fn prompt_for_fixed_hours_defaults() {
        let c = PromptForFixedHoursEarningRuleConfig;
        assert_eq!(c.rule_class(), RuleClass::PromptFixedHrsEarnPpr);
        let d = c.default_values();
        for (key, value) in [
            (MIN_HOURS, "3.5"),
            (EARNING_TO_BE_ASSIGNED, ""),
            (HOURS_TO_ASSIGN_TO_EARNING, "1"),
            (DEFAULT_MESSAGE, ""),
            (RESOURCE_MESSAGE_MAP, "{}"),
            (NOTIFY_ON_IN_PUNCH, "false"),
            (NOTIFY_ON_OUT_PUNCH, "true"),
            (NOTIFY_ON_BREAK_PUNCH, "false"),
            (NOTIFY_ON_BACK_PUNCH, "false"),
            (SHIFT_HOURS_FOR_OUT_PUNCH, "false"),
            (USE_SHIFT_DATE, "false"),
            (PRE_SCREEN_VALIDATION, "false"),
            (CHECK_FOR_ONLY_ONE_EARNING, "false"),
            (CHECK_FOR_REJECTED_PUNCHES, "false"),
            (MAX_HOURS_WORKED_PROP, "24.0"),
        ] {
            assert_eq!(d.get(key), Some(value), "{key}");
        }
        assert_eq!(d.len(), 16, "the fifteen settings plus priority");
    }

    #[test]
    fn prompt_for_fixed_hours_validate_properties() {
        let c = PromptForFixedHoursEarningRuleConfig;
        let props = |earning: &str, hours: &str, message: &str, map: &str, min: &str| {
            rule_params! {
                EARNING_TO_BE_ASSIGNED => earning, HOURS_TO_ASSIGN_TO_EARNING => hours,
                DEFAULT_MESSAGE => message, RESOURCE_MESSAGE_MAP => map, MIN_HOURS => min
            }
        };
        let en = r#"{"en":"Message"}"#;
        for (has_errors, p) in [
            (false, props("00000000-0000-0000-0000-000000000001", "2", "Default", en, "3.5")),
            (true, props("", "2", "Default", en, "3.5")),
            (true, props("00000000-0000-0000-0000-000000000001", "0", "Default", en, "3.5")),
            (true, props("00000000-0000-0000-0000-000000000001", "-1", "Default", en, "3.5")),
            (true, props("00000000-0000-0000-0000-000000000001", "1", "", en, "3.5")),
            (true, props("00000000-0000-0000-0000-000000000001", "1", "Default", r#"{"":"Message"}"#, "3.5")),
            (false, props("00000000-0000-0000-0000-000000000001", "2", "Default", en, "0")),
            (true, props("00000000-0000-0000-0000-000000000001", "2", "Default", en, "-1")),
        ] {
            assert_eq!(!c.validate(&p).is_empty(), has_errors, "{p:?}");
        }
    }

    // ---- java_parity_tests: CertificationExpirationRuleConfigTest.groovy ----

    #[test]
    fn certification_expiration_name_class_description_and_defaults() {
        let c = CertificationExpirationRuleConfig;
        assert_eq!(c.rule_class(), RuleClass::CertExpirationPpr);
        let d = c.default_values();
        for (key, value) in [
            (NOTIFY_ON_IN_PUNCH, "true"),
            (NOTIFY_ON_BREAK_PUNCH, "true"),
            (NOTIFY_ON_BACK_PUNCH, "true"),
            (NOTIFY_ON_OUT_PUNCH, "true"),
            (START_DAYS_UNTIL_EXPIRATION, "0"),
            (STOP_DAYS_UNTIL_EXPIRATION, "15"),
        ] {
            assert_eq!(d.get(key), Some(value), "{key}");
        }
        assert_eq!(d.len(), 7, "the six settings plus priority");
        assert!(CERTIFICATION_EXPIRATION_DESCRIPTION.starts_with("Notify employee"));
    }

    #[test]
    fn certification_expiration_validation() {
        let c = CertificationExpirationRuleConfig;
        let p = |start: &str, stop: &str| {
            rule_params! {
                START_DAYS_UNTIL_EXPIRATION => start, STOP_DAYS_UNTIL_EXPIRATION => stop
            }
        };
        for (has_errors, params, scenario) in [
            (false, p("0", "15"), "default values, no errors"),
            (true, p("-1", "15"), "start days less than 0"),
            (true, p("0", "-1"), "end days less than 0"),
            (true, p("10", "9"), "end days less than start days"),
        ] {
            assert_eq!(!c.validate(&params).is_empty(), has_errors, "{scenario}");
        }
        // A negative stop below a negative start is reported on all three counts.
        assert_eq!(c.validate(&p("-1", "-2")).len(), 3);
    }

    // ---- java_parity_tests: MissingBreakPostPunchRuleConfigTest.groovy ----

    #[test]
    fn missing_break_name_class_and_defaults() {
        let c = MissingBreakPostPunchRuleConfig;
        assert_eq!(c.rule_class(), RuleClass::MissingBreakPpr);
        let d = c.default_values();
        for (key, value) in [
            (EARNING, ""),
            (EARNING_HOURS_PROP, "0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (FIRST_BREAK_LIMIT, "5.0"),
            (FIRST_MIN_SHIFT_LENGTH, "5.0"),
            (MIN_BREAK_LENGTH, "0.5"),
            (SEC_BREAK_LIMIT, "10.0"),
            (SEC_MIN_SHIFT_LENGTH, "10.0"),
            (ACTUAL_PUNCH_PROP, "true"),
            (FIRST_MISSING_BREAK_MESSAGE, ""),
            (SECOND_MISSING_BREAK_MESSAGE, ""),
            (CHECK_MISSING_BREAKS_PROP, "true"),
            (CHECK_FOR_REJECTED_PUNCHES, "false"),
            (CHECK_FOR_ONLY_ONE_EARNING, "false"),
            (FIRST_LATE_BREAK_MESSAGE_PROP, ""),
            (SECOND_LATE_BREAK_MESSAGE_PROP, ""),
            (CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE, "false"),
        ] {
            assert_eq!(d.get(key), Some(value), "{key}");
        }
        assert_eq!(d.len(), 19, "the eighteen settings plus priority");
    }

    #[test]
    fn missing_break_validation() {
        let c = MissingBreakPostPunchRuleConfig;
        let p = |earning: &str,
                 hours: &str,
                 min_shift: &str,
                 a: &str,
                 b: &str,
                 c2: &str,
                 d: &str| {
            rule_params! {
                EARNING => earning, EARNING_HOURS_PROP => hours, MIN_SHIFT_LENGTH_PROP => min_shift,
                FIRST_MISSING_BREAK_MESSAGE => a, SECOND_MISSING_BREAK_MESSAGE => b,
                FIRST_LATE_BREAK_MESSAGE_PROP => c2, SECOND_LATE_BREAK_MESSAGE_PROP => d
            }
        };
        for (has_errors, params, scenario) in [
            (
                false,
                p(
                    "00000000-0000-0000-0000-00000000000a",
                    "8.5",
                    "5.0",
                    "first",
                    "second",
                    "first late",
                    "second late",
                ),
                "no errors",
            ),
            (
                true,
                p(
                    "",
                    "8.5",
                    "5.0",
                    "first",
                    "second",
                    "first late",
                    "second late",
                ),
                "invalid earnings",
            ),
            (
                true,
                p(
                    "00000000-0000-0000-0000-00000000000a",
                    "0",
                    "5.0",
                    "first",
                    "second",
                    "first late",
                    "second late",
                ),
                "invalid earningHours",
            ),
            (
                true,
                p(
                    "00000000-0000-0000-0000-00000000000a",
                    "8.5",
                    "0",
                    "first",
                    "second",
                    "first late",
                    "second late",
                ),
                "invalid minShiftLength",
            ),
            (
                true,
                p(
                    "10",
                    "8.5",
                    "5.0",
                    "",
                    "second",
                    "first late",
                    "second late",
                ),
                "invalid first missing break message",
            ),
            (
                true,
                p("00000000-0000-0000-0000-00000000000a", "8.5", "5.0", "first", "", "first late", "second late"),
                "invalid second missing break message",
            ),
            (
                true,
                p("00000000-0000-0000-0000-00000000000a", "8.5", "5.0", "first", "second", "", "second late"),
                "invalid first late break message",
            ),
            (
                true,
                p("00000000-0000-0000-0000-00000000000a", "8.5", "5.0", "first", "second", "first late", ""),
                "invalid second late break message",
            ),
        ] {
            assert_eq!(!c.validate(&params).is_empty(), has_errors, "{scenario}");
        }
    }

    // ---- java_parity_tests: ScheduleValidationAttestationPostPunchRuleConfigTest.groovy ----

    #[test]
    fn schedule_validation_attestation_name_class_and_defaults() {
        let c = ScheduleValidationAttestationPostPunchRuleConfig;
        assert_eq!(c.rule_class(), RuleClass::ScheduleValidationAttestationPpr);
        let d = c.default_values();
        for (key, value) in [
            (LONG_SHIFT_ENABLED, "false"),
            (LONG_SHIFT_THRESHOLD, "0.0"),
            (SHORT_SHIFT_ENABLED, "false"),
            (SHORT_SHIFT_THRESHOLD, "0.0"),
            (EARLY_IN_ENABLED, "false"),
            (EARLY_IN_THRESHOLD, "0.0"),
            (EARLY_OUT_ENABLED, "false"),
            (EARLY_OUT_THRESHOLD, "0.0"),
            (LATE_IN_ENABLED, "false"),
            (LATE_IN_THRESHOLD, "0.0"),
            (LATE_OUT_ENABLED, "false"),
            (LATE_OUT_THRESHOLD, "0.0"),
            (SHORT_BREAK_ENABLED, "false"),
            (MISSED_BREAK_ENABLED, "false"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (FIRST_BREAK_LIMIT, "5.0"),
            (FIRST_MIN_SHIFT_LENGTH, "5.0"),
            (MIN_BREAK_LENGTH, "0.5"),
            (SEC_BREAK_LIMIT, "10.0"),
            (SEC_MIN_SHIFT_LENGTH, "10.0"),
            (NOT_SCHEDULED_ENABLED, "false"),
            (ACTUAL_PUNCH_PROP, "true"),
            (PRE_PUNCH_LIMIT, "4.0"),
            (POST_PUNCH_LIMIT, "4.0"),
            (CUSTOM_PROMPT, ""),
        ] {
            assert_eq!(d.get(key), Some(value), "{key}");
        }
        assert_eq!(d.len(), 25, "twenty-five settings and no priority");
        assert_eq!(c.priority(&RuleParams::new()), None);
    }

    #[test]
    fn schedule_validation_attestation_validation() {
        let c = ScheduleValidationAttestationPostPunchRuleConfig;
        // The defaults fail only on the empty custom prompt.
        assert_eq!(c.validate(&c.default_values()).len(), 1);
        let ok = rule_params! { CUSTOM_PROMPT => "Were you scheduled?" };
        assert!(c.validate(&ok).is_empty());
        let negative = rule_params! { CUSTOM_PROMPT => "x", LONG_SHIFT_THRESHOLD => "-1", PRE_PUNCH_LIMIT => "-0.5" };
        assert_eq!(c.validate(&negative).len(), 2);
        // A zero minimum shift length is allowed by the >= 0 check but not by > 0: one error.
        let zero = rule_params! { CUSTOM_PROMPT => "x", MIN_SHIFT_LENGTH_PROP => "0" };
        assert_eq!(c.validate(&zero).len(), 1);
    }

    #[test]
    fn labor_structure_selection_config_has_only_a_priority() {
        let c = LaborStructureSelectionRuleConfig;
        assert_eq!(c.rule_class(), RuleClass::LaborStructureSelectionPpr);
        assert_eq!(c.default_values().len(), 1);
        assert!(c.validate(&RuleParams::new()).is_empty());
        assert_eq!(c.priority(&rule_params! { "priority" => "2" }), Some(2));
    }
}
