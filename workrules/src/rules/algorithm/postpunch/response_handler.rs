//! Port of `PostPunchResponseHandler`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/PostPunchResponseHandler.java`.
//!
//! The base the earning-generating post-punch rules share for `handleResponse`.
//! Java has it abstract with five getters; a rule supplies them as a
//! [`ResponseHandlerSpec`].
//!
//! **If** the employee's chosen answer is one the spec says generates an earning,
//! the handler builds a RULE earning request: `earningHours` hours of `earning`,
//! dated and paid on the punch's date, on a job, with the rule's description as
//! note. Otherwise nothing.
//!
//! # Which date
//!
//! The punch's own date — except for an **OUT** punch, where it is the date of the
//! shift that punch closes (found with [`find_matching_shift_for_punch`]). If there is
//! no such shift and the spec has a rejected-punch check that is switched on, the date
//! of the latest **rejected IN** within `maxHoursWorked` before the OUT: the IN of a
//! shift the clock refused to record.
//!
//! # Which job
//!
//! The punch's own job, if the clock named one. With none (`0`): the job of that same
//! rejected IN if the check is on and one exists, else the employee's home job on the
//! earning date; no home job is an error.
//!
//! [`find_matching_shift_for_punch`]: super::shift_matcher::find_matching_shift_for_punch

use ids::JobId;
use super::shift_matcher::find_matching_shift_for_punch;
use super::{PostPunchError, PostPunchResponse, RequestForPostPunchResponse, TimekeepingEarning};
use crate::common::enums::earning_source::EarningSource;
use crate::common::enums::punch_type::PunchType;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::punch_log::PunchLog;
use crate::entity::raw_punch_log::RawPunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::ports::RawPunchLogPort;
use crate::rules::rule_config::RuleConfig;
use joda_rs::LocalDate;

/// The five things Java's subclasses supply.
pub trait ResponseHandlerSpec {
    /// `getRuleConfig()`: the config whose defaults fill missing parameters.
    fn rule_config(&self) -> &dyn RuleConfig;
    /// The config's display name, for the earning's note (`RuleUtils.getRuleDescription`).
    fn config_name(&self) -> &str;
    /// `getPostPunchResponsesWhichWillGenerateEarnings()`.
    fn responses_that_generate_earnings(&self) -> &[PostPunchResponse];
    /// `getEarningProp()`: the parameter holding the earning type id.
    fn earning_prop(&self) -> Option<&str>;
    /// `getEarningHoursProp()`: the parameter holding the hours.
    fn earning_hours_prop(&self) -> Option<&str>;
    /// `getCheckForRejectedPunchesProp()`: the on/off parameter, if the rule has one.
    fn check_for_rejected_punches_prop(&self) -> Option<&str>;
    /// `getMaxHoursWorkedProp()`: the parameter bounding the look-back, if any.
    fn max_hours_worked_prop(&self) -> Option<&str>;
}

/// `PostPunchResponseHandler`.
pub struct PostPunchResponseHandler<S: ResponseHandlerSpec, R: RawPunchLogPort> {
    spec: S,
    raw_punch_logs: R,
}

impl<S: ResponseHandlerSpec, R: RawPunchLogPort> PostPunchResponseHandler<S, R> {
    /// Build a handler from a rule's spec and the raw-punch port.
    pub fn new(spec: S, raw_punch_logs: R) -> Self {
        Self {
            spec,
            raw_punch_logs,
        }
    }

    /// `handleResponse(timeCard, request, ruleItem)`.
    pub fn handle_response(
        &self,
        time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        let selected = request
            .selected_response()
            .ok_or(PostPunchError::NoResponseSelected)?;
        let response = PostPunchResponse::from_code(selected.code())
            .ok_or_else(|| PostPunchError::UnknownResponse(selected.code().to_string()))?;
        if !self
            .spec
            .responses_that_generate_earnings()
            .contains(&response)
        {
            return Ok(None);
        }
        let params = rule_item
            .params()
            .fixed(&self.spec.rule_config().default_values());
        self.build_earning(
            time_card,
            rule_item,
            rule_set_name,
            request.punch_log(),
            &params,
        )
    }

    fn build_earning(
        &self,
        time_card: &dyn TimeCard,
        rule_item: &RuleItem,
        rule_set_name: &str,
        punch_log: &PunchLog,
        params: &RuleParams,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        // A spec with no earning (it generates none) has no such parameters.
        let hours = self
            .spec
            .earning_hours_prop()
            .map_or(0.0, |prop| params.double_at(prop));
        let Some(earning_type_id) = self
            .spec
            .earning_prop()
            .and_then(|prop| params.id_at(prop))
        else {
            return Ok(None);
        };
        let employee = time_card
            .employee()
            .ok_or(PostPunchError::NoResponseSelected)?;
        let earning_date = self.earning_date(time_card, punch_log, params);
        let job_id = self.labor_structure_id(time_card, punch_log, earning_date, params)?;
        Ok(Some(TimekeepingEarning {
            employee_id: employee.id(),
            job_id,
            earning_type_id,
            earning_date,
            pay_date: earning_date,
            hours,
            dollars: 0.0,
            rate: 0.0,
            source: EarningSource::Rule,
            note: format!("Rule: {rule_set_name} - {}", self.spec.config_name()),
            rule_item_id: Some(rule_item.id()),
        }))
    }

    /// The rejected IN within `maxHoursWorked` before the punch, when the spec's
    /// check is switched on. `Double.parseDouble` of a missing parameter throws in
    /// Java; a missing one reads as zero here.
    fn latest_rejected_in(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        params: &RuleParams,
        max_hours_prop: &str,
    ) -> Option<RawPunchLog> {
        let employee = time_card.employee()?;
        let max_shift_length = params.double_at(max_hours_prop);
        let earliest = punch_log
            .punch_date_time()
            .minus_minutes((max_shift_length * 60.0) as i64);
        self.raw_punch_logs.latest_rejected_of_type_within(
            employee.property_id(),
            employee.id(),
            PunchType::In,
            earliest,
            punch_log.punch_date_time(),
        )
    }

    fn check_is_on(&self, params: &RuleParams) -> bool {
        self.spec
            .check_for_rejected_punches_prop()
            .is_some_and(|prop| params.bool_at(prop))
    }

    /// `determineEarningDate`.
    fn earning_date(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        params: &RuleParams,
    ) -> LocalDate {
        let mut date = punch_log.punch_date_time().to_local_date();
        if punch_log.punch_type() == UFTCPunchType::Out {
            if let Some(shift) = find_matching_shift_for_punch(time_card, punch_log) {
                date = shift.shift_date();
            } else if self.check_is_on(params)
                && let Some(max_prop) = self.spec.max_hours_worked_prop()
                && let Some(raw) = self.latest_rejected_in(time_card, punch_log, params, max_prop)
            {
                date = raw.punch_date_time().to_local_date();
            }
        }
        date
    }

    /// `determineAssignmentID`.
    fn labor_structure_id(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        earning_date: LocalDate,
        params: &RuleParams,
    ) -> Result<JobId, PostPunchError> {
        if let Some(id) = punch_log.labor_structure_id() {
            return Ok(id.as_job_id());
        }
        let from_rejected = if self.check_is_on(params) {
            self.spec
                .max_hours_worked_prop()
                .and_then(|prop| self.latest_rejected_in(time_card, punch_log, params, prop))
                .and_then(|raw| raw.labor_structure_id())
        } else {
            None
        };
        if let Some(id) = from_rejected {
            return Ok(id.as_job_id());
        }
        let employee = time_card
            .employee()
            .ok_or(PostPunchError::NoResponseSelected)?;
        employee
            .home_employee_job_status(earning_date)
            .map(|home| home.job_id())
            .ok_or(PostPunchError::LaborStructureNotDetermined {
                employee_id: employee.id(),
                date: earning_date,
            })
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, EmployeeShiftPunchId, LaborStructureId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::dailyearning::config::EARNING;
    use crate::rules::algorithm::postpunch::PostPunchResponseDto;
    use crate::rules::algorithm::postpunch::config::{
        EARNING_HOURS_PROP, SHORT_BREAK_NAME, ShortBreakPostPunchRuleConfig,
    };
    use crate::rules::algorithm::postpunch::short_break::ShortBreakResponseHandlerSpec;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDateTime;

    struct NoRaw;
    impl RawPunchLogPort for NoRaw {
        fn latest_rejected_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            _: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            None
        }
    }
    /// Returns a fixed rejected IN, ignoring the query.
    struct RejectedIn(RawPunchLog);
    impl RawPunchLogPort for RejectedIn {
        fn latest_rejected_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            _: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            Some(self.0.clone())
        }
    }
    /// A spec with the rejected-punch check, which `ShortBreak` lacks.
    struct CheckingSpec;
    impl ResponseHandlerSpec for CheckingSpec {
        fn rule_config(&self) -> &dyn RuleConfig {
            &ShortBreakPostPunchRuleConfig
        }
        fn config_name(&self) -> &str {
            "Checking"
        }
        fn responses_that_generate_earnings(&self) -> &[PostPunchResponse] {
            &[PostPunchResponse::No]
        }
        fn earning_prop(&self) -> Option<&str> {
            Some(EARNING)
        }
        fn earning_hours_prop(&self) -> Option<&str> {
            Some(EARNING_HOURS_PROP)
        }
        fn check_for_rejected_punches_prop(&self) -> Option<&str> {
            Some("check")
        }
        fn max_hours_worked_prop(&self) -> Option<&str> {
            Some("maxHours")
        }
    }

    fn now() -> LocalDateTime {
        LocalDateTime::of(2013, 5, 6, 14, 30, 0)
    }
    fn employee() -> Employee {
        Employee::test(
            EmployeeId::from_u128(15),
            PropertyId::from_u128(1),
            "emp",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(15),
                JobId::from_u128(77),
                LocalDateTime::of(2012, 1, 1, 0, 0, 0).to_local_date(),
                LocalDateTime::of(2014, 1, 1, 0, 0, 0).to_local_date(),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p = rule_params! { EARNING => "00000000-0000-0000-0000-00000090ef7c", EARNING_HOURS_PROP => "8.0" };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(15), RuleSetId::from_u128(12), "item", RuleClass::ShortBreakPpr, p)
    }
    fn request(
        kind: UFTCPunchType,
        job: impl Into<Option<LaborStructureId>>,
        answer: PostPunchResponse,
    ) -> RequestForPostPunchResponse {
        RequestForPostPunchResponse::new(
            job.into().map_or_else(
                || PunchLog::new(now(), kind),
                |id| PunchLog::new(now(), kind).with_labor_structure_id(id),
            ),
            RuleItemId::from_u128(15),
            vec![],
            "",
        )
        .with_selected_response(PostPunchResponseDto::from_response(answer))
    }
    fn short_break() -> PostPunchResponseHandler<ShortBreakResponseHandlerSpec, NoRaw> {
        PostPunchResponseHandler::new(ShortBreakResponseHandlerSpec, NoRaw)
    }

    // ---- java_parity_tests: PostPunchResponseHandlerTest.groovy ----

    #[test]
    fn handle_response_returns_nothing_if_the_selected_response_does_not_generate_earnings() {
        let c = TimeCardData::new();
        let r = short_break().handle_response(
            &c,
            &request(UFTCPunchType::Out, None, PostPunchResponse::Yes),
            &item(&[]),
            "set",
        );
        assert_eq!(r, Ok(None));
    }

    #[test]
    fn handle_response_creates_an_earning_if_the_selected_response_generates_earnings() {
        let c = TimeCardData::new().with_employee(employee());
        let r = short_break()
            .handle_response(
                &c,
                &request(UFTCPunchType::Out, LaborStructureId::from_u128(1020391), PostPunchResponse::No),
                &item(&[]),
                "ruleSet",
            )
            .unwrap()
            .expect("an earning");
        assert_eq!(r.employee_id, EmployeeId::from_u128(15));
        assert_eq!(r.job_id, JobId::from_u128(1020391));
        assert_eq!(r.earning_type_id, EarningTypeId::from_u128(9498492));
        assert_eq!(
            (r.earning_date, r.pay_date),
            (now().to_local_date(), now().to_local_date())
        );
        assert_eq!(r.hours, 8.0);
        assert_eq!(r.source, EarningSource::Rule);
        assert_eq!(r.note, format!("Rule: ruleSet - {SHORT_BREAK_NAME}"));
        assert_eq!(r.rule_item_id, Some(RuleItemId::from_u128(15)));
    }

    // ---- java_parity_tests: ShortBreakPostPunchRuleResponseHandlerTest.groovy ----

    #[test]
    fn the_short_break_spec_supplies_the_expected_getters() {
        let spec = ShortBreakResponseHandlerSpec;
        assert_eq!(spec.rule_config().rule_class(), RuleClass::ShortBreakPpr);
        assert_eq!(
            spec.responses_that_generate_earnings(),
            &[PostPunchResponse::No]
        );
        assert_eq!(spec.earning_prop(), Some(EARNING));
        assert_eq!(spec.earning_hours_prop(), Some(EARNING_HOURS_PROP));
        assert_eq!(
            (
                spec.check_for_rejected_punches_prop(),
                spec.max_hours_worked_prop()
            ),
            (None, None)
        );
    }

    // ---- behaviour from the Java ----

    #[test]
    fn missing_parameters_take_the_configs_defaults() {
        let c = TimeCardData::new().with_employee(employee());
        let bare = RuleItem::new(RuleItemId::from_u128(15), RuleSetId::from_u128(12), "item", RuleClass::ShortBreakPpr, RuleParams::new());
        let r = short_break()
            .handle_response(
                &c,
                &request(UFTCPunchType::In, LaborStructureId::from_u128(3), PostPunchResponse::No),
                &bare,
                "s",
            )
            .unwrap();
        assert!(r.is_none(), "the default configures no earning type");
    }

    #[test]
    fn no_selected_answer_or_an_unknown_code_is_an_error() {
        let c = TimeCardData::new();
        let unanswered = RequestForPostPunchResponse::new(
            PunchLog::new(now(), UFTCPunchType::In),
            RuleItemId::from_u128(15),
            vec![],
            "",
        );
        assert_eq!(
            short_break().handle_response(&c, &unanswered, &item(&[]), "s"),
            Err(PostPunchError::NoResponseSelected)
        );
        let junk = RequestForPostPunchResponse::new(
            PunchLog::new(now(), UFTCPunchType::In),
            RuleItemId::from_u128(15),
            vec![],
            "",
        )
        .with_selected_response(PostPunchResponseDto::new("?", "MAYBE"));
        assert_eq!(
            short_break().handle_response(&c, &junk, &item(&[]), "s"),
            Err(PostPunchError::UnknownResponse("MAYBE".into()))
        );
    }

    #[test]
    fn a_punch_without_a_job_falls_back_to_the_home_job_that_day() {
        let c = TimeCardData::new().with_employee(employee());
        let r = short_break()
            .handle_response(
                &c,
                &request(UFTCPunchType::In, None, PostPunchResponse::No),
                &item(&[]),
                "s",
            )
            .unwrap()
            .unwrap();
        assert_eq!(r.job_id, JobId::from_u128(77));
        // No home job on the date is an error.
        let nobody = TimeCardData::new().with_employee(Employee::test(EmployeeId::from_u128(15), PropertyId::from_u128(1), "emp", vec![]));
        assert_eq!(
            short_break().handle_response(
                &nobody,
                &request(UFTCPunchType::In, None, PostPunchResponse::No),
                &item(&[]),
                "s"
            ),
            Err(PostPunchError::LaborStructureNotDetermined {
                employee_id: EmployeeId::from_u128(15),
                date: now().to_local_date()
            })
        );
    }

    #[test]
    fn an_out_punch_takes_the_date_of_the_shift_it_closes() {
        // The shift began the day before; its OUT is the punch.
        let out_time = now();
        let shift = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(15),
            JobId::from_u128(3),
            out_time.to_local_date().minus_days(1),
            ShiftType::Actual,
            vec![EmployeeShiftPunch::new(
                EmployeeShiftPunchId::from_u128(1),
                PunchType::Out,
                PunchSource::Clock,
                out_time,
            )],
        );
        let c = TimeCardData::new()
            .with_employee(employee())
            .with_shifts(vec![shift]);
        let r = short_break()
            .handle_response(
                &c,
                &request(UFTCPunchType::Out, LaborStructureId::from_u128(3), PostPunchResponse::No),
                &item(&[]),
                "s",
            )
            .unwrap()
            .unwrap();
        assert_eq!(r.earning_date, out_time.to_local_date().minus_days(1));
        // An IN is dated by the punch itself, shift or not.
        let r = short_break()
            .handle_response(
                &c,
                &request(UFTCPunchType::In, LaborStructureId::from_u128(3), PostPunchResponse::No),
                &item(&[]),
                "s",
            )
            .unwrap()
            .unwrap();
        assert_eq!(r.earning_date, out_time.to_local_date());
    }

    #[test]
    fn with_no_matching_shift_the_rejected_in_dates_and_assigns_the_earning_when_the_check_is_on() {
        let rejected = RawPunchLog::new(now().minus_days(1), PunchType::In, Some(LaborStructureId::from_u128(55)));
        let handler = PostPunchResponseHandler::new(CheckingSpec, RejectedIn(rejected));
        let c = TimeCardData::new().with_employee(employee());
        let on = item(&[("check", "true"), ("maxHours", "16")]);
        let r = handler
            .handle_response(
                &c,
                &request(UFTCPunchType::Out, None, PostPunchResponse::No),
                &on,
                "s",
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            r.earning_date,
            now().to_local_date().minus_days(1),
            "dated by the rejected IN"
        );
        assert_eq!(
            r.job_id, JobId::from_u128(55),
            "and its job is used when the punch named none"
        );
        // Switched off: the punch's own date, and the home job.
        let off = item(&[("check", "false"), ("maxHours", "16")]);
        let r = handler
            .handle_response(
                &c,
                &request(UFTCPunchType::Out, None, PostPunchResponse::No),
                &off,
                "s",
            )
            .unwrap()
            .unwrap();
        assert_eq!((r.earning_date, r.job_id), (now().to_local_date(), JobId::from_u128(77)));
    }

    #[test]
    fn the_rejected_punch_look_back_is_the_max_hours_before_the_punch() {
        use std::cell::Cell;
        struct Spy(Cell<Option<(LocalDateTime, LocalDateTime)>>);
        impl RawPunchLogPort for &Spy {
            fn latest_rejected_of_type_within(
                &self,
                _: PropertyId,
                _: EmployeeId,
                kind: PunchType,
                from: LocalDateTime,
                to: LocalDateTime,
            ) -> Option<RawPunchLog> {
                assert_eq!(kind, PunchType::In);
                self.0.set(Some((from, to)));
                None
            }
        }
        let spy = Spy(Cell::new(None));
        let handler = PostPunchResponseHandler::new(CheckingSpec, &spy);
        let c = TimeCardData::new().with_employee(employee());
        let on = item(&[("check", "true"), ("maxHours", "1.5")]);
        handler
            .handle_response(
                &c,
                &request(UFTCPunchType::Out, None, PostPunchResponse::No),
                &on,
                "s",
            )
            .unwrap();
        // (int)(1.5 * 60) = 90 minutes back.
        assert_eq!(spy.0.get(), Some((now().minus_minutes(90), now())));
    }
}
