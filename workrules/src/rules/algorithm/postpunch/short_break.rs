//! Port of `ShortBreakPostPunchRuleImpl` and `ShortBreakPostPunchRuleResponseHandler`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/shortbreak/`.
//!
//! When an employee clocks back **IN** or **BACK** from a break that was shorter than
//! `minBreakTime` hours, asks them — with the configured message, answers YES / NO —
//! whether they took a full break. A **NO** generates an earning of `earningHours`
//! hours of `earning` (a meal-break penalty) through the shared response handler.
//!
//! # Finding the break
//!
//! Only IN and BACK punches are looked at. The clock's punch is matched to a punch
//! **anywhere on the card**, by recorded time to the minute (the first such punch;
//! unlike the shift matcher it ignores job and shift errors). Its **prior** punch is
//! the latest *other* punch on the card whose **rounded** time is on or before the
//! matched punch's rounded time. No request if there is none, or if the two rounded
//! times are equal (a job change records an OUT and an IN at the same instant). Else a
//! request if the prior punch is a BREAK or an OUT and the gap — between the punches'
//! adjusted times with `actualPunchTime`, else their rounded times — is **less than**
//! `minBreakTime`.
//!
//! # Responding
//!
//! With `checkForOnlyOneEarning`, no earning if the card already has **any** earning of
//! the configured type dated the punch's date, whatever wrote it.

use super::config::{
    CHECK_FOR_ONLY_ONE_EARNING, MESSAGE_PROP, MIN_BREAK_TIME_PROP, SHORT_BREAK_NAME,
    ShortBreakPostPunchRuleConfig,
};
use super::response_handler::{PostPunchResponseHandler, ResponseHandlerSpec};
use super::{
    OfflinePostPunchRuleItem, PostPunchError, PostPunchResponse, PostPunchResponseDto,
    PostPunchRule, RequestForPostPunchResponse, TimekeepingEarning,
};
use crate::common::dates::duration_in_fractional_hours;
use crate::common::enums::punch_type::PunchType;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::employee_shift_punch::EmployeeShiftPunch;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::algorithm::shiftearning::config::ACTUAL_PUNCH_PROP;
use crate::rules::params::RuleParams;
use crate::rules::ports::RawPunchLogPort;
use crate::rules::rule_config::RuleConfig;
use joda_rs::LocalDateTime;

/// The answers offered: YES, NO — and only NO generates an earning.
const RESPONSES: [PostPunchResponse; 2] = [PostPunchResponse::Yes, PostPunchResponse::No];
const GENERATE_EARNING: [PostPunchResponse; 1] = [PostPunchResponse::No];

/// `ShortBreakPostPunchRuleResponseHandler`'s five getters.
pub struct ShortBreakResponseHandlerSpec;

impl ResponseHandlerSpec for ShortBreakResponseHandlerSpec {
    fn rule_config(&self) -> &dyn RuleConfig {
        &ShortBreakPostPunchRuleConfig
    }
    fn config_name(&self) -> &str {
        SHORT_BREAK_NAME
    }
    fn responses_that_generate_earnings(&self) -> &[PostPunchResponse] {
        &GENERATE_EARNING
    }
    fn earning_prop(&self) -> Option<&str> {
        Some(EARNING)
    }
    fn earning_hours_prop(&self) -> Option<&str> {
        Some(super::config::EARNING_HOURS_PROP)
    }
    fn check_for_rejected_punches_prop(&self) -> Option<&str> {
        None
    }
    fn max_hours_worked_prop(&self) -> Option<&str> {
        None
    }
}

/// `ShortBreakPostPunchRuleImpl`.
pub struct ShortBreakPostPunchRule<R: RawPunchLogPort> {
    handler: PostPunchResponseHandler<ShortBreakResponseHandlerSpec, R>,
}

impl<R: RawPunchLogPort> ShortBreakPostPunchRule<R> {
    /// Build the rule over the raw-punch port its handler uses.
    pub fn new(raw_punch_logs: R) -> Self {
        Self {
            handler: PostPunchResponseHandler::new(ShortBreakResponseHandlerSpec, raw_punch_logs),
        }
    }

    fn responses() -> Vec<PostPunchResponseDto> {
        RESPONSES
            .iter()
            .map(|r| PostPunchResponseDto::from_response(*r))
            .collect()
    }

    fn message(rule_item: &RuleItem) -> String {
        rule_item
            .params()
            .get(MESSAGE_PROP)
            .unwrap_or_default()
            .to_string()
    }
}

fn to_the_minute(time: LocalDateTime) -> LocalDateTime {
    LocalDateTime::of(
        time.year(),
        time.month_value(),
        time.day_of_month(),
        time.hour(),
        time.minute(),
        0,
    )
}

/// `ShiftUtil.getPunchTime(punch, useActual)`: the adjusted or the rounded time.
fn time_of(punch: &EmployeeShiftPunch, use_actual: bool) -> Option<LocalDateTime> {
    if use_actual {
        punch.adj_time()
    } else {
        punch.rounded_time()
    }
}

impl<R: RawPunchLogPort> PostPunchRule for ShortBreakPostPunchRule<R> {
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        if !matches!(
            punch_log.punch_type(),
            UFTCPunchType::In | UFTCPunchType::Back
        ) {
            return Vec::new();
        }
        let time = to_the_minute(punch_log.punch_date_time());
        let punches: Vec<&EmployeeShiftPunch> = time_card
            .shifts()
            .iter()
            .flat_map(|shift| shift.punches())
            .collect();
        let Some(matched) = punches
            .iter()
            .copied()
            .find(|p| p.punch_time() == Some(time))
        else {
            return Vec::new();
        };
        let Some(matched_rounded) = matched.rounded_time() else {
            return Vec::new();
        };
        // The latest other punch on or before it, by rounded time (first of equals).
        let prior = punches
            .iter()
            .copied()
            .filter(|p| !std::ptr::eq(*p, matched))
            .filter(|p| p.rounded_time().is_some_and(|t| t <= matched_rounded))
            .reduce(|best, p| {
                if p.rounded_time() > best.rounded_time() {
                    p
                } else {
                    best
                }
            });
        let Some(prior) = prior else {
            return Vec::new();
        };
        if prior.rounded_time() == matched.rounded_time() {
            return Vec::new(); // a job change
        }

        let params = rule_item
            .params()
            .fixed(&ShortBreakPostPunchRuleConfig.default_values());
        if !is_short_break(matched, prior, &params) {
            return Vec::new();
        }
        vec![RequestForPostPunchResponse::new(
            punch_log.clone(),
            rule_item.id(),
            Self::responses(),
            Self::message(rule_item),
        )]
    }

    fn handle_response(
        &self,
        time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        let params = rule_item.params();
        if params.bool_at(CHECK_FOR_ONLY_ONE_EARNING) {
            let day = request.punch_log().punch_date_time().to_local_date();
            let earning_id = params.id_at(EARNING);
            if time_card
                .earnings()
                .iter()
                .any(|e| e.earning_date() == day && Some(e.earning_type_id()) == earning_id)
            {
                return Ok(None);
            }
        }
        self.handler
            .handle_response(time_card, request, rule_item, rule_set_name)
    }

    fn offline_post_punch_rule_items(
        &self,
        rule_item: &RuleItem,
        punch_type: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>> {
        Some(vec![OfflinePostPunchRuleItem::new(
            rule_item.id(),
            punch_type.code(),
            Self::message(rule_item),
            responses_json(&Self::responses()),
        )])
    }
}

/// The prior punch is a BREAK or OUT and the gap is under `minBreakTime` hours.
fn is_short_break(
    punch: &EmployeeShiftPunch,
    prior: &EmployeeShiftPunch,
    params: &RuleParams,
) -> bool {
    let min_break = params.double_at(MIN_BREAK_TIME_PROP);
    let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
    let (Some(from), Some(to)) = (time_of(prior, use_actual), time_of(punch, use_actual)) else {
        return false;
    };
    matches!(prior.punch_type(), PunchType::Break | PunchType::Out)
        && duration_in_fractional_hours(from, to) < min_break
}

/// `gson.toJson(List<PostPunchResponseDTO>)`: `[{"response":"Yes","code":"YES"},…]`
/// — Gson writes fields in declaration order, response then code.
pub(crate) fn responses_json(responses: &[PostPunchResponseDto]) -> String {
    let quote = |text: &str| serde_json::Value::String(text.to_string()).to_string();
    let items: Vec<String> = responses
        .iter()
        .map(|r| {
            format!(
                "{{\"response\":{},\"code\":{}}}",
                quote(r.response()),
                quote(r.code())
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeEarningId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, EmployeeShiftPunchId, JobId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::earning_source::EarningSource;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_earning::EmployeeEarning;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::raw_punch_log::RawPunchLog;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::postpunch::config::EARNING_HOURS_PROP;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;

    struct NoRaw;
    impl RawPunchLogPort for NoRaw {
        fn latest_rejected_of_type_within(
            &self,
            _p: PropertyId,
            _e: EmployeeId,
            _t: PunchType,
            _from: LocalDateTime,
            _to: LocalDateTime,
        ) -> Option<RawPunchLog> {
            None
        }
    }
    fn rule() -> ShortBreakPostPunchRule<NoRaw> {
        ShortBreakPostPunchRule::new(NoRaw)
    }
    fn at(h: i32, m: i32, s: i32) -> LocalDateTime {
        LocalDateTime::of(2017, 1, 1, h, m, s)
    }
    /// A punch with the same punch, rounded and adjusted time.
    fn punch(id: EmployeeShiftPunchId, kind: PunchType, time: LocalDateTime) -> EmployeeShiftPunch {
        EmployeeShiftPunch::new(id, kind, PunchSource::Clock, time)
    }
    fn card(punches: Vec<EmployeeShiftPunch>) -> TimeCardData {
        let shift = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            LocalDate::of(2017, 1, 1),
            ShiftType::Actual,
            punches,
        );
        TimeCardData::new().with_shifts(vec![shift])
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p = rule_params! { MIN_BREAK_TIME_PROP => "0.5", ACTUAL_PUNCH_PROP => "true" };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(15), RuleSetId::from_u128(1), "sb", RuleClass::ShortBreakPpr, p)
    }
    fn log(kind: UFTCPunchType, time: LocalDateTime) -> PunchLog {
        PunchLog::new(time, kind)
    }

    // ---- java_parity_tests: ShortBreakPostPunchRuleImplTest.groovy ----

    #[test]
    fn punches_other_than_breaks_do_nothing() {
        for kind in UFTCPunchType::VALUES
            .iter()
            .filter(|k| !matches!(k, UFTCPunchType::In | UFTCPunchType::Back))
        {
            let c = card(vec![]);
            assert!(
                rule()
                    .run_post_punch(&c, &log(*kind, at(12, 15, 13)), &item(&[]))
                    .is_empty(),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn no_requests_if_a_matching_punch_cannot_be_found() {
        let c = card(vec![]);
        assert!(
            rule()
                .run_post_punch(&c, &log(UFTCPunchType::In, at(12, 15, 13)), &item(&[]))
                .is_empty()
        );
    }

    #[test]
    fn no_requests_if_a_prior_punch_cannot_be_found() {
        let c = card(vec![punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(0, 0, 0))]);
        let out = rule().run_post_punch(&c, &log(UFTCPunchType::In, at(0, 0, 13)), &item(&[]));
        assert!(out.is_empty(), "the only punch is the match itself");
    }

    #[test]
    fn no_requests_if_the_prior_punch_is_of_the_same_time_because_that_signals_a_job_change() {
        let c = card(vec![
            punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(0, 0, 0)),
            punch(EmployeeShiftPunchId::from_u128(2), PunchType::Out, at(12, 10, 0)),
            punch(EmployeeShiftPunchId::from_u128(3), PunchType::In, at(12, 10, 0)),
        ]);
        assert!(
            rule()
                .run_post_punch(&c, &log(UFTCPunchType::In, at(12, 10, 13)), &item(&[]))
                .is_empty()
        );
    }

    #[test]
    fn no_requests_if_the_break_is_equal_to_or_longer_than_the_minimum() {
        let c = card(vec![
            punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(0, 0, 0)),
            punch(EmployeeShiftPunchId::from_u128(2), PunchType::Out, at(5, 0, 0)),
            punch(EmployeeShiftPunchId::from_u128(3), PunchType::In, at(5, 30, 0)),
        ]);
        assert!(
            rule()
                .run_post_punch(&c, &log(UFTCPunchType::In, at(5, 30, 0)), &item(&[]))
                .is_empty()
        );
    }

    #[test]
    fn a_request_is_created_if_the_break_is_shorter_than_the_minimum() {
        let c = card(vec![
            punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(0, 0, 0)),
            punch(EmployeeShiftPunchId::from_u128(2), PunchType::Break, at(5, 15, 0)),
            punch(EmployeeShiftPunchId::from_u128(3), PunchType::In, at(5, 30, 0)),
        ]);
        let punch_log = log(UFTCPunchType::In, at(5, 30, 0));
        let out = rule().run_post_punch(&c, &punch_log, &item(&[(MESSAGE_PROP, "message")]));
        assert_eq!(out.len(), 1);
        let r = &out[0];
        assert_eq!(r.punch_log(), &punch_log);
        assert_eq!(r.rule_item_id(), RuleItemId::from_u128(15));
        let codes: Vec<_> = r.responses().iter().map(|d| d.code()).collect();
        assert_eq!(codes, vec!["YES", "NO"]);
        assert_eq!(r.message(), "message");
        assert!(r.selected_response().is_none());
    }

    fn request_for(day_time: LocalDateTime) -> RequestForPostPunchResponse {
        RequestForPostPunchResponse::new(log(UFTCPunchType::Out, day_time), RuleItemId::from_u128(15), vec![], "")
            .with_selected_response(PostPunchResponseDto::from_response(PostPunchResponse::No))
    }
    fn earning_on(day: LocalDateTime, type_id: EarningTypeId) -> EmployeeEarning {
        EmployeeEarning::new(
            EmployeeEarningId::from_u128(0),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            type_id,
            day.to_local_date(),
            1.0,
            1.0,
            EarningSource::Manual,
        )
    }
    fn employee() -> Employee {
        Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JobId::from_u128(5),
                LocalDate::of(2016, 1, 1),
                LocalDate::of(2018, 1, 1),
                crate::common::enums::employee_pay_type::EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
    }

    #[test]
    fn handle_response_delegates_to_the_response_handler() {
        // Flag off: an existing earning of another type does not matter; the handler runs.
        let when = at(12, 0, 0);
        let c = TimeCardData::new()
            .with_employee(employee())
            .with_earnings(vec![earning_on(when, EarningTypeId::from_u128(47))]);
        let it = item(&[
            (CHECK_FOR_ONLY_ONE_EARNING, "false"),
            (EARNING, "00000000-0000-0000-0000-000000000009"),
            (EARNING_HOURS_PROP, "1"),
        ]);
        let out = rule()
            .handle_response(&c, &request_for(when), &it, "RS")
            .unwrap();
        assert!(out.is_some(), "the NO answer generates an earning");
    }

    #[test]
    fn handle_response_is_not_delegated_when_one_earning_per_day_is_set_and_one_exists() {
        let when = at(12, 0, 0);
        let c = TimeCardData::new()
            .with_employee(employee())
            .with_earnings(vec![earning_on(when, EarningTypeId::from_u128(15))]);
        let it = item(&[
            (CHECK_FOR_ONLY_ONE_EARNING, "true"),
            (EARNING, "00000000-0000-0000-0000-00000000000f"),
            (EARNING_HOURS_PROP, "1"),
        ]);
        assert_eq!(
            rule().handle_response(&c, &request_for(when), &it, "RS"),
            Ok(None)
        );
        // An earning of another type, or on another day, does not block it.
        let other_type = TimeCardData::new()
            .with_employee(employee())
            .with_earnings(vec![earning_on(when, EarningTypeId::from_u128(16))]);
        assert!(
            rule()
                .handle_response(&other_type, &request_for(when), &it, "RS")
                .unwrap()
                .is_some()
        );
        let other_day = TimeCardData::new()
            .with_employee(employee())
            .with_earnings(vec![earning_on(when.plus_days(1), EarningTypeId::from_u128(15))]);
        assert!(
            rule()
                .handle_response(&other_day, &request_for(when), &it, "RS")
                .unwrap()
                .is_some()
        );
    }

    // ---- behaviour from the Java ----

    #[test]
    fn the_gap_uses_adjusted_times_unless_actual_is_off() {
        // Rounded times are 30 minutes apart (not short); adjusted times 15 (short).
        let mk = |id, kind, rounded, adj| {
            punch(id, kind, rounded).with_times(Some(rounded), Some(adj), Some(rounded))
        };
        let c = card(vec![
            mk(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(0, 0, 0), at(0, 0, 0)),
            mk(EmployeeShiftPunchId::from_u128(2), PunchType::Break, at(5, 0, 0), at(5, 15, 0)),
            mk(EmployeeShiftPunchId::from_u128(3), PunchType::In, at(5, 30, 0), at(5, 30, 0)),
        ]);
        let l = log(UFTCPunchType::In, at(5, 30, 0));
        assert_eq!(
            rule()
                .run_post_punch(&c, &l, &item(&[(ACTUAL_PUNCH_PROP, "true")]))
                .len(),
            1
        );
        assert!(
            rule()
                .run_post_punch(&c, &l, &item(&[(ACTUAL_PUNCH_PROP, "false")]))
                .is_empty()
        );
    }

    #[test]
    fn a_prior_punch_that_is_not_a_break_or_out_does_not_count() {
        let c = card(vec![
            punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(5, 20, 0)),
            punch(EmployeeShiftPunchId::from_u128(2), PunchType::Back, at(5, 30, 0)),
        ]);
        assert!(
            rule()
                .run_post_punch(&c, &log(UFTCPunchType::Back, at(5, 30, 0)), &item(&[]))
                .is_empty()
        );
    }

    #[test]
    fn the_prior_punch_is_the_latest_other_punch_by_rounded_time_across_shifts() {
        // An OUT 10 minutes earlier on an earlier shift is the prior; BREAK further back is ignored.
        let first = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            LocalDate::of(2017, 1, 1),
            ShiftType::Actual,
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(0, 0, 0)),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Break, at(1, 0, 0)),
                punch(EmployeeShiftPunchId::from_u128(3), PunchType::Out, at(5, 20, 0)),
            ],
        );
        let second = EmployeeShift::test(
            EmployeeShiftId::from_u128(2),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            LocalDate::of(2017, 1, 1),
            ShiftType::Actual,
            vec![punch(EmployeeShiftPunchId::from_u128(4), PunchType::In, at(5, 30, 0))],
        );
        let c = TimeCardData::new().with_shifts(vec![first, second]);
        assert_eq!(
            rule()
                .run_post_punch(&c, &log(UFTCPunchType::In, at(5, 30, 0)), &item(&[]))
                .len(),
            1
        );
    }

    #[test]
    fn offline_items_carry_the_message_and_the_answers_as_json_for_the_punch_type() {
        let items = rule()
            .offline_post_punch_rule_items(
                &item(&[(MESSAGE_PROP, "Did you?")]),
                UFTCPunchType::Back,
            )
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(
            (
                items[0].rule_item_id(),
                items[0].punch_type(),
                items[0].message()
            ),
            (RuleItemId::from_u128(15), "BACK", "Did you?")
        );
        assert_eq!(
            items[0].responses_json(),
            r#"[{"response":"Yes","code":"YES"},{"response":"No","code":"NO"}]"#
        );
    }

    #[test]
    fn the_message_is_the_raw_parameter_and_empty_when_unset() {
        assert_eq!(ShortBreakPostPunchRule::<NoRaw>::message(&item(&[])), "");
    }
}
