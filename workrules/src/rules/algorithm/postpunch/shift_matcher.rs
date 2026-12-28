//! Port of `PostPunchShiftMatcher`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/PostPunchShiftMatcher.java`.
//!
//! Finds the shift on a time card that a just-recorded punch belongs to: the
//! **first** shift, in card order, on the punch's job that has a punch of the same
//! type at **exactly** the same minute. The match is on the punch's recorded
//! `punchTime` — not the adjusted or rounded time — and the clock's punch time is
//! first cut to the minute (seconds and milliseconds dropped), since the card's
//! punches are stored to the minute.
//!
//! Three flavours differ only in what they do about a shift with persisted errors:
//! [`find_matching_shift_for_punch`] skips it, [`find_any_matching_shift_for_punch`]
//! accepts it, and [`find_matching_shift_for_punch_checking`] skips it only if told to.
//!
//! A punch whose clock type has no server-side counterpart matches nothing (Java's
//! `fromCode` would throw; the two enums have the same fifteen constants).

use ids::LaborStructureId;
use crate::common::enums::punch_type::PunchType;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::punch_log::PunchLog;
use crate::entity::time_card::TimeCard;
use joda_rs::LocalDateTime;

/// The punch time cut to the minute.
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

fn shift_has_punch(shift: &EmployeeShift, kind: PunchType, time: LocalDateTime) -> bool {
    shift
        .punches()
        .iter()
        .any(|p| p.punch_type() == kind && p.punch_time() == Some(time))
}

fn find<'a>(
    time_card: &'a dyn TimeCard,
    punch_log: &PunchLog,
    skip_shift: impl Fn(&EmployeeShift) -> bool,
) -> Option<&'a EmployeeShift> {
    let time = to_the_minute(punch_log.punch_date_time());
    let kind = PunchType::from_code(punch_log.punch_type().code())?;
    let job_id = punch_log
        .labor_structure_id()
        .map(LaborStructureId::as_job_id)?;
    time_card.shifts().iter().find(|shift| {
        !skip_shift(shift) && shift.job_id() == job_id && shift_has_punch(shift, kind, time)
    })
}

/// `findMatchingShiftForPunch(timeCard, punchLogDTO)`: error-free shifts only.
pub fn find_matching_shift_for_punch<'a>(
    time_card: &'a dyn TimeCard,
    punch_log: &PunchLog,
) -> Option<&'a EmployeeShift> {
    find(time_card, punch_log, |shift| shift.has_errors())
}

/// `findAnyMatchingShiftForPunch(timeCard, punchLogDTO)`: shifts with errors too.
pub fn find_any_matching_shift_for_punch<'a>(
    time_card: &'a dyn TimeCard,
    punch_log: &PunchLog,
) -> Option<&'a EmployeeShift> {
    find(time_card, punch_log, |_| false)
}

/// `findMatchingShiftForPunch(timeCard, punchLogDTO, checkForShiftErrors)`: shifts
/// with errors are skipped only when `check_for_shift_errors` is set.
pub fn find_matching_shift_for_punch_checking<'a>(
    time_card: &'a dyn TimeCard,
    punch_log: &PunchLog,
    check_for_shift_errors: bool,
) -> Option<&'a EmployeeShift> {
    find(time_card, punch_log, |shift| {
        check_for_shift_errors && shift.has_errors()
    })
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeShiftId, EmployeeShiftPunchId, JobId};
    use super::*;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::common::enums::uftc_punch_type::UFTCPunchType;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::time_card::TimeCardData;
    use joda_rs::LocalDate;

    const PUNCH_JOB: JobId = JobId::from_u128(1);
    const OTHER_JOB: JobId = JobId::from_u128(2);

    fn ref_date() -> LocalDateTime {
        LocalDate::of(2015, 2, 13).at_start_of_day()
    }

    fn shift(
        id: EmployeeShiftId,
        job: JobId,
        date: LocalDateTime,
        minutes_offset: i64,
        errors: bool,
    ) -> EmployeeShift {
        let start = date.plus_minutes(minutes_offset);
        let punch = |id, kind, time: LocalDateTime| {
            EmployeeShiftPunch::new(id, kind, PunchSource::Clock, time).with_times(
                Some(time),
                Some(time.plus_minutes(5)),
                Some(time.plus_minutes(5)),
            )
        };
        let s = EmployeeShift::test(
            id,
            EmployeeId::from_u128(1),
            job,
            date.to_local_date(),
            ShiftType::Actual,
            vec![
                punch(EmployeeShiftPunchId::from_u128(1), PunchType::In, start),
                punch(EmployeeShiftPunchId::from_u128(2), PunchType::Break, start.plus_hours(4)),
                punch(EmployeeShiftPunchId::from_u128(3), PunchType::Back, start.plus_hours(5)),
                punch(EmployeeShiftPunchId::from_u128(4), PunchType::Out, start.plus_hours(8)),
            ],
        );
        if errors {
            s.with_errors(vec![ShiftErrorType::MissingOut])
        } else {
            s
        }
    }

    /// The Groovy spec's shift table, in its order (`otherJob` first).
    fn card() -> TimeCardData {
        let r = ref_date();
        TimeCardData::new().with_shifts(vec![
            shift(EmployeeShiftId::from_u128(6), OTHER_JOB, r, 0, false),
            shift(EmployeeShiftId::from_u128(1), PUNCH_JOB, r, 0, false),
            shift(EmployeeShiftId::from_u128(2), PUNCH_JOB, r.plus_days(1), 30, false),
            shift(EmployeeShiftId::from_u128(3), PUNCH_JOB, r.plus_days(2), 90, false),
            shift(EmployeeShiftId::from_u128(4), PUNCH_JOB, r.plus_days(3), 150, false),
            shift(EmployeeShiftId::from_u128(5), PUNCH_JOB, r.plus_days(4), 210, false),
            shift(EmployeeShiftId::from_u128(7), PUNCH_JOB, r.plus_days(5), 0, true),
        ])
    }
    fn log(kind: UFTCPunchType, job: LaborStructureId, time: LocalDateTime) -> PunchLog {
        PunchLog::new(time, kind).with_labor_structure_id(job)
    }
    fn id_of(s: Option<&EmployeeShift>) -> Option<EmployeeShiftId> {
        s.map(|s| s.id())
    }

    /// The nine rows shared by the first two Groovy tables (`expected` is the shift id).
    fn shared_rows() -> Vec<(PunchLog, Option<EmployeeShiftId>)> {
        let r = ref_date();
        vec![
            (log(UFTCPunchType::Out, PUNCH_JOB.into(), r.plus_hours(8)), Some(EmployeeShiftId::from_u128(1))),
            (log(UFTCPunchType::Out, PUNCH_JOB.into(), r.plus_hours(8)), Some(EmployeeShiftId::from_u128(1))),
            (
                log(
                    UFTCPunchType::Out,
                    PUNCH_JOB.into(),
                    r.plus_hours(8).plus_minutes(1),
                ),
                None,
            ),
            (log(UFTCPunchType::Out, OTHER_JOB.into(), r.plus_hours(8)), Some(EmployeeShiftId::from_u128(6))),
            (
                log(UFTCPunchType::Out, OTHER_JOB.into(), r.plus_days(5).plus_hours(8)),
                None,
            ),
            (
                log(
                    UFTCPunchType::In,
                    PUNCH_JOB.into(),
                    r.plus_days(1).plus_minutes(30),
                ),
                Some(EmployeeShiftId::from_u128(2)),
            ),
            (
                log(
                    UFTCPunchType::Break,
                    PUNCH_JOB.into(),
                    r.plus_days(2).plus_hours(4).plus_minutes(90),
                ),
                Some(EmployeeShiftId::from_u128(3)),
            ),
            (
                log(
                    UFTCPunchType::Back,
                    PUNCH_JOB.into(),
                    r.plus_days(3).plus_hours(5).plus_minutes(150),
                ),
                Some(EmployeeShiftId::from_u128(4)),
            ),
            (log(UFTCPunchType::In, PUNCH_JOB.into(), r.plus_days(4)), None),
        ]
    }

    // ---- java_parity_tests: PostPunchShiftMatcherTest.groovy ----

    #[test]
    fn should_match_if_punch_type_job_and_punch_time_match_and_shift_has_no_errors() {
        let c = card();
        for (punch, expected) in shared_rows() {
            assert_eq!(
                id_of(find_matching_shift_for_punch(&c, &punch)),
                expected,
                "{punch:?}"
            );
        }
    }

    #[test]
    fn should_match_a_shift_with_errors_when_the_shift_error_check_flag_is_false() {
        let c = card();
        for (punch, expected) in shared_rows() {
            assert_eq!(
                id_of(find_matching_shift_for_punch_checking(&c, &punch, false)),
                expected,
                "{punch:?}"
            );
        }
        let errored = log(
            UFTCPunchType::Back,
            PUNCH_JOB.into(),
            ref_date().plus_days(5).plus_hours(5),
        );
        assert_eq!(
            id_of(find_matching_shift_for_punch_checking(&c, &errored, false)),
            Some(EmployeeShiftId::from_u128(7))
        );
        // ... and not when the flag is true, nor in the default flavour.
        assert_eq!(
            id_of(find_matching_shift_for_punch_checking(&c, &errored, true)),
            None
        );
        assert_eq!(id_of(find_matching_shift_for_punch(&c, &errored)), None);
    }

    // ---- behaviour from the Java ----

    #[test]
    fn the_any_flavour_accepts_a_shift_with_errors() {
        let c = card();
        let errored = log(
            UFTCPunchType::Back,
            PUNCH_JOB.into(),
            ref_date().plus_days(5).plus_hours(5),
        );
        assert_eq!(
            id_of(find_any_matching_shift_for_punch(&c, &errored)),
            Some(EmployeeShiftId::from_u128(7))
        );
    }

    #[test]
    fn the_clocks_seconds_are_dropped_before_comparing() {
        let c = card();
        let with_seconds = LocalDateTime::of(2015, 2, 13, 8, 0, 42);
        assert_eq!(
            id_of(find_matching_shift_for_punch(
                &c,
                &log(UFTCPunchType::Out, PUNCH_JOB.into(), with_seconds)
            )),
            Some(EmployeeShiftId::from_u128(1))
        );
    }

    #[test]
    fn the_match_is_on_the_recorded_time_not_the_adjusted_or_rounded_one() {
        // Each punch's adjusted/rounded time is 5 minutes later than its punch time.
        let c = card();
        let on_adjusted = log(
            UFTCPunchType::Out,
            PUNCH_JOB.into(),
            ref_date().plus_hours(8).plus_minutes(5),
        );
        assert_eq!(id_of(find_matching_shift_for_punch(&c, &on_adjusted)), None);
    }

    #[test]
    fn the_first_matching_shift_in_card_order_wins() {
        let r = ref_date();
        let c = TimeCardData::new().with_shifts(vec![
            shift(EmployeeShiftId::from_u128(10), PUNCH_JOB, r, 0, false),
            shift(EmployeeShiftId::from_u128(11), PUNCH_JOB, r, 0, false),
        ]);
        let punch = log(UFTCPunchType::In, PUNCH_JOB.into(), r);
        assert_eq!(id_of(find_matching_shift_for_punch(&c, &punch)), Some(EmployeeShiftId::from_u128(10)));
    }
}
