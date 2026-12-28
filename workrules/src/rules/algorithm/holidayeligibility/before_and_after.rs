//! `BeforeAndAfterWorkedChecker`: did the employee work the shifts around a
//! holiday that they were scheduled to?
//!
//! With `workPriorSchedule`, the last scheduled shift before the holiday must have
//! been worked (or at least a worked shift must be no earlier than it). With
//! `workFollowingSchedule`, the same for the shifts after the holiday, up to
//! yesterday at the property — later days have not happened yet and are not held
//! against the employee.

use super::config::{WORK_FOLLOWING_SCHEDULE, WORK_PRIOR_SCHEDULE};
use crate::common::enums::shift_type::ShiftType;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::ports::CurrentDateTimePort;
use joda_rs::LocalDate;

/// `hasWorked(holidayDate, dataSet, params)`.
pub fn has_worked(
    holiday_date: LocalDate,
    dataset: &dyn TimeCard,
    params: &RuleParams,
    clock: &dyn CurrentDateTimePort,
) -> bool {
    let prior = params.bool_at(WORK_PRIOR_SCHEDULE);
    let following = params.bool_at(WORK_FOLLOWING_SCHEDULE);
    (!prior || has_worked_prior(holiday_date, dataset))
        && (!following || has_worked_following(holiday_date, dataset, clock))
}

fn has_worked_prior(holiday_date: LocalDate, dataset: &dyn TimeCard) -> bool {
    let before = |date: LocalDate| date.is_before(holiday_date);
    let worked = find_closest_shift(dataset.shifts(), holiday_date, before);
    let scheduled = find_closest_shift(dataset.schedules(), holiday_date, before);
    match (worked, scheduled) {
        (None, scheduled) => scheduled.is_none(),
        (Some(_), None) => true,
        (Some(worked), Some(scheduled)) => {
            worked.shift_date().is_on_or_after(scheduled.shift_date())
        }
    }
}

fn has_worked_following(
    holiday_date: LocalDate,
    dataset: &dyn TimeCard,
    clock: &dyn CurrentDateTimePort,
) -> bool {
    let last_actual = clock
        .current_date_time_for_current_property()
        .to_local_date()
        .minus_days(1);
    if last_actual.is_on_or_before(holiday_date) {
        return true;
    }
    let between =
        |date: LocalDate| date.is_after(holiday_date) && date.is_on_or_before(last_actual);
    match find_closest_shift(dataset.schedules(), holiday_date, between) {
        None => true,
        Some(scheduled) => find_closest_shift(dataset.shifts(), holiday_date, between)
            .is_some_and(|worked| worked.shift_date().is_on_or_before(scheduled.shift_date())),
    }
}

/// `findClosestShift`: among shifts whose date passes `predicate` (and which are
/// schedules or error-free), the one nearest the holiday; the first wins a tie.
fn find_closest_shift(
    shifts: &[EmployeeShift],
    holiday_date: LocalDate,
    predicate: impl Fn(LocalDate) -> bool,
) -> Option<&EmployeeShift> {
    let mut closest: Option<(&EmployeeShift, i32)> = None;
    for shift in shifts {
        let applies = shift.shift_type() == ShiftType::Schedule || !shift.has_errors();
        if !applies || !predicate(shift.shift_date()) {
            continue;
        }
        let distance = crate::common::dates::days_between(shift.shift_date(), holiday_date).abs();
        if closest.is_none_or(|(_, best)| distance < best) {
            closest = Some((shift, distance));
        }
    }
    closest.map(|(shift, _)| shift)
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeShiftId, JobId};
    use super::*;
    use crate::entity::time_card::TimeCardData;
    use joda_rs::LocalDateTime;

    struct Now(LocalDate);
    impl CurrentDateTimePort for Now {
        fn current_date_time_for_current_property(&self) -> LocalDateTime {
            self.0.at_start_of_day()
        }
    }

    fn day(n: i32) -> LocalDate {
        LocalDate::of(2024, 5, n)
    }
    fn shift(date: LocalDate, kind: ShiftType) -> EmployeeShift {
        EmployeeShift::test(EmployeeShiftId::from_u128(1), EmployeeId::from_u128(7), JobId::from_u128(1), date, kind, Vec::new())
    }
    fn params(prior: bool, following: bool) -> RuleParams {
        let mut p = RuleParams::new();
        p.set(WORK_PRIOR_SCHEDULE, prior.to_string());
        p.set(WORK_FOLLOWING_SCHEDULE, following.to_string());
        p
    }
    fn card(worked: Vec<EmployeeShift>, scheduled: Vec<EmployeeShift>) -> TimeCardData {
        TimeCardData::new()
            .with_shifts(worked)
            .with_schedules(scheduled)
    }

    #[test]
    fn neither_flag_always_passes() {
        let tc = card(vec![], vec![shift(day(9), ShiftType::Schedule)]);
        assert!(has_worked(
            day(10),
            &tc,
            &params(false, false),
            &Now(day(20))
        ));
    }

    #[test]
    fn prior_needs_a_worked_shift_at_least_as_recent_as_the_scheduled_one() {
        let sched = vec![shift(day(9), ShiftType::Schedule)];
        let now = Now(day(20));
        assert!(!has_worked(
            day(10),
            &card(vec![], sched.clone()),
            &params(true, false),
            &now
        ));
        assert!(has_worked(
            day(10),
            &card(vec![shift(day(9), ShiftType::Actual)], sched.clone()),
            &params(true, false),
            &now
        ));
        assert!(!has_worked(
            day(10),
            &card(vec![shift(day(8), ShiftType::Actual)], sched),
            &params(true, false),
            &now
        ));
        // Nothing scheduled and nothing worked: nothing was missed.
        assert!(has_worked(
            day(10),
            &card(vec![], vec![]),
            &params(true, false),
            &now
        ));
        // Worked but never scheduled.
        assert!(has_worked(
            day(10),
            &card(vec![shift(day(9), ShiftType::Actual)], vec![]),
            &params(true, false),
            &now
        ));
    }

    #[test]
    fn following_ignores_days_that_have_not_happened_yet() {
        let sched = vec![shift(day(12), ShiftType::Schedule)];
        // Yesterday is the 11th: the 12th is still ahead, so it cannot be missed.
        assert!(has_worked(
            day(10),
            &card(vec![], sched.clone()),
            &params(false, true),
            &Now(day(12))
        ));
        // Now the 13th: the 12th was due and nothing was worked.
        assert!(!has_worked(
            day(10),
            &card(vec![], sched.clone()),
            &params(false, true),
            &Now(day(13))
        ));
        assert!(has_worked(
            day(10),
            &card(vec![shift(day(12), ShiftType::Actual)], sched),
            &params(false, true),
            &Now(day(13))
        ));
        // Holiday itself is yesterday or later: always passes.
        assert!(has_worked(
            day(10),
            &card(vec![], vec![]),
            &params(false, true),
            &Now(day(11))
        ));
    }

    #[test]
    fn the_nearest_shift_is_chosen_and_the_first_wins_a_tie() {
        let shifts = vec![
            shift(day(5), ShiftType::Actual),
            shift(day(8), ShiftType::Actual),
            shift(day(12), ShiftType::Actual),
            shift(day(8), ShiftType::Actual),
        ];
        let closest = find_closest_shift(&shifts, day(10), |d| d.is_before(day(10))).unwrap();
        assert!(std::ptr::eq(closest, &shifts[1]));
    }
}
