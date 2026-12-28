//! Port of `ScheduleValidationAttestationPostPunchRuleImpl` and its helpers
//! (`ScheduleValidationAttestationUtils`, `InPunchResponseHandler`, `OutPunchResponseHandler`,
//! `ShortBreakChecker`) and its response handler's spec.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/shifttimepunchtimemismatch/`.
//!
//! Compares a punch with the employee's **schedule** and, if it strays, asks YES / NO with a
//! custom prompt. Nothing is ever generated from the answer (`handleResponse` generates no
//! earning); the rule only attests.
//!
//! # The punch and the schedule
//!
//! Only IN, BREAK, BACK and OUT are considered. The clock's punch (cut to the minute) is matched
//! to a punch **anywhere on the card** by recorded time to the minute — the one with the latest
//! recorded time if several tie at the minute (the first of equal ones). *That punch's own type*
//! decides which checks run.
//!
//! The **matching schedule** is the card's schedule whose span, widened by `prePunchLimit` hours
//! before its start and `postPunchLimit` hours after its end, contains the clock's punch
//! (inclusive). If several contain it, the closest wins: by start time for an IN, by end time for
//! an OUT; for any other type the first one found.
//!
//! # What triggers a prompt
//!
//! - **`notScheduledEnabled`** and no schedule matches → prompt, for any of the four types.
//! - **IN** (needs a matching schedule): *late in* (the punch is more than `lateInThreshold` hours
//!   after the schedule starts, if `lateInEnabled`); *early in* (more than `earlyInThreshold` hours
//!   before it, if `earlyInEnabled`); or a *short break* (below).
//! - **BACK**: a *short break*.
//! - **OUT** (needs a matching schedule **and** an error-free shift matched to the OUT):
//!   - *long / short shift*: the shift's net hours minus the schedule's differ by more than
//!     `longShiftThreshold` (over) or `shortShiftThreshold` (under) — only if the shift has an IN;
//!   - *missed break* (`missedBreakEnabled`): the shift is at least `minShiftLength` hours and a break
//!     required for its length is missing — the first break (more than 0 and up to `firstBreakLimit`
//!     hours in) if the shift reaches `firstMinShiftLength`, the second (up to `secBreakLimit`)
//!     if it reaches `secMinShiftLength`. Unlike `MissingBreak`, a late break is **not** a
//!     failure here, only an absent one, and breaks of any length count;
//!   - *late / early out*: the punch is more than `lateOutThreshold` hours after, or `earlyOutThreshold`
//!     before, the **schedule's** end.
//! - **BREAK** never prompts, except through `notScheduledEnabled`.
//!
//! A *short break* (`shortBreakEnabled`): the latest other punch on the card by rounded time that is
//! on or before this one is a BREAK or OUT, is not at the same rounded time, and is less than
//! `minBreakLength` hours before it (adjusted or rounded times per `actualPunchTime`).

use super::config::{
    CUSTOM_PROMPT, EARLY_IN_ENABLED, EARLY_IN_THRESHOLD, EARLY_OUT_ENABLED, EARLY_OUT_THRESHOLD,
    LATE_IN_ENABLED, LATE_IN_THRESHOLD, LATE_OUT_ENABLED, LATE_OUT_THRESHOLD, LONG_SHIFT_ENABLED,
    LONG_SHIFT_THRESHOLD, MIN_SHIFT_LENGTH_PROP, MISSED_BREAK_ENABLED, NOT_SCHEDULED_ENABLED,
    POST_PUNCH_LIMIT, PRE_PUNCH_LIMIT, SCHEDULE_VALIDATION_ATTESTATION_NAME, SHORT_BREAK_ENABLED,
    SHORT_SHIFT_ENABLED, SHORT_SHIFT_THRESHOLD, ScheduleValidationAttestationPostPunchRuleConfig,
};
use super::missing_break::MissingBreakRequirement;
use super::response_handler::{PostPunchResponseHandler, ResponseHandlerSpec};
use super::shift_matcher::find_matching_shift_for_punch;
use super::{
    OfflinePostPunchRuleItem, PostPunchError, PostPunchResponse, PostPunchResponseDto,
    PostPunchRule, RequestForPostPunchResponse, TimekeepingEarning,
};
use crate::common::dates::duration_in_fractional_hours;
use crate::common::enums::punch_type::PunchType;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::employee_shift_punch::EmployeeShiftPunch;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::shiftearning::config::{
    ACTUAL_PUNCH_PROP, FIRST_BREAK_LIMIT, FIRST_MIN_SHIFT_LENGTH, MIN_BREAK_LENGTH,
    SEC_BREAK_LIMIT, SEC_MIN_SHIFT_LENGTH,
};
use crate::rules::params::RuleParams;
use crate::rules::ports::RawPunchLogPort;
use crate::rules::rule_config::RuleConfig;
use date_range_rs::datetimerange::date_time_range::DateTimeRange;
use joda_rs::LocalDateTime;

const RESPONSES: [PostPunchResponse; 2] = [PostPunchResponse::Yes, PostPunchResponse::No];

/// `ScheduleValidationAttestationPostPunchRuleResponseHandler`'s getters: it generates nothing.
pub struct ScheduleValidationResponseHandlerSpec;

impl ResponseHandlerSpec for ScheduleValidationResponseHandlerSpec {
    fn rule_config(&self) -> &dyn RuleConfig {
        &ScheduleValidationAttestationPostPunchRuleConfig
    }
    fn config_name(&self) -> &str {
        SCHEDULE_VALIDATION_ATTESTATION_NAME
    }
    fn responses_that_generate_earnings(&self) -> &[PostPunchResponse] {
        &[]
    }
    fn earning_prop(&self) -> Option<&str> {
        None
    }
    fn earning_hours_prop(&self) -> Option<&str> {
        None
    }
    fn check_for_rejected_punches_prop(&self) -> Option<&str> {
        None
    }
    fn max_hours_worked_prop(&self) -> Option<&str> {
        None
    }
}

/// `ScheduleValidationAttestationUtils.roundDateTimeDownToMinute`.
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

fn time_of(punch: &EmployeeShiftPunch, use_actual: bool) -> Option<LocalDateTime> {
    if use_actual {
        punch.adj_time()
    } else {
        punch.rounded_time()
    }
}

/// `ScheduleValidationAttestationUtils.findMatchingScheduledShiftForPunch`.
fn find_matching_scheduled_shift<'a>(
    time_card: &'a dyn TimeCard,
    punch_log: &PunchLog,
    pre_limit: f64,
    post_limit: f64,
) -> Option<&'a EmployeeShift> {
    let at = punch_log.punch_date_time();
    let mut best: Option<&EmployeeShift> = None;
    for schedule in time_card.schedules() {
        let (Some(start), Some(end)) = (schedule.start_date_time(), schedule.end_date_time())
        else {
            continue;
        };
        let window = DateTimeRange::of(
            start.minus_minutes((pre_limit * 60.0) as i64),
            end.plus_minutes((post_limit * 60.0) as i64),
        );
        if window.contains(at) && is_better_match(punch_log, best, schedule) {
            best = Some(schedule);
        }
    }
    best
}

/// `isBetterMatch`.
fn is_better_match(
    punch_log: &PunchLog,
    best: Option<&EmployeeShift>,
    candidate: &EmployeeShift,
) -> bool {
    let Some(best) = best else {
        return true;
    };
    let at = punch_log.punch_date_time();
    let distance = |shift: &EmployeeShift, end: bool| {
        let edge = if end {
            shift.end_date_time()
        } else {
            shift.start_date_time()
        };
        edge.map(|e| duration_in_fractional_hours(at, e).abs())
    };
    match punch_log.punch_type() {
        UFTCPunchType::In => {
            matches!((distance(candidate, false), distance(best, false)), (Some(c), Some(b)) if c < b)
        }
        UFTCPunchType::Out => {
            matches!((distance(candidate, true), distance(best, true)), (Some(c), Some(b)) if c < b)
        }
        _ => false,
    }
}

/// `ShortBreakChecker.shouldCreateResponseForBackPunch`.
fn short_break(
    punch: &EmployeeShiftPunch,
    item_params: &RuleParams,
    punches: &[&EmployeeShiftPunch],
) -> bool {
    if !item_params.bool_at(SHORT_BREAK_ENABLED) {
        return false;
    }
    let Some(rounded) = punch.rounded_time() else {
        return false;
    };
    // The latest other punch by rounded time on or before this one (the first of equals).
    let prior = punches
        .iter()
        .copied()
        .filter(|p| !std::ptr::eq(*p, punch))
        .filter(|p| p.rounded_time().is_some_and(|t| t <= rounded))
        .reduce(|best, p| {
            if p.rounded_time() > best.rounded_time() {
                p
            } else {
                best
            }
        });
    let Some(prior) = prior else {
        return false;
    };
    if prior.rounded_time() == punch.rounded_time() {
        return false;
    }
    let use_actual = item_params.bool_at(ACTUAL_PUNCH_PROP);
    let (Some(from), Some(to)) = (time_of(prior, use_actual), time_of(punch, use_actual)) else {
        return false;
    };
    matches!(prior.punch_type(), PunchType::Break | PunchType::Out)
        && duration_in_fractional_hours(from, to) < item_params.double_at(MIN_BREAK_LENGTH)
}

/// `InPunchResponseHandler.shouldCreateResponseForInPunch`.
fn in_punch_triggers(
    punch: &EmployeeShiftPunch,
    params: &RuleParams,
    schedule: Option<&EmployeeShift>,
    punches: &[&EmployeeShiftPunch],
) -> bool {
    let Some(schedule) = schedule else {
        return false;
    };
    let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
    let punch_time = time_of(punch, use_actual).map(to_the_minute);
    let start = schedule.start_date_time().map(to_the_minute);
    let exceeds = |from: Option<LocalDateTime>, to: Option<LocalDateTime>, threshold: &str| match (
        from, to,
    ) {
        (Some(from), Some(to)) => {
            duration_in_fractional_hours(from, to) > params.double_at(threshold)
        }
        _ => false,
    };
    (params.bool_at(LATE_IN_ENABLED) && exceeds(start, punch_time, LATE_IN_THRESHOLD))
        || (params.bool_at(EARLY_IN_ENABLED) && exceeds(punch_time, start, EARLY_IN_THRESHOLD))
        || short_break(punch, params, punches)
}

/// The first break starting more than `prior_limit` and up to `limit` hours after the shift
/// started, never the excluded one (the local `findBreakPeriod…` has no late fallback).
fn find_break_within(
    breaks: &[DateTimeRange],
    shift_start: LocalDateTime,
    prior_limit: f64,
    limit: f64,
    exclude: Option<usize>,
) -> Option<usize> {
    breaks.iter().enumerate().find_map(|(i, b)| {
        let hours = duration_in_fractional_hours(shift_start, b.start());
        (Some(i) != exclude && hours > prior_limit && hours <= limit).then_some(i)
    })
}

/// `OutPunchResponseHandler.shouldCreateResponseForMissedBreakForOutPunch`.
fn missed_break(params: &RuleParams, shift: &EmployeeShift) -> bool {
    if !params.bool_at(MISSED_BREAK_ENABLED) {
        return false;
    }
    let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
    let hours = shift.net_hours_using(use_actual);
    if hours < params.double_at(MIN_SHIFT_LENGTH_PROP) {
        return false;
    }
    // Divergence 151: Java passes a null shift start on.
    let Some(start) = shift.punch_time_of_type(PunchType::In, use_actual) else {
        return false;
    };
    let breaks = shift.breaks_using(use_actual);
    let (first_limit, second_limit) = (
        params.double_at(FIRST_BREAK_LIMIT),
        params.double_at(SEC_BREAK_LIMIT),
    );
    let first = find_break_within(&breaks, start, 0.0, first_limit, None);
    let second = find_break_within(&breaks, start, first_limit, second_limit, first);
    [
        MissingBreakRequirement::new(
            params.double_at(FIRST_MIN_SHIFT_LENGTH),
            first_limit,
            first.map(|i| breaks[i].clone()),
        ),
        MissingBreakRequirement::new(
            params.double_at(SEC_MIN_SHIFT_LENGTH),
            second_limit,
            second.map(|i| breaks[i].clone()),
        ),
    ]
    .iter()
    .filter(|r| hours >= r.min_shift_length())
    .any(|r| r.break_is_missing_or_not_within_configured_time_limit(start))
}

/// `shouldCreateResponseForLongOrShortShiftForOutPunch`.
fn long_or_short_shift(
    params: &RuleParams,
    scheduled: &EmployeeShift,
    shift: &EmployeeShift,
) -> bool {
    let (long_on, short_on) = (
        params.bool_at(LONG_SHIFT_ENABLED),
        params.bool_at(SHORT_SHIFT_ENABLED),
    );
    if shift.punch_index_of_type(PunchType::In).is_none() || !(long_on || short_on) {
        return false;
    }
    let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
    let difference = shift.net_hours_using(use_actual) - scheduled.net_hours_using(use_actual);
    (long_on && difference > params.double_at(LONG_SHIFT_THRESHOLD))
        || (short_on && -difference > params.double_at(SHORT_SHIFT_THRESHOLD))
}

/// `shouldCreateResponseForLateOrEarlyOutForOutPunch`, measured against the **schedule's** end.
fn late_or_early_out(
    punch: &EmployeeShiftPunch,
    params: &RuleParams,
    scheduled: &EmployeeShift,
) -> bool {
    let (late_on, early_on) = (
        params.bool_at(LATE_OUT_ENABLED),
        params.bool_at(EARLY_OUT_ENABLED),
    );
    if !(late_on || early_on) {
        return false;
    }
    let (Some(out), Some(end)) = (
        punch.punch_time().map(to_the_minute),
        scheduled.end_date_time().map(to_the_minute),
    ) else {
        return false;
    };
    let apart = duration_in_fractional_hours(out, end).abs();
    (late_on && out > end && apart > params.double_at(LATE_OUT_THRESHOLD))
        || (early_on && out < end && apart > params.double_at(EARLY_OUT_THRESHOLD))
}

/// `ScheduleValidationAttestationPostPunchRuleImpl`.
pub struct ScheduleValidationAttestationPostPunchRule<R: RawPunchLogPort> {
    handler: PostPunchResponseHandler<ScheduleValidationResponseHandlerSpec, R>,
}

impl<R: RawPunchLogPort> ScheduleValidationAttestationPostPunchRule<R> {
    /// Build the rule over the raw-punch port its (earning-less) handler holds.
    pub fn new(raw_punch_logs: R) -> Self {
        Self {
            handler: PostPunchResponseHandler::new(
                ScheduleValidationResponseHandlerSpec,
                raw_punch_logs,
            ),
        }
    }

    fn should_create_response(
        punch_log: &PunchLog,
        punch: &EmployeeShiftPunch,
        params: &RuleParams,
        punches: &[&EmployeeShiftPunch],
        time_card: &dyn TimeCard,
    ) -> bool {
        let schedule = find_matching_scheduled_shift(
            time_card,
            punch_log,
            params.double_at(PRE_PUNCH_LIMIT),
            params.double_at(POST_PUNCH_LIMIT),
        );
        if params.bool_at(NOT_SCHEDULED_ENABLED) && schedule.is_none() {
            return true;
        }
        match punch.punch_type() {
            PunchType::In => in_punch_triggers(punch, params, schedule, punches),
            PunchType::Back => short_break(punch, params, punches),
            PunchType::Out => {
                // Divergence 151: Java calls `.get()` on the matched shift even if there is none.
                let (Some(schedule), Some(shift)) = (
                    schedule,
                    find_matching_shift_for_punch(time_card, punch_log),
                ) else {
                    return false;
                };
                long_or_short_shift(params, schedule, shift)
                    || missed_break(params, shift)
                    || late_or_early_out(punch, params, schedule)
            }
            _ => false,
        }
    }
}

impl<R: RawPunchLogPort> PostPunchRule for ScheduleValidationAttestationPostPunchRule<R> {
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        if !matches!(
            punch_log.punch_type(),
            UFTCPunchType::In | UFTCPunchType::Break | UFTCPunchType::Back | UFTCPunchType::Out
        ) {
            return Vec::new();
        }
        let params = rule_item
            .params()
            .fixed(&ScheduleValidationAttestationPostPunchRuleConfig.default_values());
        let minute = to_the_minute(punch_log.punch_date_time());
        let punches: Vec<&EmployeeShiftPunch> = time_card
            .shifts()
            .iter()
            .flat_map(|s| s.punches())
            .collect();
        // `max(comparing(getPunchTime))` keeps the first of equals.
        let matching = punches
            .iter()
            .copied()
            .filter(|p| p.punch_time().map(to_the_minute) == Some(minute))
            .reduce(|best, p| {
                if p.punch_time() > best.punch_time() {
                    p
                } else {
                    best
                }
            });
        let Some(punch) = matching else {
            return Vec::new();
        };
        if !Self::should_create_response(punch_log, punch, &params, &punches, time_card) {
            return Vec::new();
        }
        vec![RequestForPostPunchResponse::new(
            punch_log.clone(),
            rule_item.id(),
            RESPONSES
                .iter()
                .map(|r| PostPunchResponseDto::from_response(*r))
                .collect(),
            params.get(CUSTOM_PROMPT).unwrap_or_default(),
        )]
    }

    /// Delegates to the earning-less handler, so it generates nothing.
    fn handle_response(
        &self,
        time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        self.handler
            .handle_response(time_card, request, rule_item, rule_set_name)
    }

    /// Java returns `null`: this rule does not run offline.
    fn offline_post_punch_rule_items(
        &self,
        _rule_item: &RuleItem,
        _punch_type: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeShiftId, EmployeeShiftPunchId, JobId, LaborStructureId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::raw_punch_log::RawPunchLog;
    use crate::entity::time_card::TimeCardData;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;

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
    fn rule() -> ScheduleValidationAttestationPostPunchRule<NoRaw> {
        ScheduleValidationAttestationPostPunchRule::new(NoRaw)
    }
    fn at(h: i32, m: i32) -> LocalDateTime {
        LocalDateTime::of(2021, 1, 1, h, m, 0)
    }
    fn punch(id: EmployeeShiftPunchId, kind: PunchType, time: LocalDateTime) -> EmployeeShiftPunch {
        EmployeeShiftPunch::new(id, kind, PunchSource::Clock, time)
    }
    /// A shift of the given type with a span and punches.
    fn shift(
        kind: ShiftType,
        span: (LocalDateTime, LocalDateTime),
        punches: Vec<EmployeeShiftPunch>,
    ) -> EmployeeShift {
        EmployeeShift::test(EmployeeShiftId::from_u128(1), EmployeeId::from_u128(1), JobId::from_u128(2), LocalDate::of(2021, 1, 1), kind, punches)
            .with_times(Some(span.0), Some(span.1))
    }
    /// `new EmployeeShift(shift)` in the Groovy: a schedule with the same span.
    fn schedule(
        span: (LocalDateTime, LocalDateTime),
        net: f64,
        punches: Vec<EmployeeShiftPunch>,
    ) -> EmployeeShift {
        shift(ShiftType::Schedule, span, punches).with_net_hours(net)
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut params = RuleParams::new();
        for (k, v) in extra {
            params.set(*k, *v);
        }
        RuleItem::new(
            RuleItemId::from_u128(5),
            RuleSetId::from_u128(1),
            "sva",
            RuleClass::ScheduleValidationAttestationPpr,
            params,
        )
    }
    fn log(kind: UFTCPunchType, time: LocalDateTime) -> PunchLog {
        PunchLog::new(time, kind).with_labor_structure_id(LaborStructureId::from_u128(2))
    }
    fn run(card: &TimeCardData, punch_log: &PunchLog, extra: &[(&str, &str)]) -> usize {
        rule().run_post_punch(card, punch_log, &item(extra)).len()
    }

    // ---- java_parity_tests: ScheduleValidationAttestationPostPunchRuleImplTest.groovy ----

    #[test]
    fn punches_other_than_in_out_back_break_do_nothing() {
        for kind in UFTCPunchType::VALUES.iter().filter(|k| {
            !matches!(
                k,
                UFTCPunchType::In | UFTCPunchType::Out | UFTCPunchType::Break | UFTCPunchType::Back
            )
        }) {
            assert_eq!(
                run(&TimeCardData::new(), &log(*kind, at(9, 0)), &[]),
                0,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn punching_in_late_or_early_creates_requests_if_configured() {
        // (minute, late on, early on, expected)
        for (minute, late, early, expected) in [
            (30, "true", "true", 0),
            (30, "false", "false", 0),
            (45, "false", "false", 0),
            (15, "false", "false", 0),
            (33, "true", "true", 0),
            (27, "true", "true", 0),
            (50, "true", "false", 1),
            (10, "false", "true", 1),
        ] {
            let span = (at(9, 30), at(17, 30));
            let p = punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(9, minute));
            let employee_shift = shift(ShiftType::Actual, span, vec![p]);
            let card = TimeCardData::new()
                .with_shifts(vec![employee_shift])
                .with_schedules(vec![schedule(span, 8.0, vec![])]);
            let params = [
                (LATE_IN_THRESHOLD, "0.25"),
                (LATE_IN_ENABLED, late),
                (EARLY_IN_ENABLED, early),
                (EARLY_IN_THRESHOLD, "0.25"),
                (ACTUAL_PUNCH_PROP, "true"),
                (PRE_PUNCH_LIMIT, "2.0"),
                (POST_PUNCH_LIMIT, "2.0"),
            ];
            assert_eq!(
                run(&card, &log(UFTCPunchType::In, at(9, minute)), &params),
                expected,
                "minute {minute} late={late} early={early}"
            );
        }
    }

    #[test]
    fn back_and_in_punches_create_responses_if_the_break_is_shorter_than_the_threshold() {
        // The Groovy pairs (BREAK, BACK) and (OUT, IN); the shift doubles as the schedule.
        let cases = [
            (at(10, 0), at(10, 30), "true", 0),
            (at(10, 0), at(10, 15), "true", 1),
            (at(10, 0), at(10, 15), "false", 0),
            (at(10, 0), at(10, 45), "true", 0),
        ];
        for (break_type, back_type, log_type) in [
            (PunchType::Break, PunchType::Back, UFTCPunchType::Back),
            (PunchType::Out, PunchType::In, UFTCPunchType::In),
        ] {
            for (break_at, back_at, enabled, expected) in cases {
                let span = (at(9, 30), at(17, 30));
                let s = shift(
                    ShiftType::Actual,
                    span,
                    vec![
                        punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(9, 30)),
                        punch(EmployeeShiftPunchId::from_u128(2), break_type, break_at),
                        punch(EmployeeShiftPunchId::from_u128(3), back_type, back_at),
                    ],
                );
                let card = TimeCardData::new()
                    .with_shifts(vec![s.clone()])
                    .with_schedules(vec![s]);
                let params = [
                    (MIN_BREAK_LENGTH, "0.5"),
                    (SHORT_BREAK_ENABLED, enabled),
                    (ACTUAL_PUNCH_PROP, "true"),
                    (PRE_PUNCH_LIMIT, "2.0"),
                    (POST_PUNCH_LIMIT, "2.0"),
                ];
                assert_eq!(
                    run(&card, &log(log_type, back_at), &params),
                    expected,
                    "{break_type:?} {back_at:?} {enabled}"
                );
            }
        }
    }

    fn out_card(
        out: LocalDateTime,
        net: Option<f64>,
        in_at: Option<LocalDateTime>,
    ) -> TimeCardData {
        let span = (at(9, 0), at(17, 0));
        let sched = schedule(
            span,
            8.0,
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(9, 0)),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Out, at(17, 0)),
            ],
        );
        let punches = vec![
            punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, in_at.unwrap_or(at(9, 0))),
            punch(EmployeeShiftPunchId::from_u128(2), PunchType::Out, out),
        ];
        let mut emp = shift(ShiftType::Schedule, span, punches);
        if let Some(n) = net {
            emp = emp.with_net_hours(n);
        }
        TimeCardData::new()
            .with_shifts(vec![emp])
            .with_schedules(vec![sched])
    }

    #[test]
    fn out_punches_create_responses_for_late_or_early_outs() {
        for (out, late, early, expected) in [
            (at(17, 0), "false", "false", 0),
            (at(18, 0), "false", "false", 0),
            (at(16, 0), "false", "false", 0),
            (at(16, 0), "true", "false", 0),
            (at(17, 0), "true", "false", 0),
            (at(17, 20), "true", "false", 1),
            (at(17, 0), "false", "true", 0),
            (at(16, 40), "false", "true", 1),
            (at(17, 30), "false", "true", 0),
        ] {
            let params = [
                (LATE_OUT_ENABLED, late),
                (LATE_OUT_THRESHOLD, "0.25"),
                (EARLY_OUT_ENABLED, early),
                (EARLY_OUT_THRESHOLD, "0.25"),
                (ACTUAL_PUNCH_PROP, "true"),
            ];
            assert_eq!(
                run(
                    &out_card(out, Some(8.0), None),
                    &log(UFTCPunchType::Out, out),
                    &params
                ),
                expected,
                "{out:?} {late} {early}"
            );
        }
    }

    #[test]
    fn out_punches_create_responses_for_long_or_short_shifts() {
        for (in_at, out, long, short, expected) in [
            (at(9, 0), at(17, 0), "false", "false", 0),
            (at(9, 0), at(20, 0), "false", "false", 0),
            (at(11, 0), at(13, 0), "false", "false", 0),
            (at(9, 0), at(17, 0), "true", "false", 0),
            (at(9, 0), at(20, 0), "true", "false", 1),
            (at(11, 0), at(13, 0), "true", "false", 0),
            (at(9, 0), at(17, 0), "false", "true", 0),
            (at(9, 0), at(20, 0), "false", "true", 0),
            (at(11, 0), at(13, 0), "false", "true", 1),
        ] {
            let params = [
                (LONG_SHIFT_ENABLED, long),
                (LONG_SHIFT_THRESHOLD, "0.5"),
                (SHORT_SHIFT_ENABLED, short),
                (SHORT_SHIFT_THRESHOLD, "0.5"),
                (PRE_PUNCH_LIMIT, "4.0"),
                (POST_PUNCH_LIMIT, "4.0"),
                (ACTUAL_PUNCH_PROP, "true"),
            ];
            let card = out_card(out, None, Some(in_at));
            assert_eq!(
                run(&card, &log(UFTCPunchType::Out, out), &params),
                expected,
                "{in_at:?}-{out:?} long={long} short={short}"
            );
        }
    }

    #[test]
    fn missing_breaks_no_response_if_the_shift_is_shorter_than_the_minimum() {
        let t = at(9, 0);
        let matching = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            t.to_local_date(),
            ShiftType::Actual,
            vec![punch(EmployeeShiftPunchId::from_u128(1), PunchType::Out, t)],
        )
        .with_net_hours(4.0);
        let card = TimeCardData::new().with_shifts(vec![matching]);
        let params = [
            (MIN_SHIFT_LENGTH_PROP, "8.0"),
            (MISSED_BREAK_ENABLED, "true"),
            (PRE_PUNCH_LIMIT, "2.0"),
            (POST_PUNCH_LIMIT, "2.0"),
        ];
        let punch_log = PunchLog::new(t, UFTCPunchType::Out).with_labor_structure_id(LaborStructureId::from_u128(5));
        assert_eq!(run(&card, &punch_log, &params), 0);
    }

    fn day(h: i32, m: i32) -> LocalDateTime {
        LocalDateTime::of(2017, 1, 1, h, m, 0)
    }
    fn long_shift(
        punches: Vec<EmployeeShiftPunch>,
        schedule_span: (LocalDateTime, LocalDateTime),
    ) -> TimeCardData {
        // Not ACTUAL (the Groovy leaves the type null), so net hours compute from these punches.
        let s = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(12),
            day(14, 30).to_local_date(),
            ShiftType::Schedule,
            punches,
        )
        .with_net_hours(12.0)
        .with_times(Some(at(9, 0)), Some(at(17, 0)));
        let sched = schedule(schedule_span, 8.0, vec![]);
        TimeCardData::new()
            .with_shifts(vec![s])
            .with_schedules(vec![sched])
    }
    fn timed_out() -> PunchLog {
        PunchLog::new(day(14, 30), UFTCPunchType::Out).with_labor_structure_id(LaborStructureId::from_u128(12))
    }

    #[test]
    fn missing_breaks_no_response_if_both_breaks_are_taken() {
        let card = long_shift(
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, day(2, 0)),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Break, day(7, 0)),
                punch(EmployeeShiftPunchId::from_u128(3), PunchType::Back, day(7, 30)),
                punch(EmployeeShiftPunchId::from_u128(4), PunchType::Break, day(12, 0)),
                punch(EmployeeShiftPunchId::from_u128(5), PunchType::Back, day(12, 30)),
                punch(EmployeeShiftPunchId::from_u128(6), PunchType::Out, day(14, 30)),
            ],
            (day(0, 0), day(23, 0)),
        );
        let params = [
            (MIN_SHIFT_LENGTH_PROP, "8.0"),
            (ACTUAL_PUNCH_PROP, "false"),
            (PRE_PUNCH_LIMIT, "2.0"),
            (POST_PUNCH_LIMIT, "2.0"),
        ];
        assert_eq!(run(&card, &timed_out(), &params), 0);
        // And with the check on: both are present within their limits, so still nothing.
        let on = [
            (MIN_SHIFT_LENGTH_PROP, "8.0"),
            (MISSED_BREAK_ENABLED, "true"),
            (ACTUAL_PUNCH_PROP, "false"),
            (PRE_PUNCH_LIMIT, "24.0"),
            (POST_PUNCH_LIMIT, "24.0"),
        ];
        assert_eq!(run(&card, &timed_out(), &on), 0);
    }

    #[test]
    fn a_response_is_created_for_a_missing_break_when_the_rule_prompts_for_them() {
        let card = long_shift(
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, day(2, 0)),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Break, day(7, 0)),
                punch(EmployeeShiftPunchId::from_u128(3), PunchType::Back, day(7, 30)),
                punch(EmployeeShiftPunchId::from_u128(4), PunchType::Out, day(14, 30)),
            ],
            (day(0, 0), day(23, 0)),
        );
        let params = [
            (MIN_SHIFT_LENGTH_PROP, "8.0"),
            (MIN_BREAK_LENGTH, "0.5"),
            (ACTUAL_PUNCH_PROP, "false"),
            (MISSED_BREAK_ENABLED, "true"),
            (PRE_PUNCH_LIMIT, "24.0"),
            (POST_PUNCH_LIMIT, "24.0"),
        ];
        assert_eq!(run(&card, &timed_out(), &params), 1);
    }

    #[test]
    fn any_valid_punch_creates_a_response_when_the_rule_looks_for_the_user_not_being_scheduled() {
        for (kind, shift_kind) in [
            (UFTCPunchType::In, PunchType::In),
            (UFTCPunchType::Out, PunchType::Out),
            (UFTCPunchType::Back, PunchType::Back),
            (UFTCPunchType::Break, PunchType::Break),
        ] {
            let t = at(9, 0);
            let s = EmployeeShift::test(
                EmployeeShiftId::from_u128(1),
                EmployeeId::from_u128(1),
                JobId::from_u128(5),
                t.to_local_date(),
                ShiftType::Actual,
                vec![punch(EmployeeShiftPunchId::from_u128(1), shift_kind, t)],
            );
            let card = TimeCardData::new().with_shifts(vec![s]);
            let punch_log = PunchLog::new(t, kind).with_labor_structure_id(LaborStructureId::from_u128(5));
            for (flag, expected) in [("false", 0), ("true", 1)] {
                let params = [
                    (NOT_SCHEDULED_ENABLED, flag),
                    (PRE_PUNCH_LIMIT, "2.0"),
                    (POST_PUNCH_LIMIT, "2.0"),
                ];
                assert_eq!(
                    run(&card, &punch_log, &params),
                    expected,
                    "{kind:?} notScheduled={flag}"
                );
            }
        }
    }

    #[test]
    fn handle_response_generates_nothing() {
        let card = TimeCardData::new();
        let request =
            RequestForPostPunchResponse::new(log(UFTCPunchType::Out, at(9, 0)), RuleItemId::from_u128(5), vec![], "")
                .with_selected_response(PostPunchResponseDto::from_response(PostPunchResponse::No));
        assert_eq!(
            rule().handle_response(&card, &request, &item(&[]), "RS"),
            Ok(None)
        );
    }

    // ---- java_parity_tests: ScheduleValidationAttestationPostPunchRuleResponseHandlerTest.groovy ----

    #[test]
    fn the_handler_spec_has_no_earning_properties() {
        let spec = ScheduleValidationResponseHandlerSpec;
        assert_eq!(
            spec.rule_config().rule_class(),
            RuleClass::ScheduleValidationAttestationPpr
        );
        assert!(spec.responses_that_generate_earnings().is_empty());
        assert_eq!(
            (spec.earning_prop(), spec.earning_hours_prop()),
            (None, None)
        );
    }

    // ---- behaviour from the Java ----

    #[test]
    fn the_prompt_is_the_custom_prompt_and_the_answers_are_yes_and_no() {
        let t = at(9, 0);
        let s = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            t.to_local_date(),
            ShiftType::Actual,
            vec![punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, t)],
        );
        let card = TimeCardData::new().with_shifts(vec![s]);
        let punch_log = PunchLog::new(t, UFTCPunchType::In).with_labor_structure_id(LaborStructureId::from_u128(5));
        let r = rule().run_post_punch(
            &card,
            &punch_log,
            &item(&[
                (NOT_SCHEDULED_ENABLED, "true"),
                (CUSTOM_PROMPT, "Were you scheduled?"),
            ]),
        );
        assert_eq!(r[0].message(), "Were you scheduled?");
        assert_eq!(
            (
                r[0].rule_item_id(),
                r[0].responses()
                    .iter()
                    .map(|d| d.code())
                    .collect::<Vec<_>>()
            ),
            (RuleItemId::from_u128(5), vec!["YES", "NO"])
        );
    }

    #[test]
    fn a_punch_with_no_matching_punch_on_the_card_asks_nothing() {
        assert_eq!(
            run(
                &TimeCardData::new(),
                &log(UFTCPunchType::In, at(9, 0)),
                &[(NOT_SCHEDULED_ENABLED, "true")]
            ),
            0
        );
    }

    #[test]
    fn the_schedule_window_is_inclusive_and_widened_by_the_limits() {
        // Schedule 09:00-17:00; punch an hour and a half before its start.
        let early = at(7, 30);
        let card = TimeCardData::new()
            .with_shifts(vec![shift(
                ShiftType::Actual,
                (early, at(17, 0)),
                vec![punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, early)],
            )])
            .with_schedules(vec![schedule((at(9, 0), at(17, 0)), 8.0, vec![])]);
        let punch_log = log(UFTCPunchType::In, early);
        // 2 hours before: inside the window, so a schedule matches and "not scheduled" does not fire.
        assert_eq!(
            run(
                &card,
                &punch_log,
                &[(NOT_SCHEDULED_ENABLED, "true"), (PRE_PUNCH_LIMIT, "2.0")]
            ),
            0
        );
        // 1 hour before: outside it, so the employee counts as unscheduled.
        assert_eq!(
            run(
                &card,
                &punch_log,
                &[(NOT_SCHEDULED_ENABLED, "true"), (PRE_PUNCH_LIMIT, "1.0")]
            ),
            1
        );
        // Exactly on the edge counts as inside.
        assert_eq!(
            run(
                &card,
                &punch_log,
                &[(NOT_SCHEDULED_ENABLED, "true"), (PRE_PUNCH_LIMIT, "1.5")]
            ),
            0
        );
    }

    #[test]
    fn an_in_punch_picks_the_schedule_with_the_nearest_start() {
        // Two schedules both contain the punch; the one starting nearer to 13:00 is chosen, and a
        // late-in against it is then measured from that start.
        let punch_at = at(13, 10);
        let card = TimeCardData::new()
            .with_shifts(vec![shift(
                ShiftType::Actual,
                (punch_at, at(20, 0)),
                vec![punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, punch_at)],
            )])
            .with_schedules(vec![
                schedule((at(8, 0), at(20, 0)), 12.0, vec![]),
                schedule((at(13, 0), at(20, 0)), 7.0, vec![]),
            ]);
        let params = [
            (LATE_IN_ENABLED, "true"),
            (LATE_IN_THRESHOLD, "0.25"),
            (PRE_PUNCH_LIMIT, "2.0"),
            (POST_PUNCH_LIMIT, "2.0"),
        ];
        // 10 minutes after 13:00 is within the threshold; measured from 08:00 it would be hours late.
        assert_eq!(run(&card, &log(UFTCPunchType::In, punch_at), &params), 0);
    }

    #[test]
    fn a_break_punch_never_prompts_except_for_not_scheduled() {
        let t = at(12, 0);
        let span = (at(9, 0), at(17, 0));
        let s = shift(
            ShiftType::Actual,
            span,
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(9, 0)),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t),
            ],
        );
        let card = TimeCardData::new()
            .with_shifts(vec![s])
            .with_schedules(vec![schedule(span, 8.0, vec![])]);
        let everything = [
            (LATE_IN_ENABLED, "true"),
            (EARLY_IN_ENABLED, "true"),
            (SHORT_BREAK_ENABLED, "true"),
            (LONG_SHIFT_ENABLED, "true"),
            (SHORT_SHIFT_ENABLED, "true"),
            (MISSED_BREAK_ENABLED, "true"),
            (LATE_OUT_ENABLED, "true"),
            (EARLY_OUT_ENABLED, "true"),
        ];
        assert_eq!(run(&card, &log(UFTCPunchType::Break, t), &everything), 0);
    }

    #[test]
    fn offline_items_are_not_available() {
        assert_eq!(
            rule().offline_post_punch_rule_items(&item(&[]), UFTCPunchType::In),
            None
        );
    }
}
