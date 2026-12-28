//! Port of `ApproveByScheduleRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/ApproveByScheduleRuleImpl.java`.
//!
//! Shift stage. Auto-approves a worked shift that matches a schedule, stamping the
//! shift with the signed-in user and the user-local time.
//!
//! **Skipped outright** if the shift has errors, is flagged as overlapping, is
//! already approved, or lacks a start or end ("adjustment only"); if
//! `approveOT` is off and the shift has premium (overtime / double-time) hours; if
//! any punch is `MANUAL`; or if it has no IN or no OUT punch (the **last** of each
//! is used).
//!
//! **Matching.** The shift's IN and OUT times (adjusted time with `actualPunchTime`,
//! else rounded time) each get a window — IN ± the start graces, OUT ± the end
//! graces. The graces are applied *crosswise* to their names: the window opens
//! `gracePostSchedStart` minutes **before** the punch and closes `gracePreSchedStart`
//! minutes **after** it (the names read from the schedule's point of view). A
//! schedule matches if its start is in the IN window and its end is in the OUT
//! window (both bounds inclusive) and, with `matchJob`, it is for the same job.
//!
//! **Length.** Minutes are `round(net hours × 60, 2)`. The shift is approved by the
//! **first** matching schedule whose length it fits: at least
//! `scheduled − minLengthUnder` and at most `scheduled + maxLengthOver`.
//!
//! No rule-set name is needed and no earning is written.

use super::PostCalcRule;
use super::config::{
    APPROVE_ACTUAL_PUNCH_PROP, APPROVE_OT, ApproveByScheduleRuleConfig, GRACE_POST_END_PROP,
    GRACE_POST_START_PROP, GRACE_PRE_END_PROP, GRACE_PRE_START_PROP, MATCH_JOB, MAX_LENGTH_OVER,
    MIN_LENGTH_UNDER,
};
use crate::common::enums::punch_source::PunchSource;
use crate::common::enums::punch_type::PunchType;
use crate::common::numbers::round_to;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::ports::CurrentUserPort;
use crate::rules::rule_config::RuleConfig;
use date_range_rs::datetimerange::date_time_range::DateTimeRange;

/// `ApproveByScheduleRuleImpl`.
pub struct ApproveByScheduleRule<U: CurrentUserPort> {
    user: U,
}

impl<U: CurrentUserPort> ApproveByScheduleRule<U> {
    /// Build the rule over the signed-in user / client clock.
    pub fn new(user: U) -> Self {
        Self { user }
    }
}

impl<U: CurrentUserPort> PostCalcRule for ApproveByScheduleRule<U> {
    fn execute_shift(
        &self,
        shift: &mut EmployeeShift,
        time_card: &mut dyn TimeCard,
        rule_item: &RuleItem,
        _rule_set_name: &str,
    ) {
        if shift.has_errors()
            || shift.is_overlap()
            || shift.mgr_approved_dt().is_some()
            || !shift.has_both_times()
        {
            return;
        }
        // Java parses the raw parameters and throws if one is missing; the
        // defaults fill the gap here (divergence 140).
        let params = rule_item
            .params()
            .fixed(&ApproveByScheduleRuleConfig.default_values());
        let grace_pre_start = i64::from(params.int_at(GRACE_PRE_START_PROP));
        let grace_post_start = i64::from(params.int_at(GRACE_POST_START_PROP));
        let grace_pre_end = i64::from(params.int_at(GRACE_PRE_END_PROP));
        let grace_post_end = i64::from(params.int_at(GRACE_POST_END_PROP));
        let max_over = f64::from(params.int_at(MAX_LENGTH_OVER));
        let min_under = f64::from(params.int_at(MIN_LENGTH_UNDER));
        let use_actual = params.bool_at(APPROVE_ACTUAL_PUNCH_PROP);
        let match_job = params.bool_at(MATCH_JOB);

        if !params.bool_at(APPROVE_OT) && time_card.shift_has_premium_hours(shift) {
            return;
        }

        let mut in_punch = None;
        let mut out_punch = None;
        for punch in shift.punches() {
            if punch.source() == PunchSource::Manual {
                return;
            }
            match punch.punch_type() {
                PunchType::In => in_punch = Some(punch),
                PunchType::Out => out_punch = Some(punch),
                _ => {}
            }
        }
        let (Some(in_punch), Some(out_punch)) = (in_punch, out_punch) else {
            return;
        };
        let time_of = |punch: &crate::entity::employee_shift_punch::EmployeeShiftPunch| {
            if use_actual {
                punch.adj_time()
            } else {
                punch.rounded_time()
            }
        };
        let (Some(in_time), Some(out_time)) = (time_of(in_punch), time_of(out_punch)) else {
            return;
        };

        let start_window = DateTimeRange::of(
            in_time.minus_minutes(grace_post_start),
            in_time.plus_minutes(grace_pre_start),
        );
        let end_window = DateTimeRange::of(
            out_time.minus_minutes(grace_post_end),
            out_time.plus_minutes(grace_pre_end),
        );

        let shift_minutes = round_to(shift.net_hours() * 60.0, 2);
        let approved = time_card.schedules().iter().any(|schedule| {
            let (Some(start), Some(end)) = (schedule.start_date_time(), schedule.end_date_time())
            else {
                return false;
            };
            if !start_window.contains(start) || !end_window.contains(end) {
                return false;
            }
            if match_job && shift.job_id() != schedule.job_id() {
                return false;
            }
            let scheduled = round_to(schedule.net_hours() * 60.0, 2);
            shift_minutes >= round_to(scheduled - min_under, 2)
                && shift_minutes <= round_to(scheduled + max_over, 2)
        });
        if approved {
            shift.approve(
                self.user.watson_user_id(),
                self.user.client_local_date_time(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeShiftId, EmployeeShiftPunchId, JobId, PropertyId, RuleItemId, RuleSetId, UserId};
    use super::*;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::hours_distribution::HoursDistribution;
    use crate::entity::hours_distribution_type::HoursDistributionType;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::{LocalDate, LocalDateTime};

    const USER: UserId = UserId::from_u128(1);
    fn day() -> LocalDate {
        LocalDate::of(2014, 5, 6)
    }
    fn hours_between(start: LocalDateTime, end: LocalDateTime) -> f64 {
        crate::common::dates::duration_in_fractional_hours(start, end)
    }
    fn at(h: i32, m: i32) -> LocalDateTime {
        LocalDateTime::of(2014, 5, 6, h, m, 0)
    }
    struct User;
    impl CurrentUserPort for User {
        fn watson_user_id(&self) -> UserId {
            USER
        }
        fn client_local_date_time(&self) -> LocalDateTime {
            LocalDateTime::of(2014, 5, 7, 12, 0, 0)
        }
    }
    fn punch(
        id: EmployeeShiftPunchId,
        kind: PunchType,
        source: PunchSource,
        when: LocalDateTime,
    ) -> EmployeeShiftPunch {
        EmployeeShiftPunch::new(id, kind, source, when)
    }
    /// A worked shift 09:00-16:00 (7h) on job 5 with AUTO punches.
    fn worked(start: LocalDateTime, end: LocalDateTime) -> EmployeeShift {
        EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            day(),
            ShiftType::Actual,
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, PunchSource::Auto, start),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Out, PunchSource::Auto, end),
            ],
        )
        .with_times(Some(start), Some(end))
        .with_net_hours(hours_between(start, end))
    }
    fn schedule(start: LocalDateTime, end: LocalDateTime, job: JobId) -> EmployeeShift {
        EmployeeShift::test(EmployeeShiftId::from_u128(2), EmployeeId::from_u128(1), job, day(), ShiftType::Schedule, vec![])
            .with_times(Some(start), Some(end))
            .with_net_hours(hours_between(start, end))
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p = rule_params! {
            GRACE_PRE_START_PROP => "0", GRACE_POST_START_PROP => "0", GRACE_PRE_END_PROP => "0",
            GRACE_POST_END_PROP => "0", MAX_LENGTH_OVER => "0", MIN_LENGTH_UNDER => "0",
            APPROVE_ACTUAL_PUNCH_PROP => "true", APPROVE_OT => "false", MATCH_JOB => "false"
        };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(1), RuleSetId::from_u128(1), "abs", RuleClass::ApproveBySchedPcr, p)
    }
    fn run(
        mut shift: EmployeeShift,
        schedules: Vec<EmployeeShift>,
        extra: &[(&str, &str)],
    ) -> EmployeeShift {
        let mut card = TimeCardData::new()
            .with_shifts(vec![shift.clone()])
            .with_schedules(schedules)
            .with_hours_distribution_types(HoursDistributionType::system_generated());
        ApproveByScheduleRule::new(User).execute_shift(&mut shift, &mut card, &item(extra), "RS");
        shift
    }
    fn exact() -> (EmployeeShift, Vec<EmployeeShift>) {
        (
            worked(at(9, 0), at(16, 0)),
            vec![schedule(at(9, 0), at(16, 0), JobId::from_u128(5))],
        )
    }

    // ---- java_parity_tests: ApproveByScheduleRuleImplTest.groovy ----

    #[test]
    fn approve_a_single_shift_with_no_punch_grace_periods() {
        let (s, sched) = exact();
        let out = run(s, sched, &[]);
        assert_eq!(out.mgr_approved_by(), Some(USER));
        assert!(out.mgr_approved_dt().is_some());
    }

    #[test]
    fn a_shift_with_ot_is_approved_only_if_the_flag_is_set() {
        for (flag, expected) in [("false", None), ("true", Some(USER))] {
            let (s, sched) = exact();
            let s = s.with_hours_distributions(vec![HoursDistribution::new(
                PropertyId::from_u128(1),
                day(),
                Some(HoursDistributionType::OVERTIME_ID),
                5.0,
                0.0,
            )]);
            assert_eq!(
                run(s, sched, &[(APPROVE_OT, flag)]).mgr_approved_by(),
                expected,
                "approveOT={flag}"
            );
        }
    }

    // ---- behaviour from the Java ----

    #[test]
    fn errors_overlap_and_missing_times_skip_the_rule() {
        let skipped = |s: EmployeeShift| {
            let (_, sched) = exact();
            run(s, sched, &[]).mgr_approved_by().is_none()
        };
        let (base, _) = exact();
        assert!(skipped(
            base.clone().with_errors(vec![ShiftErrorType::MissingOut])
        ));
        assert!(skipped(base.clone().with_overlap(true)));
        assert!(skipped(base.with_times(Some(at(9, 0)), None)));
    }

    #[test]
    fn already_approved_shifts_keep_their_original_approver() {
        let (s, sched) = exact();
        let out = run(s.with_mgr_approval(UserId::from_u128(9), at(1, 0)), sched, &[]);
        assert_eq!(out.mgr_approved_by(), Some(UserId::from_u128(9)));
    }

    #[test]
    fn any_manual_punch_blocks_approval_and_both_in_and_out_are_required() {
        let start = at(9, 0);
        let end = at(16, 0);
        let manual = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            day(),
            ShiftType::Actual,
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, PunchSource::Manual, start),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Out, PunchSource::Auto, end),
            ],
        )
        .with_times(Some(start), Some(end))
        .with_net_hours(7.0);
        assert!(
            run(manual, vec![schedule(start, end, JobId::from_u128(5))], &[])
                .mgr_approved_by()
                .is_none()
        );
        let no_out = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(5),
            day(),
            ShiftType::Actual,
            vec![punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, PunchSource::Auto, start)],
        )
        .with_times(Some(start), Some(end))
        .with_net_hours(7.0);
        assert!(
            run(no_out, vec![schedule(start, end, JobId::from_u128(5))], &[])
                .mgr_approved_by()
                .is_none()
        );
    }

    #[test]
    fn graces_widen_the_start_and_end_windows_crosswise() {
        // Schedule starts 10 minutes before the punch: needs gracePostSchedStart (window opens before the punch).
        let s = worked(at(9, 0), at(16, 0));
        let early = vec![schedule(at(8, 50), at(16, 0), JobId::from_u128(5))];
        // Net hours differ (7h10 vs 7h) so allow the length through maxLengthOver / minLengthUnder.
        let loose = |extra: &[(&str, &str)]| {
            let mut v = vec![(MAX_LENGTH_OVER, "30"), (MIN_LENGTH_UNDER, "30")];
            v.extend_from_slice(extra);
            run(s.clone(), early.clone(), &v).mgr_approved_by()
        };
        assert_eq!(
            loose(&[]),
            None,
            "no grace: the schedule start is outside the window"
        );
        assert_eq!(
            loose(&[(GRACE_PRE_START_PROP, "10")]),
            None,
            "the PRE grace looks after the punch"
        );
        assert_eq!(
            loose(&[(GRACE_POST_START_PROP, "10")]),
            Some(USER),
            "the POST grace looks before it"
        );
        // The same crosswise rule on the end: schedule ends 10 minutes after the OUT punch.
        let late = vec![schedule(at(9, 0), at(16, 10), JobId::from_u128(5))];
        let on_end = |k: &str| {
            run(
                s.clone(),
                late.clone(),
                &[(MAX_LENGTH_OVER, "30"), (MIN_LENGTH_UNDER, "30"), (k, "10")],
            )
            .mgr_approved_by()
        };
        assert_eq!(on_end(GRACE_PRE_END_PROP), Some(USER));
        assert_eq!(on_end(GRACE_POST_END_PROP), None);
    }

    #[test]
    fn window_bounds_are_inclusive() {
        let s = worked(at(9, 0), at(16, 0));
        let sched = vec![schedule(at(9, 10), at(16, 0), JobId::from_u128(5))];
        let extra = [(GRACE_PRE_START_PROP, "10"), (MAX_LENGTH_OVER, "10")];
        assert_eq!(run(s, sched, &extra).mgr_approved_by(), Some(USER));
    }

    #[test]
    fn length_must_fit_between_scheduled_minus_under_and_scheduled_plus_over() {
        let sched = || vec![schedule(at(9, 0), at(16, 0), JobId::from_u128(5))]; // 420 minutes
        let shift = |end_h, end_m| {
            // The same punches but a different stored net length.
            worked(at(9, 0), at(16, 0)).with_net_hours(f64::from(end_h) + f64::from(end_m) / 60.0)
        };
        // 6h50 = 410 min: under by 10.
        assert_eq!(
            run(shift(6, 50), sched(), &[(MIN_LENGTH_UNDER, "9")]).mgr_approved_by(),
            None
        );
        assert_eq!(
            run(shift(6, 50), sched(), &[(MIN_LENGTH_UNDER, "10")]).mgr_approved_by(),
            Some(USER)
        );
        // 7h10 = 430 min: over by 10.
        assert_eq!(
            run(shift(7, 10), sched(), &[(MAX_LENGTH_OVER, "9")]).mgr_approved_by(),
            None
        );
        assert_eq!(
            run(shift(7, 10), sched(), &[(MAX_LENGTH_OVER, "10")]).mgr_approved_by(),
            Some(USER)
        );
    }

    #[test]
    fn match_job_requires_the_same_job_and_the_first_fitting_schedule_wins() {
        let s = worked(at(9, 0), at(16, 0));
        let other_job = vec![schedule(at(9, 0), at(16, 0), JobId::from_u128(6))];
        assert_eq!(
            run(s.clone(), other_job.clone(), &[(MATCH_JOB, "true")]).mgr_approved_by(),
            None
        );
        assert_eq!(
            run(s.clone(), other_job, &[(MATCH_JOB, "false")]).mgr_approved_by(),
            Some(USER)
        );
        // A non-fitting schedule first, a fitting one second: still approved.
        let two = vec![
            schedule(at(9, 0), at(16, 0), JobId::from_u128(6)),
            schedule(at(9, 0), at(16, 0), JobId::from_u128(5)),
        ];
        assert_eq!(
            run(s, two, &[(MATCH_JOB, "true")]).mgr_approved_by(),
            Some(USER)
        );
    }

    #[test]
    fn rounded_punch_times_are_used_unless_actual_is_set() {
        let start = at(9, 0);
        let end = at(16, 0);
        let mut in_p = punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, PunchSource::Auto, at(9, 20));
        in_p.set_rounded_time(Some(start));
        let mut out_p = punch(EmployeeShiftPunchId::from_u128(2), PunchType::Out, PunchSource::Auto, end);
        out_p.set_rounded_time(Some(end));
        let s = EmployeeShift::test(EmployeeShiftId::from_u128(1), EmployeeId::from_u128(1), JobId::from_u128(5), day(), ShiftType::Actual, vec![in_p, out_p])
            .with_times(Some(start), Some(end))
            .with_net_hours(7.0);
        let sched = vec![schedule(start, end, JobId::from_u128(5))];
        assert_eq!(
            run(
                s.clone(),
                sched.clone(),
                &[(APPROVE_ACTUAL_PUNCH_PROP, "true")]
            )
            .mgr_approved_by(),
            None
        );
        assert_eq!(
            run(s, sched, &[(APPROVE_ACTUAL_PUNCH_PROP, "false")]).mgr_approved_by(),
            Some(USER)
        );
    }

    #[test]
    fn the_approval_is_stamped_with_the_client_local_time() {
        let (s, sched) = exact();
        assert_eq!(
            run(s, sched, &[]).mgr_approved_dt(),
            Some(LocalDateTime::of(2014, 5, 7, 12, 0, 0))
        );
    }
}
