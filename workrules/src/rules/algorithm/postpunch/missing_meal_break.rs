//! Port of `MissingMealBreakRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/MissingMealBreakRuleImpl.java`.
//!
//! When an employee clocks **OUT** from a shift on which they did not take a meal
//! break in time, asks them to ENTER BREAK or say they DID NOT TAKE BREAK. It never
//! generates an earning (`handleResponse` is a no-op); the answers drive the clock.
//!
//! **Which shift.** The one the OUT closes ([`find_matching_shift_for_punch`] — an
//! error-free shift on the punch's job); none, no request.
//!
//! **Which breaks count.** The shift's breaks (adjusted or rounded times per
//! `actualPunchTime`) of at least `minBreakLength` hours. A break is "in range" of a
//! limit if it starts less than that many hours after the first IN.
//!
//! **Up to two requests:**
//! 1. *First break*: if the shift's net hours are at least `firstMinShiftLength`, look
//!    for a break in range of `firstBreakLimit`. One is **used up** (so it cannot also
//!    satisfy the second test); none → a request carrying `firstMissingBreakMessage`.
//! 2. *Second break*: if the hours are at least `secMinShiftLength`, a break in range of
//!    `secBreakLimit` among those **left**; none → a request carrying
//!    `secondMissingBreakMessage`.
//!
//! A request with an empty message is not sent. Each request carries four extra values
//! for the clock to hand back: `inPunch` (the first IN's time), `noBreakViolationMsg`,
//! `breakTimeViolationMsg` and `minBreakLength`.

use super::config::{
    BREAK_TIME_VIOLATION_MESSAGE, FIRST_MISSING_BREAK_MESSAGE, MissingMealBreakRuleConfig,
    NO_BREAK_VIOLATION_MESSAGE, SECOND_MISSING_BREAK_MESSAGE,
};
use super::shift_matcher::find_matching_shift_for_punch;
use super::{
    ExtraDataValue, OfflinePostPunchRuleItem, PostPunchError, PostPunchResponse,
    PostPunchResponseDto, PostPunchRule, RequestForPostPunchResponse, TimekeepingEarning,
};
use crate::common::dates::duration_in_fractional_hours;
use crate::common::enums::punch_type::PunchType;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::shiftearning::config::{
    ACTUAL_PUNCH_PROP, FIRST_BREAK_LIMIT, FIRST_MIN_SHIFT_LENGTH, MIN_BREAK_LENGTH,
    SEC_BREAK_LIMIT, SEC_MIN_SHIFT_LENGTH,
};
use crate::rules::rule_config::RuleConfig;
use date_range_rs::datetimerange::date_time_range::DateTimeRange;
use joda_rs::LocalDateTime;

const RESPONSES: [PostPunchResponse; 2] = [
    PostPunchResponse::EnterBreak,
    PostPunchResponse::DidNotTakeBreak,
];

/// `MissingMealBreakRuleImpl`.
pub struct MissingMealBreakRule;

/// `findBreakWithinRangeOf`: index of the first break starting before `hours`.
fn find_break_within(
    breaks: &[DateTimeRange],
    in_start: Option<LocalDateTime>,
    hours: f64,
) -> Option<usize> {
    let in_start = in_start?;
    breaks
        .iter()
        .position(|b| duration_in_fractional_hours(in_start, b.start()) < hours)
}

impl PostPunchRule for MissingMealBreakRule {
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        if punch_log.punch_type() != UFTCPunchType::Out {
            return Vec::new();
        }
        let Some(shift) = find_matching_shift_for_punch(time_card, punch_log) else {
            return Vec::new();
        };
        let params = rule_item
            .params()
            .fixed(&MissingMealBreakRuleConfig.default_values());
        let min_break = params.double_at(MIN_BREAK_LENGTH);
        let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
        let shift_hours = shift.net_hours_using(use_actual);
        let in_start = shift.punch_time_of_type(PunchType::In, use_actual);
        let mut breaks: Vec<DateTimeRange> = shift
            .breaks_using(use_actual)
            .into_iter()
            .filter(|b| b.duration().fractional_hours() >= min_break)
            .collect();

        let text = |key: &str| params.get(key).unwrap_or_default().to_string();
        let mut messages = Vec::new();

        // First break.
        if shift_hours >= params.double_at(FIRST_MIN_SHIFT_LENGTH) {
            match find_break_within(&breaks, in_start, params.double_at(FIRST_BREAK_LIMIT)) {
                Some(index) => {
                    breaks.remove(index);
                }
                None => messages.push(text(FIRST_MISSING_BREAK_MESSAGE)),
            }
        }
        // Second break, among the breaks left.
        if shift_hours >= params.double_at(SEC_MIN_SHIFT_LENGTH)
            && find_break_within(&breaks, in_start, params.double_at(SEC_BREAK_LIMIT)).is_none()
        {
            messages.push(text(SECOND_MISSING_BREAK_MESSAGE));
        }

        messages
            .into_iter()
            .filter(|message| !message.is_empty())
            .map(|message| {
                RequestForPostPunchResponse::new(
                    punch_log.clone(),
                    rule_item.id(),
                    RESPONSES
                        .iter()
                        .map(|r| PostPunchResponseDto::from_response(*r))
                        .collect(),
                    message,
                )
                .with_extra("inPunch", ExtraDataValue::DateTime(in_start))
                .with_extra(
                    "noBreakViolationMsg",
                    ExtraDataValue::Text(text(NO_BREAK_VIOLATION_MESSAGE)),
                )
                .with_extra(
                    "breakTimeViolationMsg",
                    ExtraDataValue::Text(text(BREAK_TIME_VIOLATION_MESSAGE)),
                )
                .with_extra("minBreakLength", ExtraDataValue::Number(min_break))
            })
            .collect()
    }

    /// A no-op: the answers drive the clock, not an earning.
    fn handle_response(
        &self,
        _time_card: &dyn TimeCard,
        _request: &RequestForPostPunchResponse,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        Ok(None)
    }

    /// Java's version throws: it calls `initializeRule`, which reads the rule's
    /// `shift` field — set only by a prior `runPostPunch` on the same instance, and the
    /// bean is request-scoped, so on a fresh one it is null (divergence 147). Returns `None`.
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
    use ids::{EmployeeId, EmployeeShiftId, EmployeeShiftPunchId, LaborStructureId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::time_card::TimeCardData;
    use crate::rules::params::RuleParams;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;

    const JOB: LaborStructureId = LaborStructureId::from_u128(1);

    fn punch_in_time() -> LocalDateTime {
        LocalDate::of(2015, 2, 14).at_start_of_day()
    }
    fn msgs() -> RuleParams {
        let mut p = MissingMealBreakRuleConfig.default_values();
        for key in [
            FIRST_MISSING_BREAK_MESSAGE,
            SECOND_MISSING_BREAK_MESSAGE,
            NO_BREAK_VIOLATION_MESSAGE,
            BREAK_TIME_VIOLATION_MESSAGE,
        ] {
            p.set(key, "some message");
        }
        p
    }
    fn item(params: RuleParams) -> RuleItem {
        RuleItem::new(RuleItemId::from_u128(2), RuleSetId::from_u128(1), "mmb", RuleClass::MissingMealBreakPpr, params)
    }
    /// Groovy's `createEmployeeShift(hours, firstBreakTime, secondBreakTime)`: IN at the
    /// punch-in time; a break from it lasting `first` minutes, then a second starting a
    /// minute later lasting `second`; the OUT punched `hours` after, its adjusted time
    /// still the punch-in time (as in the spec).
    fn shift(hours: i64, first: i64, second: i64) -> EmployeeShift {
        let t0 = punch_in_time();
        let punch = |id, kind, punch_time, adj: LocalDateTime, rounded| {
            EmployeeShiftPunch::new(id, kind, PunchSource::Clock, t0).with_times(
                punch_time,
                Some(adj),
                rounded,
            )
        };
        let b1_end = t0.plus_minutes(first);
        let b2_start = t0.plus_minutes(first + 1);
        let b2_end = b2_start.plus_minutes(second);
        EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JOB.as_job_id(),
            t0.to_local_date(),
            // The Groovy leaves `shiftType` unset (null), which is not ACTUAL: that is what lets
            // `ShiftUtil.getNetHours` compute from these punches, none of which has a rounded
            // time, instead of returning zero for the missing-in/out errors it would derive.
            ShiftType::Schedule,
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, None, t0, None),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Break, None, t0, Some(t0)),
                punch(EmployeeShiftPunchId::from_u128(3), PunchType::Back, None, b1_end, Some(b1_end)),
                punch(EmployeeShiftPunchId::from_u128(4), PunchType::Break, None, b2_start, Some(b2_start)),
                punch(EmployeeShiftPunchId::from_u128(5), PunchType::Back, None, b2_end, Some(b2_end)),
                punch(EmployeeShiftPunchId::from_u128(6), PunchType::Out, Some(t0.plus_hours(hours)), t0, None),
            ],
        )
        .with_adj_hours(hours as f64)
    }
    fn log(kind: UFTCPunchType, hours: i64) -> PunchLog {
        PunchLog::new(punch_in_time().plus_hours(hours), kind).with_labor_structure_id(JOB)
    }
    fn run(
        shifts: Vec<EmployeeShift>,
        punch: &PunchLog,
        params: RuleParams,
    ) -> Vec<RequestForPostPunchResponse> {
        let card = TimeCardData::new().with_shifts(shifts);
        MissingMealBreakRule.run_post_punch(&card, punch, &item(params))
    }

    // ---- java_parity_tests: MissingMealBreakRuleImplTest.groovy ----

    #[test]
    fn rule_returns_empty_in_these_scenarios() {
        let errored = shift(12, 30, 30).with_errors(vec![ShiftErrorType::MissingOut]);
        for (kind, shifts, scenario) in [
            (
                UFTCPunchType::In,
                vec![shift(12, 30, 30)],
                "not an out punch",
            ),
            (UFTCPunchType::Out, vec![errored], "shift has errors"),
            (
                UFTCPunchType::Out,
                vec![shift(12, 30, 30)],
                "shift long enough with no break violations",
            ),
            (
                UFTCPunchType::Out,
                vec![shift(3, 0, 0)],
                "shift not long enough for first break violation",
            ),
        ] {
            // The Groovy sets the punch time to in + 12 hours for every row.
            let punch = log(kind, 12);
            assert!(run(shifts, &punch, msgs()).is_empty(), "{scenario}");
        }
    }

    #[test]
    fn rule_does_not_return_empty_in_these_scenarios() {
        for (hours, shift_hours, expected_key, scenario) in [
            (
                shift(6, 29, 0),
                6,
                FIRST_MISSING_BREAK_MESSAGE,
                "first break too short",
            ),
            (
                shift(11, 29, 30),
                11,
                SECOND_MISSING_BREAK_MESSAGE,
                "first break too short, long shift",
            ),
            (
                shift(11, 30, 29),
                11,
                SECOND_MISSING_BREAK_MESSAGE,
                "second break too short",
            ),
        ] {
            let punch = log(UFTCPunchType::Out, shift_hours);
            let params = msgs();
            let results = run(vec![hours], &punch, params.clone());
            let r = &results[0];
            assert_eq!(r.responses().len(), 2, "{scenario}");
            assert_eq!(
                r.responses()[0].code(),
                PostPunchResponse::EnterBreak.code(),
                "{scenario}"
            );
            assert_eq!(
                r.responses()[1].code(),
                PostPunchResponse::DidNotTakeBreak.code(),
                "{scenario}"
            );
            assert_eq!(r.rule_item_id(), RuleItemId::from_u128(2), "{scenario}");
            assert_eq!(r.punch_log(), &punch, "{scenario}");
            assert_eq!(r.message(), params.get(expected_key).unwrap(), "{scenario}");
        }
    }

    #[test]
    fn rule_returns_two_results_when_both_breaks_are_missing() {
        let punch = log(UFTCPunchType::Out, 11);
        let results = run(vec![shift(11, 0, 0)], &punch, msgs());
        assert_eq!(results.len(), 2);
        for r in &results {
            assert_eq!(r.responses().len(), 2);
            assert_eq!(r.rule_item_id(), RuleItemId::from_u128(2));
            assert_eq!(r.punch_log(), &punch);
            assert_eq!(r.message(), "some message");
        }
    }

    #[test]
    fn handle_response_returns_nothing() {
        let card = TimeCardData::new();
        let request = RequestForPostPunchResponse::new(log(UFTCPunchType::Out, 11), RuleItemId::from_u128(2), vec![], "");
        assert_eq!(
            MissingMealBreakRule.handle_response(&card, &request, &item(msgs()), "RS"),
            Ok(None)
        );
    }

    // ---- behaviour from the Java ----

    /// A message left empty is not sent, so a request needs its message configured.
    #[test]
    fn a_request_with_an_empty_message_is_not_sent() {
        let punch = log(UFTCPunchType::Out, 11);
        let mut params = msgs();
        params.set(FIRST_MISSING_BREAK_MESSAGE, "");
        let results = run(vec![shift(11, 0, 0)], &punch, params);
        assert_eq!(results.len(), 1, "only the second-break request");
        let mut none = msgs();
        none.set(FIRST_MISSING_BREAK_MESSAGE, "");
        none.set(SECOND_MISSING_BREAK_MESSAGE, "");
        assert!(run(vec![shift(11, 0, 0)], &punch, none).is_empty());
    }

    #[test]
    fn each_request_carries_the_extra_data_the_clock_hands_back() {
        let punch = log(UFTCPunchType::Out, 6);
        let mut params = msgs();
        params.set(NO_BREAK_VIOLATION_MESSAGE, "none taken");
        params.set(BREAK_TIME_VIOLATION_MESSAGE, "too short");
        let results = run(vec![shift(6, 29, 0)], &punch, params);
        let extra = results[0].extra_data();
        assert_eq!(
            extra["inPunch"],
            ExtraDataValue::DateTime(Some(punch_in_time()))
        );
        assert_eq!(
            extra["noBreakViolationMsg"],
            ExtraDataValue::Text("none taken".into())
        );
        assert_eq!(
            extra["breakTimeViolationMsg"],
            ExtraDataValue::Text("too short".into())
        );
        assert_eq!(extra["minBreakLength"], ExtraDataValue::Number(0.5));
        assert_eq!(extra.len(), 4);
    }

    /// The break used for the first test cannot satisfy the second: a shift of
    /// 11 hours with one good early break has none left for the second limit.
    #[test]
    fn the_break_found_for_the_first_test_is_not_counted_again_for_the_second() {
        // Breaks: 30 min from the start, and a 1-minute one (filtered as too short).
        let punch = log(UFTCPunchType::Out, 11);
        let results = run(vec![shift(11, 30, 1)], &punch, msgs());
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].message(), "some message");
    }

    #[test]
    fn a_break_shorter_than_the_minimum_does_not_count() {
        let punch = log(UFTCPunchType::Out, 6);
        // 29 minutes against the 0.5 hour minimum.
        assert_eq!(run(vec![shift(6, 29, 0)], &punch, msgs()).len(), 1);
        // 30 minutes meets it.
        assert!(run(vec![shift(6, 30, 0)], &punch, msgs()).is_empty());
    }

    #[test]
    fn offline_items_are_not_available() {
        assert_eq!(
            MissingMealBreakRule.offline_post_punch_rule_items(&item(msgs()), UFTCPunchType::In),
            None
        );
    }
}
