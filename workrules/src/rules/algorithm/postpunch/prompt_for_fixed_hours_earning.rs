//! Port of `PromptForFixedHoursEarningRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/PromptForFixedHoursEarningRuleImpl.java`.
//!
//! After a punch, asks the employee YES / NO (in their language) whether something
//! applies — typically a missed meal — and a **NO** adds an earning of a fixed number of
//! hours of a configured earning type.
//!
//! # When it asks (`runPostPunch`)
//!
//! All of these must hold:
//! 1. **The punch type is switched on**: `notifyOnInPunch` / `…BreakPunch` / `…BackPunch` /
//!    `…OutPunch` (default only OUT). Other types never ask.
//! 2. **There is a job.** The punch's job (looked up); if the clock named none, no shift
//!    matches the punch, and `checkForRejectedPunches` is on, the job of the latest rejected
//!    IN within the property's longest shift before the punch, else the home job that day.
//! 3. **The employee and that job are active on the punch's date.**
//! 4. **The hours qualify**: `minHours <= hours < maxHoursWorked`, where hours are —
//!    - for an OUT with `shiftHoursForOutPunch`: the matched shift's net hours; with no
//!      matching shift and `checkForRejectedPunches`, the time since the latest rejected IN
//!      (less the break if a rejected BREAK and BACK exist too) or, if there is no rejected
//!      IN, exactly `minHours` (so it qualifies);
//!    - otherwise: the net hours of **every shift dated the punch's date**.
//! 5. **Pre-shift screening is not satisfied**: with `preScreenValidation`, no prompt if the
//!    employee holds one of the property's pre-screen certifications that **started today** or
//!    **ended yesterday** — they have already answered the survey.
//!
//! # What a NO does (`handleResponse`)
//!
//! No earning if `checkForOnlyOneEarning` is set and the card already has an earning of the
//! configured type dated the punch's date. Otherwise, for a NO answer only, an earning request
//! of `valueOfEarningToBeAssigned` hours: dated the punch's date, or — with `useShiftDate`, when
//! the punch matches a shift that is still open for editing — the shift's date; on the punch's
//! job (or, with none, the job of the latest rejected IN, else the home job). The shift is matched
//! with `checkForShiftErrorsWhileMatching` (property setting, default **true**).

use ids::{CertificationId, EmployeeId, LaborStructureId, PropertyId};
use super::config::{
    CHECK_FOR_ONLY_ONE_EARNING, CHECK_FOR_REJECTED_PUNCHES, EARNING_TO_BE_ASSIGNED,
    HOURS_TO_ASSIGN_TO_EARNING, MAX_HOURS_WORKED_PROP, MIN_HOURS, NOTIFY_ON_BACK_PUNCH,
    NOTIFY_ON_BREAK_PUNCH, NOTIFY_ON_IN_PUNCH, NOTIFY_ON_OUT_PUNCH, PRE_SCREEN_VALIDATION,
    PROMPT_FIXED_HOURS_NAME, PromptForFixedHoursEarningRuleConfig, SHIFT_HOURS_FOR_OUT_PUNCH,
    USE_SHIFT_DATE,
};
use super::shift_matcher::{find_matching_shift_for_punch, find_matching_shift_for_punch_checking};
use super::short_break::responses_json;
use super::{
    OfflinePostPunchRuleItem, PostPunchError, PostPunchResponse, PostPunchResponseDto,
    PostPunchRule, RequestForPostPunchResponse, TimekeepingEarning, localized_message,
};
use crate::common::dates::duration_in_fractional_hours;
use crate::common::enums::earning_source::EarningSource;
use crate::common::enums::punch_type::PunchType;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::labor_structure::LaborStructure;
use crate::entity::punch_log::PunchLog;
use crate::entity::raw_punch_log::RawPunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::ports::{
    LaborStructurePort, CurrentDateTimePort, DefaultLocalePort, PropertyDataKey, PropertyDataPort,
    RawPunchLogPort,
};
use crate::rules::rule_config::RuleConfig;
use joda_rs::LocalDateTime;

const RESPONSES: [PostPunchResponse; 2] = [PostPunchResponse::Yes, PostPunchResponse::No];
/// `PropertyDataKey.maxShiftTA`'s default.
const DEFAULT_MAX_SHIFT_TA: f64 = 15.0;
/// `PropertyDataKey.checkForShiftErrorsWhileMatching`'s default.
const DEFAULT_CHECK_FOR_SHIFT_ERRORS: bool = true;

/// `PromptForFixedHoursEarningRuleImpl`.
pub struct PromptForFixedHoursEarningRule<
    A: LaborStructurePort,
    R: RawPunchLogPort,
    D: PropertyDataPort,
    C: CurrentDateTimePort,
    L: DefaultLocalePort,
> {
    labor_structures: A,
    raw_punch_logs: R,
    property_data: D,
    clock: C,
    locale: L,
}

impl<
    A: LaborStructurePort,
    R: RawPunchLogPort,
    D: PropertyDataPort,
    C: CurrentDateTimePort,
    L: DefaultLocalePort,
> PromptForFixedHoursEarningRule<A, R, D, C, L>
{
    /// Build the rule over the ports it reads.
    pub fn new(labor_structures: A, raw_punch_logs: R, property_data: D, clock: C, locale: L) -> Self {
        Self {
            labor_structures,
            raw_punch_logs,
            property_data,
            clock,
            locale,
        }
    }

    fn max_shift_ta(&self, property_id: PropertyId) -> f64 {
        self.property_data
            .value_as_double(property_id, PropertyDataKey::MaxShiftTa)
            .unwrap_or(DEFAULT_MAX_SHIFT_TA)
    }

    /// The latest rejected raw punch of a type in the look-back before the punch.
    fn latest_rejected(
        &self,
        property_id: PropertyId,
        employee_id: EmployeeId,
        kind: PunchType,
        earliest: LocalDateTime,
        punch_time: LocalDateTime,
    ) -> Option<RawPunchLog> {
        self.raw_punch_logs.latest_rejected_of_type_within(
            property_id,
            employee_id,
            kind,
            earliest,
            punch_time,
        )
    }

    fn punch_type_is_on(punch_log: &PunchLog, params: &RuleParams) -> bool {
        match punch_log.punch_type() {
            UFTCPunchType::In => params.bool_at(NOTIFY_ON_IN_PUNCH),
            UFTCPunchType::Break => params.bool_at(NOTIFY_ON_BREAK_PUNCH),
            UFTCPunchType::Back => params.bool_at(NOTIFY_ON_BACK_PUNCH),
            UFTCPunchType::Out => params.bool_at(NOTIFY_ON_OUT_PUNCH),
            _ => false,
        }
    }

    /// `meetsHoursRequirement`.
    fn meets_hours_requirement(
        &self,
        punch_log: &PunchLog,
        time_card: &dyn TimeCard,
        params: &RuleParams,
        property_id: PropertyId,
    ) -> bool {
        let min_hours = params.double_at(MIN_HOURS);
        let max_hours = params.double_at(MAX_HOURS_WORKED_PROP);
        let punch_time = punch_log.punch_date_time();
        let earliest = punch_time.minus_minutes((self.max_shift_ta(property_id) * 60.0) as i64);
        let total = if punch_log.punch_type() == UFTCPunchType::Out
            && params.bool_at(SHIFT_HOURS_FOR_OUT_PUNCH)
        {
            match find_matching_shift_for_punch(time_card, punch_log) {
                None if params.bool_at(CHECK_FOR_REJECTED_PUNCHES) => {
                    let Some(employee) = time_card.employee() else {
                        return false;
                    };
                    let find = |kind| {
                        self.latest_rejected(property_id, employee.id(), kind, earliest, punch_time)
                    };
                    match find(PunchType::In) {
                        Some(rejected_in) => {
                            match (find(PunchType::Break), find(PunchType::Back)) {
                                (Some(rejected_break), Some(rejected_back)) => {
                                    duration_in_fractional_hours(
                                        rejected_in.punch_date_time(),
                                        rejected_break.punch_date_time(),
                                    ) + duration_in_fractional_hours(
                                        rejected_back.punch_date_time(),
                                        punch_time,
                                    )
                                }
                                _ => duration_in_fractional_hours(
                                    rejected_in.punch_date_time(),
                                    punch_time,
                                ),
                            }
                        }
                        None => min_hours,
                    }
                }
                other => other.map_or(0.0, |shift| shift.net_hours()),
            }
        } else {
            time_card
                .shifts_for_day(punch_time.to_local_date())
                .iter()
                .map(|s| s.net_hours())
                .sum()
        };
        total >= min_hours && total < max_hours
    }

    /// `preScreenSurveyAnswered`: the employee holds one of the property's pre-screen
    /// certifications that started today or ended yesterday.
    fn pre_screen_survey_answered(
        &self,
        time_card: &dyn TimeCard,
        property_id: PropertyId,
        use_pre_screen: bool,
    ) -> bool {
        if !use_pre_screen {
            return false;
        }
        let today = self
            .clock
            .current_date_time_for_current_property()
            .to_local_date();
        let pre_screen_id = self
            .property_data
            .value(property_id, PropertyDataKey::PreScreenSurveyCertificationId)
            .and_then(|v| v.trim().parse::<CertificationId>().ok());
        time_card.employee().is_some_and(|employee| {
            employee.certifications().iter().any(|c| {
                Some(c.certification_id()) == pre_screen_id
                    && (c.start_date() == today || c.end_date() == today.minus_days(1))
            })
        })
    }

    /// `shouldPromptUser`.
    fn should_prompt(
        &self,
        punch_log: &PunchLog,
        params: &RuleParams,
        time_card: &dyn TimeCard,
        use_pre_screen: bool,
    ) -> bool {
        let Some(employee) = time_card.employee() else {
            return false;
        };
        let date = punch_log.punch_date_time().to_local_date();
        let mut job: Option<LaborStructure> = punch_log
            .labor_structure_id()
            .and_then(|id| self.labor_structures.find_by_id(id));
        if job.is_none()
            && find_matching_shift_for_punch(time_card, punch_log).is_none()
            && params.bool_at(CHECK_FOR_REJECTED_PUNCHES)
        {
            let earliest = punch_log
                .punch_date_time()
                .minus_minutes((self.max_shift_ta(employee.property_id()) * 60.0) as i64);
            let rejected_in = self.latest_rejected(
                employee.property_id(),
                employee.id(),
                PunchType::In,
                earliest,
                punch_log.punch_date_time(),
            );
            job = match rejected_in.and_then(|raw| raw.labor_structure_id()) {
                Some(id) => self.labor_structures.find_by_id(id),
                // Divergence 148: Java dereferences a null home job here.
                None => employee
                    .home_employee_job_status(date)
                    .and_then(|home| self.labor_structures.find_by_id(home.job_id().into())),
            };
        }
        let Some(job) = job else {
            return false;
        };
        employee.is_active_on_date(date)
            && employee.is_active_job_on_date(job.id().as_job_id(), date)
            && Self::punch_type_is_on(punch_log, params)
            && self.meets_hours_requirement(punch_log, time_card, params, job.property_id())
            && !self.pre_screen_survey_answered(time_card, job.property_id(), use_pre_screen)
    }

    fn responses() -> Vec<PostPunchResponseDto> {
        RESPONSES
            .iter()
            .map(|r| PostPunchResponseDto::from_response(*r))
            .collect()
    }

    /// `createEarningRequest`.
    fn create_earning_request(
        &self,
        time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        rule_item: &RuleItem,
        rule_set_name: &str,
        params: &RuleParams,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        let Some(earning_type_id) = params.id_at(EARNING_TO_BE_ASSIGNED) else {
            return Ok(None);
        };
        let punch_log = request.punch_log();
        let employee = time_card
            .employee()
            .ok_or(PostPunchError::NoResponseSelected)?;
        let check_for_errors = self
            .property_data
            .value_as_boolean(
                employee.property_id(),
                PropertyDataKey::CheckForShiftErrorsWhileMatching,
            )
            .unwrap_or(DEFAULT_CHECK_FOR_SHIFT_ERRORS);
        let shift = find_matching_shift_for_punch_checking(time_card, punch_log, check_for_errors);
        let punch_date = punch_log.punch_date_time().to_local_date();
        let mut job_id = punch_log
            .labor_structure_id()
            .map(LaborStructureId::as_job_id);
        let mut earning_date = punch_date;

        if job_id.is_none() && params.bool_at(CHECK_FOR_REJECTED_PUNCHES) && shift.is_none() {
            let earliest = punch_log
                .punch_date_time()
                .minus_minutes((params.double_at(MAX_HOURS_WORKED_PROP) * 60.0) as i64);
            let rejected_in = self.latest_rejected(
                employee.property_id(),
                employee.id(),
                PunchType::In,
                earliest,
                punch_log.punch_date_time(),
            );
            job_id = rejected_in
                .as_ref()
                .and_then(|raw| raw.labor_structure_id())
                .map(|id| {
                    self.labor_structures
                        .find_by_id(id)
                        .map_or(id, |job| job.id())
                        .as_job_id()
                })
                .or_else(|| {
                    employee
                        .home_employee_job_status(punch_date)
                        .map(|home| home.job_id())
                });
            if job_id.is_none() {
                return Err(PostPunchError::LaborStructureNotDetermined {
                    employee_id: employee.id(),
                    date: punch_date,
                });
            }
            // Java reads the rejected IN's date unconditionally, so none is a null pointer.
            earning_date = rejected_in
                .ok_or(PostPunchError::NoRejectedPunchFound)?
                .punch_date_time()
                .to_local_date();
        }

        if let Some(shift) = shift {
            earning_date = if params.bool_at(USE_SHIFT_DATE)
                && time_card.is_open_for_editing_on(shift.shift_date())
            {
                shift.shift_date()
            } else {
                punch_date
            };
        }
        let job_id = job_id.ok_or(PostPunchError::LaborStructureNotDetermined {
            employee_id: employee.id(),
            date: earning_date,
        })?;
        Ok(Some(TimekeepingEarning {
            employee_id: employee.id(),
            job_id,
            earning_type_id,
            earning_date,
            pay_date: earning_date,
            hours: params.double_at(HOURS_TO_ASSIGN_TO_EARNING),
            dollars: 0.0,
            rate: 0.0,
            source: EarningSource::Rule,
            note: format!("Rule: {rule_set_name} - {PROMPT_FIXED_HOURS_NAME}"),
            rule_item_id: Some(rule_item.id()),
        }))
    }
}

impl<
    A: LaborStructurePort,
    R: RawPunchLogPort,
    D: PropertyDataPort,
    C: CurrentDateTimePort,
    L: DefaultLocalePort,
> PostPunchRule for PromptForFixedHoursEarningRule<A, R, D, C, L>
{
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        let params = rule_item
            .params()
            .fixed(&PromptForFixedHoursEarningRuleConfig.default_values());
        let use_pre_screen = params.bool_at(PRE_SCREEN_VALIDATION);
        if !self.should_prompt(punch_log, &params, time_card, use_pre_screen) {
            return Vec::new();
        }
        vec![RequestForPostPunchResponse::new(
            punch_log.clone(),
            rule_item.id(),
            Self::responses(),
            localized_message(&params, &self.locale.default_language()),
        )]
    }

    fn handle_response(
        &self,
        time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        let params = rule_item
            .params()
            .fixed(&PromptForFixedHoursEarningRuleConfig.default_values());
        if params.bool_at(CHECK_FOR_ONLY_ONE_EARNING) {
            let day = request.punch_log().punch_date_time().to_local_date();
            let earning_id = params.id_at(EARNING_TO_BE_ASSIGNED);
            if time_card
                .earnings()
                .iter()
                .any(|e| e.earning_date() == day && Some(e.earning_type_id()) == earning_id)
            {
                return Ok(None);
            }
        }
        let selected = request
            .selected_response()
            .ok_or(PostPunchError::NoResponseSelected)?;
        let response = PostPunchResponse::from_code(selected.code())
            .ok_or_else(|| PostPunchError::UnknownResponse(selected.code().to_string()))?;
        if response != PostPunchResponse::No {
            return Ok(None);
        }
        self.create_earning_request(time_card, request, rule_item, rule_set_name, &params)
    }

    fn offline_post_punch_rule_items(
        &self,
        rule_item: &RuleItem,
        punch_type: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>> {
        let params = rule_item
            .params()
            .fixed(&PromptForFixedHoursEarningRuleConfig.default_values());
        Some(vec![OfflinePostPunchRuleItem::new(
            rule_item.id(),
            punch_type.code(),
            localized_message(&params, &self.locale.default_language()),
            responses_json(&Self::responses()),
        )])
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeEarningId, EmployeeJobStatusId, EmployeeShiftId, EmployeeShiftPunchId, JobId, RuleItemId, RuleSetId};
    use super::super::config::{DEFAULT_MESSAGE, RESOURCE_MESSAGE_MAP};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::employee_status_type::EmployeeStatusType;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_certification::EmployeeCertification;
    use crate::entity::employee_earning::EmployeeEarning;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::employee_status::EmployeeStatus;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;

    const JOB: LaborStructureId = LaborStructureId::from_u128(4);
    const PROPERTY: PropertyId = PropertyId::from_u128(1);

    fn today() -> LocalDate {
        LocalDate::of(2014, 5, 6)
    }
    fn now() -> LocalDateTime {
        today().at_start_of_day().plus_hours(2)
    }

    // ---- ports ----
    struct Jobs;
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            (id == JOB || id == LaborStructureId::from_u128(8) || id == LaborStructureId::from_u128(55))
                .then(|| LaborStructure::new(id, PROPERTY, "job", "J", None))
        }
    }
    #[derive(Clone, Default)]
    struct Raw {
        rejected_in: Option<RawPunchLog>,
        rejected_break: Option<RawPunchLog>,
        rejected_back: Option<RawPunchLog>,
    }
    impl RawPunchLogPort for Raw {
        fn latest_rejected_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            kind: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            match kind {
                PunchType::In => self.rejected_in.clone(),
                PunchType::Break => self.rejected_break.clone(),
                PunchType::Back => self.rejected_back.clone(),
                _ => None,
            }
        }
    }
    struct Data {
        max_shift: Option<f64>,
        check_errors: Option<bool>,
        pre_screen_id: Option<&'static str>,
    }
    impl Data {
        fn new() -> Self {
            Self {
                max_shift: Some(15.0),
                check_errors: Some(false),
                pre_screen_id: None,
            }
        }
    }
    impl PropertyDataPort for Data {
        fn value(&self, _: PropertyId, key: PropertyDataKey) -> Option<String> {
            (key == PropertyDataKey::PreScreenSurveyCertificationId)
                .then(|| self.pre_screen_id.map(str::to_string))
                .flatten()
        }
        fn value_as_double(&self, _: PropertyId, key: PropertyDataKey) -> Option<f64> {
            (key == PropertyDataKey::MaxShiftTa)
                .then_some(self.max_shift)
                .flatten()
        }
        fn value_as_boolean(&self, _: PropertyId, key: PropertyDataKey) -> Option<bool> {
            (key == PropertyDataKey::CheckForShiftErrorsWhileMatching)
                .then_some(self.check_errors)
                .flatten()
        }
    }
    struct Clock;
    impl CurrentDateTimePort for Clock {
        fn current_date_time_for_current_property(&self) -> LocalDateTime {
            now()
        }
    }
    struct Language(&'static str);
    impl DefaultLocalePort for Language {
        fn default_language(&self) -> String {
            self.0.to_string()
        }
    }
    type Rule = PromptForFixedHoursEarningRule<Jobs, Raw, Data, Clock, Language>;
    fn rule(language: &'static str, raw: Raw, data: Data) -> Rule {
        PromptForFixedHoursEarningRule::new(Jobs, raw, data, Clock, Language(language))
    }

    // ---- fixtures ----
    fn employee(active: bool, job_active: bool) -> Employee {
        let jobs = if job_active {
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JOB.as_job_id(),
                today().minus_years(1),
                today().plus_years(1),
                EmployeePayType::Hourly,
                10.0,
                true,
            )]
        } else {
            vec![]
        };
        let statuses = if active {
            vec![EmployeeStatus::new(
                today().minus_years(1),
                today().plus_years(1),
                EmployeeStatusType::Active,
            )]
        } else {
            vec![]
        };
        Employee::test(EmployeeId::from_u128(19), PROPERTY, "emp", jobs).with_statuses(statuses)
    }
    /// Groovy `shift(hoursWorked, dayOffset)`: 22:00 on the day to 02:00 the next, job 4.
    fn shift(hours: f64, day_offset: i64) -> EmployeeShift {
        let date = today().plus_days(day_offset);
        let start = date.at_start_of_day().plus_hours(22);
        let end = date.plus_days(1).at_start_of_day().plus_hours(2);
        EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(19),
            JOB.as_job_id(),
            date,
            ShiftType::Actual,
            vec![
                EmployeeShiftPunch::new(EmployeeShiftPunchId::from_u128(1), PunchType::In, PunchSource::Clock, start),
                EmployeeShiftPunch::new(EmployeeShiftPunchId::from_u128(2), PunchType::Out, PunchSource::Clock, end),
            ],
        )
        .with_times(Some(start), Some(end))
        .with_net_hours(hours)
    }
    fn log(kind: UFTCPunchType) -> PunchLog {
        PunchLog::new(now(), kind).with_labor_structure_id(JOB)
    }
    fn card(emp: Employee, shifts: Vec<EmployeeShift>) -> TimeCardData {
        TimeCardData::new().with_employee(emp).with_shifts(shifts)
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p =
            rule_params! { DEFAULT_MESSAGE => "ABC", RESOURCE_MESSAGE_MAP => "{'en':'XYZ'}" };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(19), RuleSetId::from_u128(1), "pfhe", RuleClass::PromptFixedHrsEarnPpr, p)
    }
    fn messages(r: &[RequestForPostPunchResponse]) -> Vec<String> {
        r.iter().map(|q| q.message().to_string()).collect()
    }

    // ---- java_parity_tests: PromptForFixedHoursEarningRuleImplTest.groovy ----

    #[test]
    fn run_post_punch_should_either_return_a_prompt_object_or_an_empty_list() {
        use UFTCPunchType::{In, Out};
        #[allow(clippy::type_complexity)]
        let table: Vec<(
            bool,
            bool,
            &str,
            UFTCPunchType,
            &str,
            Vec<EmployeeShift>,
            Option<&str>,
        )> = vec![
            (false, true, "en", Out, "false", vec![shift(4.0, 0)], None),
            (true, false, "en", Out, "false", vec![shift(4.0, 0)], None),
            (true, true, "en", In, "false", vec![shift(4.0, 0)], None),
            (
                true,
                true,
                "en",
                Out,
                "false",
                vec![shift(4.0, 0)],
                Some("XYZ"),
            ),
            (
                true,
                true,
                "es",
                Out,
                "false",
                vec![shift(4.0, 0)],
                Some("ABC"),
            ),
            (true, true, "en", Out, "false", vec![shift(3.4, 0)], None),
            (
                true,
                true,
                "en",
                Out,
                "false",
                vec![shift(3.4, 0), shift(3.4, 0)],
                Some("XYZ"),
            ),
            (
                true,
                true,
                "en",
                Out,
                "false",
                vec![shift(3.4, 0), shift(3.4, 1)],
                None,
            ),
            (
                true,
                true,
                "en",
                Out,
                "false",
                vec![shift(3.4, 0), shift(3.4, -1)],
                None,
            ),
            (
                true,
                true,
                "en",
                Out,
                "true",
                vec![shift(3.4, -1), shift(3.4, -1)],
                None,
            ),
            (
                true,
                true,
                "en",
                Out,
                "true",
                vec![shift(3.4, 0), shift(3.4, 0)],
                None,
            ),
            (
                true,
                true,
                "en",
                Out,
                "true",
                vec![shift(4.0, -1)],
                Some("XYZ"),
            ),
        ];
        for (i, (active, job_active, locale, kind, use_shift_hours, shifts, expected)) in
            table.into_iter().enumerate()
        {
            let c = card(employee(active, job_active), shifts);
            let punch = log(kind);
            let r = rule(locale, Raw::default(), Data::new()).run_post_punch(
                &c,
                &punch,
                &item(&[(SHIFT_HOURS_FOR_OUT_PUNCH, use_shift_hours)]),
            );
            match expected {
                None => assert!(r.is_empty(), "row {i}"),
                Some(message) => {
                    assert_eq!(
                        (r[0].rule_item_id(), r[0].punch_log(), r[0].message()),
                        (RuleItemId::from_u128(19), &punch, message),
                        "row {i}"
                    );
                    let codes: Vec<_> = r[0].responses().iter().map(|d| d.code()).collect();
                    assert_eq!(codes, vec!["YES", "NO"], "row {i}");
                }
            }
        }
    }

    #[test]
    fn empty_when_shift_hours_are_not_below_the_max_hours_worked() {
        let t = LocalDateTime::of(2017, 1, 1, 10, 30, 0);
        let matching = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(19),
            JOB.as_job_id(),
            t.to_local_date(),
            ShiftType::Actual,
            vec![EmployeeShiftPunch::new(
                EmployeeShiftPunchId::from_u128(1),
                PunchType::Out,
                PunchSource::Clock,
                t,
            )],
        )
        .with_net_hours(6.0);
        // The groovy mocks the employee active on every date and job.
        let active = Employee::test(
            EmployeeId::from_u128(19),
            PROPERTY,
            "emp",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JOB.as_job_id(),
                LocalDate::of(2016, 1, 1),
                LocalDate::of(2020, 1, 1),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
        .with_statuses(vec![EmployeeStatus::new(
            LocalDate::of(2016, 1, 1),
            LocalDate::of(2020, 1, 1),
            EmployeeStatusType::Active,
        )]);
        let c = card(active, vec![matching]);
        let punch = PunchLog::new(t, UFTCPunchType::Out).with_labor_structure_id(JOB);
        let run = |max: &str| {
            rule("en", Raw::default(), Data::new()).run_post_punch(
                &c,
                &punch,
                &item(&[(MAX_HOURS_WORKED_PROP, max)]),
            )
        };
        assert!(run("4.0").is_empty());
        assert_eq!(
            run("6.5").len(),
            1,
            "a larger maximum lets the same shift through"
        );
    }

    #[test]
    fn empty_when_hours_from_rejected_punches_are_not_below_the_max() {
        let punch = PunchLog::new(now(), UFTCPunchType::Out).with_labor_structure_id(JOB);
        let raw = Raw {
            rejected_in: Some(RawPunchLog::new(now().minus_hours(11), PunchType::In, None)),
            ..Raw::default()
        };
        let c = card(employee(true, true), vec![]);
        let params = [
            (MAX_HOURS_WORKED_PROP, "4.0"),
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
            (SHIFT_HOURS_FOR_OUT_PUNCH, "true"),
        ];
        assert!(
            rule("en", raw, Data::new())
                .run_post_punch(&c, &punch, &item(&params))
                .is_empty()
        );
    }

    #[test]
    fn test_toggle_of_punch_types() {
        use UFTCPunchType::{Back, Break, In, Out};
        for (i, (on_in, on_out, on_break, on_back, kind, expected)) in [
            (true, true, true, true, Out, Some("ABC")),
            (true, false, true, true, Out, None),
            (true, true, true, true, In, Some("ABC")),
            (false, true, true, true, In, None),
            (true, true, true, true, Break, Some("ABC")),
            (true, true, false, true, Break, None),
            (true, true, true, true, Back, Some("ABC")),
            (true, true, true, false, Back, None),
        ]
        .into_iter()
        .enumerate()
        {
            let b = |v: bool| if v { "true" } else { "false" };
            let c = card(employee(true, true), vec![shift(4.0, 0)]);
            let params = [
                (RESOURCE_MESSAGE_MAP, "{}"),
                (NOTIFY_ON_IN_PUNCH, b(on_in)),
                (NOTIFY_ON_OUT_PUNCH, b(on_out)),
                (NOTIFY_ON_BREAK_PUNCH, b(on_break)),
                (NOTIFY_ON_BACK_PUNCH, b(on_back)),
            ];
            let r = rule("en", Raw::default(), Data::new()).run_post_punch(
                &c,
                &log(kind),
                &item(&params),
            );
            assert_eq!(
                messages(&r).first().map(String::as_str),
                expected,
                "row {i}"
            );
        }
    }

    fn handle_item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p =
            rule_params! { EARNING_TO_BE_ASSIGNED => "00000000-0000-0000-0000-000000000007", HOURS_TO_ASSIGN_TO_EARNING => "2" };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(19), RuleSetId::from_u128(1), "rule item name", RuleClass::PromptFixedHrsEarnPpr, p)
    }
    fn request(
        kind: UFTCPunchType,
        at: LocalDateTime,
        answer: PostPunchResponse,
    ) -> RequestForPostPunchResponse {
        RequestForPostPunchResponse::new(
            PunchLog::new(at, kind).with_labor_structure_id(LaborStructureId::from_u128(8)),
            RuleItemId::from_u128(19),
            vec![],
            "",
        )
        .with_selected_response(PostPunchResponseDto::from_response(answer))
    }
    fn plain_card() -> TimeCardData {
        TimeCardData::new().with_employee(Employee::test(EmployeeId::from_u128(19), PROPERTY, "emp", vec![]))
    }

    #[test]
    fn handle_response_creates_an_earning_only_for_a_no_answer() {
        for (answer, creates) in [
            (PostPunchResponse::Yes, false),
            (PostPunchResponse::No, true),
        ] {
            let r = rule("en", Raw::default(), Data::new())
                .handle_response(
                    &plain_card(),
                    &request(UFTCPunchType::Out, now(), answer),
                    &handle_item(&[]),
                    "rule set name",
                )
                .unwrap();
            assert_eq!(r.is_some(), creates, "{answer:?}");
        }
    }

    #[test]
    fn handle_response_builds_the_earning_request() {
        let r = rule("en", Raw::default(), Data::new())
            .handle_response(
                &plain_card(),
                &request(UFTCPunchType::Out, now(), PostPunchResponse::No),
                &handle_item(&[]),
                "rule set name",
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            (r.employee_id, r.job_id, r.earning_type_id, r.hours),
            (EmployeeId::from_u128(19), JobId::from_u128(8), EarningTypeId::from_u128(7), 2.0)
        );
        assert_eq!((r.earning_date, r.pay_date), (today(), today()));
        assert_eq!(r.source, EarningSource::Rule);
        assert_eq!(
            r.note,
            "Rule: rule set name - Prompt For Fixed Hours Earning"
        );
        assert_eq!(r.rule_item_id, Some(RuleItemId::from_u128(19)));
    }

    fn ld(m: i32, d: i32) -> LocalDate {
        LocalDate::of(2019, m, d)
    }
    fn ldt(m: i32, d: i32, h: i32) -> LocalDateTime {
        ld(m, d).at_start_of_day().plus_hours(h as i64)
    }
    /// The Groovy's shift: dated 30 April 2019, job 8, IN 23:00 and OUT 08:00 next day.
    fn dated_shift(errors: bool) -> EmployeeShift {
        let s = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(19),
            JobId::from_u128(8),
            ld(4, 30),
            ShiftType::Actual,
            vec![
                EmployeeShiftPunch::new(EmployeeShiftPunchId::from_u128(1), PunchType::In, PunchSource::Clock, ldt(4, 30, 23)),
                EmployeeShiftPunch::new(EmployeeShiftPunchId::from_u128(2), PunchType::Out, PunchSource::Clock, ldt(5, 1, 8)),
            ],
        );
        if errors {
            s.with_errors(vec![ShiftErrorType::MissingOut])
        } else {
            s
        }
    }
    fn date_table(
        errors: bool,
        check_errors: bool,
        rows: &[(&str, LocalDateTime, UFTCPunchType, LocalDate)],
    ) {
        for (use_shift_date, at, kind, expected) in rows {
            let c = TimeCardData::new()
                .with_employee(Employee::test(EmployeeId::from_u128(19), PROPERTY, "emp", vec![]))
                .with_shifts(vec![dated_shift(errors)])
                .with_calculation_start_date(ld(1, 1));
            let data = Data {
                check_errors: Some(check_errors),
                ..Data::new()
            };
            let r = rule("en", Raw::default(), data)
                .handle_response(
                    &c,
                    &request(*kind, *at, PostPunchResponse::No),
                    &handle_item(&[(USE_SHIFT_DATE, use_shift_date)]),
                    "s",
                )
                .unwrap()
                .unwrap();
            assert_eq!(
                r.earning_date, *expected,
                "{use_shift_date} {at:?} {kind:?}"
            );
        }
    }

    #[test]
    fn handle_response_should_set_the_correct_earning_date() {
        use UFTCPunchType::{Break, In, Out};
        date_table(
            false,
            false,
            &[
                ("false", ldt(5, 1, 8), Out, ld(5, 1)),
                ("false", ldt(5, 1, 8), Break, ld(5, 1)),
                ("false", ldt(5, 2, 8), Out, ld(5, 2)),
                ("false", ldt(4, 30, 23), In, ld(4, 30)),
                ("true", ldt(5, 1, 8), Break, ld(5, 1)),
                ("true", ldt(5, 2, 8), Out, ld(5, 2)),
                ("true", ldt(5, 1, 8), Out, ld(4, 30)),
            ],
        );
    }

    #[test]
    fn handle_response_should_set_the_shift_date_even_when_there_is_a_shift_error() {
        use UFTCPunchType::{Break, In, Out};
        // The shift has errors, but the property says not to check for them while matching.
        date_table(
            true,
            false,
            &[
                ("false", ldt(5, 1, 8), Out, ld(5, 1)),
                ("false", ldt(5, 1, 8), Break, ld(5, 1)),
                ("false", ldt(5, 2, 8), Out, ld(5, 2)),
                ("false", ldt(4, 30, 23), In, ld(4, 30)),
                ("true", ldt(5, 1, 8), Break, ld(5, 1)),
                ("true", ldt(5, 2, 8), Out, ld(5, 2)),
                ("true", ldt(5, 1, 8), Out, ld(4, 30)),
            ],
        );
    }

    #[test]
    fn handle_response_should_set_the_punch_date_when_there_is_a_shift_error_and_errors_are_checked()
     {
        use UFTCPunchType::{Back, Break, In, Out};
        date_table(
            true,
            true,
            &[
                ("false", ldt(5, 1, 8), Out, ld(5, 1)),
                ("false", ldt(5, 1, 8), Break, ld(5, 1)),
                ("false", ldt(5, 2, 8), Out, ld(5, 2)),
                ("false", ldt(4, 30, 23), In, ld(4, 30)),
                ("true", ldt(5, 1, 8), Break, ld(5, 1)),
                ("true", ldt(5, 2, 8), Back, ld(5, 2)),
                ("true", ldt(5, 1, 8), Out, ld(5, 1)),
            ],
        );
    }

    #[test]
    fn handle_response_with_a_rejected_punch_still_creates_the_earning() {
        let raw = Raw {
            rejected_in: Some(RawPunchLog::new(ldt(4, 30, 23), PunchType::In, Some(LaborStructureId::from_u128(8)))),
            ..Raw::default()
        };
        let c = TimeCardData::new()
            .with_employee(Employee::test(EmployeeId::from_u128(19), PROPERTY, "emp", vec![]))
            .with_shifts(vec![EmployeeShift::test(
                EmployeeShiftId::from_u128(1),
                EmployeeId::from_u128(19),
                JobId::from_u128(8),
                ld(4, 30),
                ShiftType::Actual,
                vec![],
            )]);
        let params = [
            (MAX_HOURS_WORKED_PROP, "20.0"),
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
            (SHIFT_HOURS_FOR_OUT_PUNCH, "true"),
        ];
        let r = rule("en", raw, Data::new())
            .handle_response(
                &c,
                &request(UFTCPunchType::Out, ldt(5, 1, 8), PostPunchResponse::No),
                &handle_item(&params),
                "s",
            )
            .unwrap();
        assert!(r.is_some());
    }

    // ---- behaviour from the Java ----

    fn jobless(at: LocalDateTime, kind: UFTCPunchType) -> RequestForPostPunchResponse {
        RequestForPostPunchResponse::new(PunchLog::new(at, kind), RuleItemId::from_u128(19), vec![], "")
            .with_selected_response(PostPunchResponseDto::from_response(PostPunchResponse::No))
    }

    #[test]
    fn a_punch_with_no_job_takes_the_rejected_ins_job_and_date_when_the_check_is_on() {
        let raw = Raw {
            rejected_in: Some(RawPunchLog::new(ldt(4, 30, 23), PunchType::In, Some(LaborStructureId::from_u128(55)))),
            ..Raw::default()
        };
        let c = plain_card();
        let r = rule("en", raw, Data::new())
            .handle_response(
                &c,
                &jobless(ldt(5, 1, 8), UFTCPunchType::Out),
                &handle_item(&[(CHECK_FOR_REJECTED_PUNCHES, "true")]),
                "s",
            )
            .unwrap()
            .unwrap();
        assert_eq!((r.job_id, r.earning_date), (JobId::from_u128(55), ld(4, 30)));
    }

    /// Java reads the rejected IN's date even when it found none: a null pointer.
    #[test]
    fn with_no_rejected_in_either_the_home_job_or_an_error() {
        let home = Employee::test(
            EmployeeId::from_u128(19),
            PROPERTY,
            "emp",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JobId::from_u128(77),
                ld(1, 1),
                ld(12, 31),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        );
        let c = TimeCardData::new().with_employee(home);
        let r = rule("en", Raw::default(), Data::new()).handle_response(
            &c,
            &jobless(ldt(5, 1, 8), UFTCPunchType::Out),
            &handle_item(&[(CHECK_FOR_REJECTED_PUNCHES, "true")]),
            "s",
        );
        assert_eq!(r, Err(PostPunchError::NoRejectedPunchFound));
    }

    #[test]
    fn only_one_earning_per_day_blocks_a_second_earning_of_the_type() {
        let mut existing =
            EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(19), JobId::from_u128(8), EarningTypeId::from_u128(7), today(), 1.0, 1.0, EarningSource::Manual);
        existing.calc_and_set_total_dollars();
        let c = plain_card().with_earnings(vec![existing]);
        let item = handle_item(&[(CHECK_FOR_ONLY_ONE_EARNING, "true")]);
        let r = rule("en", Raw::default(), Data::new()).handle_response(
            &c,
            &request(UFTCPunchType::Out, now(), PostPunchResponse::No),
            &item,
            "s",
        );
        assert_eq!(r, Ok(None));
        // A different type does not block it.
        let mut other = EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(19), JobId::from_u128(8), EarningTypeId::from_u128(9), today(), 1.0, 1.0, EarningSource::Manual);
        other.calc_and_set_total_dollars();
        let c = plain_card().with_earnings(vec![other]);
        let r = rule("en", Raw::default(), Data::new()).handle_response(
            &c,
            &request(UFTCPunchType::Out, now(), PostPunchResponse::No),
            &item,
            "s",
        );
        assert!(r.unwrap().is_some());
    }

    #[test]
    fn pre_screen_validation_suppresses_the_prompt_for_a_certification_started_today_or_ended_yesterday()
     {
        let cert =
            |start: LocalDate, end: LocalDate| EmployeeCertification::new(CertificationId::from_u128(9), "Survey", start, end);
        let with = |certs| {
            card(
                employee(true, true).with_certifications(certs),
                vec![shift(4.0, 0)],
            )
        };
        let prompt = |c: &TimeCardData, pre_screen: &str, id: Option<&'static str>| {
            let data = Data {
                pre_screen_id: id,
                ..Data::new()
            };
            !rule("en", Raw::default(), data)
                .run_post_punch(
                    c,
                    &log(UFTCPunchType::Out),
                    &item(&[(PRE_SCREEN_VALIDATION, pre_screen)]),
                )
                .is_empty()
        };
        let started_today = with(vec![cert(today(), today().plus_days(30))]);
        let ended_yesterday = with(vec![cert(today().minus_days(30), today().minus_days(1))]);
        let old = with(vec![cert(today().minus_days(30), today().minus_days(2))]);
        assert!(!prompt(&started_today, "true", Some("00000000-0000-0000-0000-000000000009")), "started today");
        assert!(
            !prompt(&ended_yesterday, "true", Some("00000000-0000-0000-0000-000000000009")),
            "ended yesterday"
        );
        assert!(prompt(&old, "true", Some("00000000-0000-0000-0000-000000000009")), "neither");
        assert!(
            prompt(&started_today, "false", Some("00000000-0000-0000-0000-000000000009")),
            "the check is off"
        );
        assert!(
            prompt(&started_today, "true", Some("10")),
            "a different certification"
        );
    }

    #[test]
    fn with_no_job_and_no_matching_shift_the_rejected_ins_job_is_used_for_the_activity_check() {
        // The clock named no job; a rejected IN names job 8, for which the employee is not active.
        let punch = PunchLog::new(now(), UFTCPunchType::Out);
        let raw = Raw {
            rejected_in: Some(RawPunchLog::new(
                now().minus_hours(5),
                PunchType::In,
                Some(LaborStructureId::from_u128(8)),
            )),
            ..Raw::default()
        };
        let c = card(employee(true, true), vec![]);
        let params = [
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
            (SHIFT_HOURS_FOR_OUT_PUNCH, "true"),
        ];
        assert!(
            rule("en", raw, Data::new())
                .run_post_punch(&c, &punch, &item(&params))
                .is_empty()
        );
        // Without the check there is no job at all.
        assert!(
            rule("en", Raw::default(), Data::new())
                .run_post_punch(&c, &punch, &item(&[]))
                .is_empty()
        );
    }

    #[test]
    fn an_out_with_no_shift_and_no_rejected_in_qualifies_at_exactly_the_minimum_hours() {
        let c = card(employee(true, true), vec![]);
        let params = [
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
            (SHIFT_HOURS_FOR_OUT_PUNCH, "true"),
        ];
        let r = rule("en", Raw::default(), Data::new()).run_post_punch(
            &c,
            &log(UFTCPunchType::Out),
            &item(&params),
        );
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn the_rejected_break_and_back_are_subtracted_from_the_rejected_span() {
        // IN 10h before, BREAK 6h before, BACK 5h before: 4 + 5 = 9 hours worked.
        let raw = Raw {
            rejected_in: Some(RawPunchLog::new(now().minus_hours(10), PunchType::In, None)),
            rejected_break: Some(RawPunchLog::new(
                now().minus_hours(6),
                PunchType::Break,
                None,
            )),
            rejected_back: Some(RawPunchLog::new(
                now().minus_hours(5),
                PunchType::Back,
                None,
            )),
        };
        let c = card(employee(true, true), vec![]);
        let at = |max: &'static str| {
            let params = [
                (CHECK_FOR_REJECTED_PUNCHES, "true"),
                (SHIFT_HOURS_FOR_OUT_PUNCH, "true"),
                (MAX_HOURS_WORKED_PROP, max),
            ];
            !rule("en", raw.clone(), Data::new())
                .run_post_punch(&c, &log(UFTCPunchType::Out), &item(&params))
                .is_empty()
        };
        assert!(at("9.5"), "9 hours is below 9.5");
        assert!(!at("9"), "the maximum is exclusive");
    }

    #[test]
    fn offline_items_carry_the_localized_message_and_the_answers() {
        let items = rule("es", Raw::default(), Data::new())
            .offline_post_punch_rule_items(&item(&[]), UFTCPunchType::Out)
            .unwrap();
        assert_eq!(
            (
                items[0].rule_item_id(),
                items[0].punch_type(),
                items[0].message()
            ),
            (RuleItemId::from_u128(19), "OUT", "ABC")
        );
        assert_eq!(
            items[0].responses_json(),
            r#"[{"response":"Yes","code":"YES"},{"response":"No","code":"NO"}]"#
        );
    }
}
