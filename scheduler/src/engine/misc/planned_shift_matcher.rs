//! Port of `com.unifocus.watson.server.scheduler.engine.misc.PlannedShiftMatcher`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/misc/
//! PlannedShiftMatcher.java`. A unit struct, not a struct with an `EmployeeAssignmentChecker`
//! field — `EmployeeLaborStructureChecker::can_employee_work_labor_structure` is already a plain
//! associated function (no `&self`), same as `PlannedShiftCreator`'s own `workable_labor_structure`
//! helper reuses it.
//!
//! `times_match` needs no custom equality work: `date_range_rs::DateTimeRange` already implements
//! real value `PartialEq` (start/end field comparison), so `==` matches Java's
//! `DateTimeRange.equals()` exactly.

use ids::LaborStructureId;
use crate::engine::model::job_data::JobData;
use crate::engine::model::regular_schedule::RegularSchedule;
use crate::engine::process::checkers::employee_labor_structure_checker::EmployeeLaborStructureChecker;
use crate::entity::employee::Employee;
use crate::entity::planned_shift::PlannedShift;
use joda_rs::LocalDate;

/// `PlannedShiftMatcher`.
pub struct PlannedShiftMatcher;

impl PlannedShiftMatcher {
    /// `findMatchingPlannedShift(RegularSchedule, LocalDate, JobData)`.
    pub fn find_matching_planned_shift(
        &self,
        regular_schedule: &RegularSchedule,
        employee: &Employee,
        shift_date: LocalDate,
        job_data: &JobData,
    ) -> Option<PlannedShift> {
        let regular_schedule_labor_structure_id =
            Self::regular_schedule_labor_structure(regular_schedule, employee);

        for planned_shift in job_data.planned_shifts_for_date(shift_date) {
            if let Some(regular_schedule_labor_structure_id) = regular_schedule_labor_structure_id {
                if Self::labor_structures_match(regular_schedule_labor_structure_id, &planned_shift)
                    && Self::times_match(regular_schedule, &planned_shift, shift_date)
                {
                    return Some(planned_shift);
                }
            } else if Self::employee_can_work_planned_labor_structure_and_times_match(
                regular_schedule,
                employee,
                &planned_shift,
                shift_date,
            ) {
                return Some(planned_shift);
            }
        }

        None
    }

    /// `getRegularScheduleAssignment(RegularSchedule)`.
    fn regular_schedule_labor_structure(
        regular_schedule: &RegularSchedule,
        employee: &Employee,
    ) -> Option<LaborStructureId> {
        let labor_structure_id = regular_schedule.labor_structure_id();

        if EmployeeLaborStructureChecker::can_employee_work_labor_structure(employee, labor_structure_id) {
            labor_structure_id
        } else {
            None
        }
    }

    fn employee_can_work_planned_labor_structure_and_times_match(
        regular_schedule: &RegularSchedule,
        employee: &Employee,
        planned_shift: &PlannedShift,
        shift_date: LocalDate,
    ) -> bool {
        EmployeeLaborStructureChecker::can_employee_work_labor_structure(
            employee,
            planned_shift.labor_structure_id(),
        ) && Self::times_match(regular_schedule, planned_shift, shift_date)
    }

    fn labor_structures_match(
        regular_schedule_labor_structure_id: LaborStructureId,
        planned_shift: &PlannedShift,
    ) -> bool {
        planned_shift.labor_structure_id() == Some(regular_schedule_labor_structure_id)
    }

    fn times_match(
        regular_schedule: &RegularSchedule,
        planned_shift: &PlannedShift,
        shift_date: LocalDate,
    ) -> bool {
        regular_schedule.date_time_range(shift_date) == planned_shift.to_date_time_range()
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, JobId, PlannedShiftId};
    use super::*;
    use crate::entity::employee_labor_structure::EmployeeLaborStructure;
    use crate::entity::employee_regular_period::EmployeeRegularPeriod;
    use crate::entity::employee_type::EmployeeType;
    use crate::entity::work_class::WorkClass;
    use joda_rs::{DayOfWeek, LocalDateTime, LocalTime};

    fn shift_date() -> LocalDate {
        LocalDate::of(2024, 1, 1)
    }

    fn employee(labor_structures: Vec<EmployeeLaborStructure>) -> Employee {
        Employee::new(
            EmployeeId::from_u128(1),
            "Employee 1",
            EmployeeType::Regular,
            None,
            WorkClass::new(40.0, true),
            None,
            None,
            LocalDate::of(2000, 1, 1),
            labor_structures,
            Vec::new(),
        )
    }

    fn regular_schedule(labor_structure_id: Option<LaborStructureId>) -> RegularSchedule {
        let period = EmployeeRegularPeriod::new(
            EmployeeId::from_u128(1),
            Some(JobId::from_u128(1)),
            labor_structure_id,
            DayOfWeek::Monday,
            LocalTime::of(9, 0, 0),
            LocalTime::of(17, 0, 0),
            8.0,
        );
        RegularSchedule::new(EmployeeId::from_u128(1), &period)
    }

    fn planned_shift(labor_structure_id: Option<LaborStructureId>) -> PlannedShift {
        PlannedShift::test(
            PlannedShiftId::from_u128(1),
            JobId::from_u128(1),
            shift_date(),
            LocalDateTime::of(2024, 1, 1, 9, 0, 0),
            8.0,
            None,
        )
        .with_end_date_time(LocalDateTime::of(2024, 1, 1, 17, 0, 0))
        .with_labor_structure_id(labor_structure_id)
    }

    #[test]
    fn matches_a_planned_shift_by_the_regular_schedules_own_workable_labor_structure_and_time_range() {
        let employee = employee(vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(10), 0, 0, true)]);
        let regular_schedule = regular_schedule(Some(LaborStructureId::from_u128(10)));
        let candidate = planned_shift(Some(LaborStructureId::from_u128(10)));

        let matched = PlannedShiftMatcher.find_matching_planned_shift(
            &regular_schedule,
            &employee,
            shift_date(),
            &job_data_with(candidate),
        );

        assert_eq!(matched, Some(candidate));
    }

    #[test]
    fn falls_back_to_the_planned_shifts_own_labor_structure_when_the_employee_cannot_work_the_regular_schedules_labor_structure()
     {
        // Employee has no standing on labor structure 10 at all, so `EmployeeAssignmentChecker`
        // rejects it — `getRegularScheduleAssignment` returns null, falling through to the
        // "does the employee already work the planned shift's own labor structure" branch.
        let employee = employee(vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(20), 0, 0, true)]);
        let regular_schedule = regular_schedule(Some(LaborStructureId::from_u128(10)));
        let candidate = planned_shift(Some(LaborStructureId::from_u128(20)));

        let matched = PlannedShiftMatcher.find_matching_planned_shift(
            &regular_schedule,
            &employee,
            shift_date(),
            &job_data_with(candidate),
        );

        assert_eq!(matched, Some(candidate));
    }

    #[test]
    fn no_match_when_time_ranges_differ_even_though_labor_structures_match() {
        let employee = employee(vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(10), 0, 0, true)]);
        let regular_schedule = regular_schedule(Some(LaborStructureId::from_u128(10)));
        let mismatched_time = PlannedShift::test(
            PlannedShiftId::from_u128(1),
            JobId::from_u128(1),
            shift_date(),
            LocalDateTime::of(2024, 1, 1, 10, 0, 0),
            7.0,
            None,
        )
        .with_end_date_time(LocalDateTime::of(2024, 1, 1, 17, 0, 0))
        .with_labor_structure_id(Some(LaborStructureId::from_u128(10)));

        let matched = PlannedShiftMatcher.find_matching_planned_shift(
            &regular_schedule,
            &employee,
            shift_date(),
            &job_data_with(mismatched_time),
        );

        assert_eq!(matched, None);
    }

    #[test]
    fn no_match_when_the_candidates_labor_structure_is_none() {
        let employee = employee(vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(10), 0, 0, true)]);
        let regular_schedule = regular_schedule(Some(LaborStructureId::from_u128(10)));
        let candidate = planned_shift(None);

        let matched = PlannedShiftMatcher.find_matching_planned_shift(
            &regular_schedule,
            &employee,
            shift_date(),
            &job_data_with(candidate),
        );

        assert_eq!(matched, None);
    }

    fn job_data_with(planned_shift: PlannedShift) -> JobData {
        let mut job_data = JobData::new(crate::entity::labor_structure::LaborStructure::new(
            LaborStructureId::from_u128(1),
            "Job 1",
            false,
            None,
            None,
            None,
            false,
            Vec::<crate::entity::labor_structure_sort_order::LaborStructureSortOrder>::new(),
            Vec::new(),
            None,
        ));
        job_data.planned_shifts_mut().push(planned_shift);
        job_data
    }
}
