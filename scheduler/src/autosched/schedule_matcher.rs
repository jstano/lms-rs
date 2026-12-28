//! Port of `com.unifocus.watson.server.scheduler.autosched.ScheduleMatcher`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/autosched/
//! ScheduleMatcher.java`. Ranks the employees eligible for a `PlannedShift`, delegating the actual
//! fatal-conflict check to [`ScheduleChecker`] (this wave's other real port).
//!
//! `getEmployeesForPlannedShift` returns `List<TPair<ScheduleCalcDataSet, Integer>>` in Java — the
//! dataset paired with its weight. Ported as `Vec<(i32, i32)>` (employee id, weight) instead:
//! `datasets` is already keyed by employee id (`Map<Integer, ScheduleCalcDataSet>`, Java's
//! `datasetMap`), so callers that need the dataset back can look it up there, and carrying the id
//! avoids a second mutable alias into `datasets` while `Collections.sort`'s comparator (ported
//! below) needs shared read access to two entries at once.
//!
//! Java's own sort comparator is itself non-strict — `(pair1, pair2) -> isBetterMatch(...) ? 1 :
//! 0` never returns a negative value, so it isn't a real total order either; ported as-is via
//! [`std::cmp::Ordering::Greater`]/[`std::cmp::Ordering::Equal`] rather than "fixed" into a strict
//! one, to keep the exact (odd) resulting order.
//!
//! `CurrentProperty.getProperty().getScheduleMode()` (Spring-autowired) becomes a plain
//! `schedule_mode` field set at construction, same "skip the DI, take the dependency directly"
//! treatment as every other `@Autowired` field this crate ports.
//! `ScheduleUtils.createEmployeeShiftFromPlannedShift` is inlined as a free function — its own
//! `ShiftCategoryDAO.findByID(categoryID)` lookup is skipped since the category id round-trips
//! unchanged (`plannedShift.getShiftCategory().getID()` in, the same id back out), and its punch
//! creation isn't modeled (nothing ported reads `EmployeeShift`'s punches — see that entity's
//! doc).

use ids::{EmployeeId, EmployeeShiftId};
use crate::autosched::schedule_checker::ScheduleChecker;
use crate::engine::misc::ports::SchedulesTimeCardCalculatorPort;
use crate::entity::planned_shift::PlannedShift;
use crate::entity::schedule_calc_data_set::ScheduleCalcDataSet;
use crate::entity::schedule_mode::ScheduleMode;
use joda_rs::LocalDate;

/// `ScheduleUtils.createEmployeeShiftFromPlannedShift(PlannedShift, Employee, int, String)`.
fn create_employee_shift_from_planned_shift(
    planned_shift: &PlannedShift,
    employee_id: EmployeeId,
) -> crate::entity::employee_shift::EmployeeShift {
    crate::entity::employee_shift::EmployeeShift::new(
        EmployeeShiftId::new(),
        employee_id,
        planned_shift.shift_date(),
        planned_shift.start_date_time(),
        planned_shift.job_id(),
        planned_shift.labor_structure_id(),
    )
    .with_end_date_time(planned_shift.end_date_time())
    .with_net_hours(planned_shift.duration())
    .with_planned_shift(*planned_shift)
    .with_shift_category_id(planned_shift.shift_category_id())
}

/// `DateUtil.daysBetween(LocalDate, LocalDate)`.
fn days_between(from: LocalDate, to: LocalDate) -> i32 {
    (to - from).to_days() as i32
}

/// `ScheduleMatcher`.
pub struct ScheduleMatcher<'a> {
    schedule_mode: Option<ScheduleMode>,
    schedules_time_card_calculator: &'a dyn SchedulesTimeCardCalculatorPort,
    checker_deps: ScheduleCheckerDeps<'a>,
}

/// `ScheduleChecker`'s non-dataset constructor arguments, grouped so `ScheduleMatcher::new` isn't
/// a seven-argument function — every field here is threaded straight through to each
/// `ScheduleChecker::new` call inside [`ScheduleMatcher::employees_for_planned_shift`].
pub struct ScheduleCheckerDeps<'a> {
    pub exceeds_hours_validator:
        &'a crate::autosched::exceeds_available_hours_conflict_validator::ExceedsAvailableHoursConflictValidator<'a>,
    pub schedule_restriction_rules:
        &'a crate::engine::process::checkers::schedule_restriction_rule_checker::ScheduleRestrictionRules<'a>,
    pub certifications: &'a dyn crate::autosched::ports::CertificationPort,
    pub labor_structures: &'a dyn crate::engine::process::ports::LaborStructurePort,
}

impl<'a> ScheduleMatcher<'a> {
    pub fn new(
        schedule_mode: Option<ScheduleMode>,
        schedules_time_card_calculator: &'a dyn SchedulesTimeCardCalculatorPort,
        checker_deps: ScheduleCheckerDeps<'a>,
    ) -> Self {
        Self {
            schedule_mode,
            schedules_time_card_calculator,
            checker_deps,
        }
    }

    /// `getEmployeesForPlannedShift(PlannedShift, int, boolean)`.
    pub fn employees_for_planned_shift(
        &self,
        planned_shift: &PlannedShift,
        shift_overlap: i32,
        include_approved_time_off_employees: bool,
        datasets: &mut std::collections::HashMap<EmployeeId, ScheduleCalcDataSet>,
    ) -> Vec<(EmployeeId, i32)> {
        let mut ranked: Vec<(EmployeeId, i32)> = Vec::new();

        let employee_ids: Vec<EmployeeId> = datasets.keys().copied().collect();

        for employee_id in employee_ids {
            if !self.employee_is_eligible_for_shift(
                datasets.get(&employee_id),
                planned_shift,
                include_approved_time_off_employees,
            ) {
                continue;
            }

            let Some(data_set) = datasets.get_mut(&employee_id) else {
                continue;
            };

            let employee_shift =
                create_employee_shift_from_planned_shift(planned_shift, employee_id);
            data_set.add_shift(employee_shift.clone());
            self.schedules_time_card_calculator
                .calculate_schedule_calc_data_set(data_set);

            let checker = ScheduleChecker::new(
                data_set,
                self.schedule_mode,
                self.checker_deps.exceeds_hours_validator,
                self.checker_deps.schedule_restriction_rules,
                self.checker_deps.certifications,
                self.checker_deps.labor_structures,
            );

            let can_schedule = checker.can_schedule(&employee_shift, shift_overlap);
            let weight =
                checker.schedule_weight(&employee_shift, include_approved_time_off_employees);

            if can_schedule {
                ranked.push((employee_id, weight));
            }

            data_set.remove_shift(employee_shift);
        }

        ranked.sort_by(|pair1, pair2| {
            if self.is_better_match(
                planned_shift,
                datasets.get(&pair1.0),
                datasets.get(&pair2.0),
            ) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });

        ranked
    }

    fn employee_is_eligible_for_shift(
        &self,
        data_set: Option<&ScheduleCalcDataSet>,
        planned_shift: &PlannedShift,
        include_approved_time_off_employees: bool,
    ) -> bool {
        let Some(data_set) = data_set else {
            return false;
        };
        let Some(employee) = data_set.employee() else {
            return false;
        };

        let period =
            date_range_rs::DateRange::new(planned_shift.shift_date(), planned_shift.shift_date());
        if !employee.is_active_job_during_period(planned_shift.job_id(), &period) {
            return false;
        }

        if include_approved_time_off_employees {
            return true;
        }

        let shift_range = planned_shift.to_date_time_range();
        !data_set
            .time_off_requests()
            .iter()
            .any(|time_off| time_off.to_date_time_range().overlaps(&shift_range))
    }

    /// `isBetterMatch(PlannedShift, ScheduleCalcDataSet, ScheduleCalcDataSet)`.
    pub fn is_better_match(
        &self,
        planned_shift: &PlannedShift,
        employee1: Option<&ScheduleCalcDataSet>,
        employee2: Option<&ScheduleCalcDataSet>,
    ) -> bool {
        use crate::entity::job_sort_order_type::JobSortOrderType;

        let (Some(employee1), Some(employee2)) = (employee1, employee2) else {
            return false;
        };
        let (Some(emp1), Some(emp2)) = (employee1.employee(), employee2.employee()) else {
            return false;
        };
        let Some(job) = self
            .checker_deps
            .labor_structures
            .find_by_id(planned_shift.job_id().into())
        else {
            return false;
        };

        if job.is_balance_schedules() {
            let my_days = Self::days_since_last_scheduled(planned_shift, employee1);
            let emp_days = Self::days_since_last_scheduled(planned_shift, employee2);

            if my_days > emp_days {
                return true;
            }
        }

        for sort_order in job.sort_order() {
            match sort_order.sort_type() {
                JobSortOrderType::EmployeeType => {
                    if emp1.employee_type() == emp2.employee_type() {
                        continue;
                    }

                    let order = crate::entity::employee_type::EmployeeType::sort_order();
                    let index1 = order.iter().position(|t| *t == emp1.employee_type());
                    let index2 = order.iter().position(|t| *t == emp2.employee_type());
                    return index1 < index2;
                }
                JobSortOrderType::HireDate => {
                    let (date1, date2) = (emp1.hire_date(), emp2.hire_date());
                    if date1.is_before(date2) {
                        return true;
                    }
                    if date1.is_after(date2) {
                        return false;
                    }
                }
                JobSortOrderType::SkillDate => {
                    let date1 = emp1
                        .employee_job_status(job.job_id(), planned_shift.shift_date())
                        .map(|s| s.seniority_date());
                    let date2 = emp2
                        .employee_job_status(job.job_id(), planned_shift.shift_date())
                        .map(|s| s.seniority_date());

                    match (date1, date2) {
                        (Some(d1), Some(d2)) if d1.is_before(d2) => return true,
                        (Some(d1), Some(d2)) if d1.is_after(d2) => return false,
                        _ => continue,
                    }
                }
                JobSortOrderType::SkillRank => {
                    let rank1 = emp1
                        .employee_job_status(job.job_id(), planned_shift.shift_date())
                        .map(|s| s.rank())
                        .unwrap_or(0);
                    let rank2 = emp2
                        .employee_job_status(job.job_id(), planned_shift.shift_date())
                        .map(|s| s.rank())
                        .unwrap_or(0);

                    if rank1 < rank2 {
                        return true;
                    }
                    if rank1 > rank2 {
                        return false;
                    }
                    continue;
                }
                JobSortOrderType::LaborStructureRank => {
                    let Some(labor_structure_id) = planned_shift.labor_structure_id() else {
                        continue;
                    };

                    let labor_structure1 = emp1.labor_structure(labor_structure_id);
                    let labor_structure2 = emp2.labor_structure(labor_structure_id);

                    let rank1 = labor_structure1.map(|a| a.rank()).unwrap_or(i32::MAX);
                    let rank2 = labor_structure2.map(|a| a.rank()).unwrap_or(i32::MAX);

                    if rank1 < rank2 {
                        return true;
                    }
                    if rank1 > rank2 {
                        return false;
                    }

                    let order1 = labor_structure1.map(|a| a.order_no()).unwrap_or(i32::MAX);
                    let order2 = labor_structure2.map(|a| a.order_no()).unwrap_or(i32::MAX);

                    if order1 < order2 {
                        return true;
                    }
                    if order1 > order2 {
                        return false;
                    }
                    continue;
                }
                JobSortOrderType::Fulltime => {
                    let fulltime1 = emp1.work_class().is_fulltime();
                    let fulltime2 = emp2.work_class().is_fulltime();

                    if fulltime1 && !fulltime2 {
                        return true;
                    }
                    if !fulltime1 && fulltime2 {
                        return false;
                    }
                    continue;
                }
                JobSortOrderType::Default => match emp1.name().cmp(emp2.name()) {
                    std::cmp::Ordering::Less => return true,
                    std::cmp::Ordering::Greater => return false,
                    std::cmp::Ordering::Equal => continue,
                },
                JobSortOrderType::LaborStructureOrder => continue,
            }
        }

        false
    }

    fn days_since_last_scheduled(
        planned_shift: &PlannedShift,
        data_set: &ScheduleCalcDataSet,
    ) -> i32 {
        let mut result = 99_999;

        for shift in data_set.shifts() {
            if planned_shift.shift_date().is_after(shift.shift_date())
                && shift.job_id() == planned_shift.job_id()
            {
                let days_between = days_between(shift.shift_date(), planned_shift.shift_date());
                if days_between < result {
                    result = days_between;
                }
            }
        }

        result
    }
}

#[cfg(test)]
mod tests {
    //! No Groovy/Java test file was found under `taps/.../autosched/` for `ScheduleMatcher`; cases
    //! below cover `employees_for_planned_shift`'s eligibility filter and `is_better_match`'s
    //! `EmployeeType` sort-order branch, independently derived from the production methods.

    use ids::{EmployeeId, JobId, LaborStructureId, PlannedShiftId};
    use super::*;
    use crate::autosched::exceeds_available_hours_conflict_validator::ExceedsAvailableHoursConflictValidator;
    use crate::autosched::ports::CertificationPort;
    use crate::engine::process::checkers::schedule_restriction_rule_checker::{
        ScheduleRestrictionRules, ScheduleRestrictionRulesPort,
    };
    use crate::engine::process::ports::LaborStructurePort;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::labor_structure_sort_order::LaborStructureSortOrder;
    use crate::entity::employee::Employee;
    use crate::entity::employee_labor_structure::EmployeeLaborStructure;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::employee_shift_error::EmployeeShiftError;
    use crate::entity::employee_time_off::EmployeeTimeOff;
    use crate::entity::employee_type::EmployeeType;
    use crate::entity::job_sort_order_type::JobSortOrderType;
    use crate::entity::work_class::WorkClass;
    use date_range_rs::DateRange;
    use joda_rs::LocalTime;
    use std::collections::HashMap;

    struct FakeCurrentUser;
    impl crate::autosched::ports::CurrentUserPort for FakeCurrentUser {
        fn can_exceed_available_hours(&self) -> bool {
            false
        }
    }

    struct FakeCertifications;
    impl CertificationPort for FakeCertifications {
        fn certification_error_key(
            &self,
            _employee: &Employee,
            _job_id: JobId,
            _shift_range: &DateRange,
        ) -> Option<&'static str> {
            None
        }
    }

    struct FakeRestrictionRules;
    impl ScheduleRestrictionRulesPort for FakeRestrictionRules {
        fn strict_restriction_messages(
            &self,
            _data_set: &ScheduleCalcDataSet,
            _employee_shift: &EmployeeShift,
        ) -> Vec<String> {
            Vec::new()
        }

        fn non_strict_restriction_errors(
            &self,
            _data_set: &ScheduleCalcDataSet,
            _employee_shift: &EmployeeShift,
        ) -> Vec<EmployeeShiftError> {
            Vec::new()
        }
    }

    struct NoOpTimeCardCalculator;
    impl SchedulesTimeCardCalculatorPort for NoOpTimeCardCalculator {
        fn calculate_overtime_for_schedule_calc_data_set(
            &self,
            _data_set: &mut ScheduleCalcDataSet,
        ) {
        }
        fn calculate_schedule_calc_data_set(&self, _data_set: &mut ScheduleCalcDataSet) {}
    }

    struct FakeLaborStructures {
        by_id: HashMap<LaborStructureId, LaborStructure>,
    }
    impl LaborStructurePort for FakeLaborStructures {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            self.by_id.get(&id).cloned()
        }
    }

    fn employee(
        id: u128,
        name: &str,
        employee_type: EmployeeType,
        job_id: JobId,
        date: LocalDate,
    ) -> Employee {
        Employee::new(
            EmployeeId::from_u128(id),
            name,
            employee_type,
            Some(40.0),
            WorkClass::new(40.0, true),
            None,
            None,
            LocalDate::of(2000, 1, 1),
            Vec::new(),
            vec![EmployeeJobStatus::new(
                job_id, None, date, date, true, 0, date, 0.0, false, 0,
            )],
        )
        .with_status(vec![crate::entity::employee_status::EmployeeStatus::new(
            date,
            date,
            crate::entity::employee_status_type::EmployeeStatusType::Active,
        )])
    }

    fn planned_shift(job_id: JobId, date: LocalDate) -> PlannedShift {
        PlannedShift::new(
            PlannedShiftId::from_u128(1),
            job_id,
            date,
            date.at_time(LocalTime::of(9, 0, 0)),
            8.0,
            None,
        )
        .with_end_date_time(date.at_time(LocalTime::of(17, 0, 0)))
    }

    /// A more configurable employee for the `is_better_match` sort-order tests below — each one
    /// varies exactly one of hire date / seniority date / rank / fulltime / labor structures, holding
    /// everything else (active status, one job status for `job_id`) constant.
    #[allow(clippy::too_many_arguments)]
    fn employee_with(
        id: u128,
        name: &str,
        job_id: JobId,
        date: LocalDate,
        hire_date: LocalDate,
        seniority_date: LocalDate,
        rank: i32,
        fulltime: bool,
        employee_labor_structures: Vec<EmployeeLaborStructure>,
    ) -> Employee {
        Employee::new(
            EmployeeId::from_u128(id),
            name,
            EmployeeType::Regular,
            Some(40.0),
            WorkClass::new(40.0, fulltime),
            None,
            None,
            hire_date,
            employee_labor_structures,
            vec![EmployeeJobStatus::new(
                job_id,
                None,
                date,
                date,
                true,
                rank,
                seniority_date,
                0.0,
                false,
                0,
            )],
        )
        .with_status(vec![crate::entity::employee_status::EmployeeStatus::new(
            date,
            date,
            crate::entity::employee_status_type::EmployeeStatusType::Active,
        )])
    }

    fn prior_shift(id: u128, job_id: JobId, date: LocalDate) -> EmployeeShift {
        EmployeeShift::new(EmployeeShiftId::from_u128(id), EmployeeId::from_u128(1), date, date.at_time(LocalTime::of(9, 0, 0)), job_id, None)
            .with_end_date_time(date.at_time(LocalTime::of(17, 0, 0)))
            .with_net_hours(8.0)
    }

    fn make_matcher<'a>(
        time_card_calculator: &'a NoOpTimeCardCalculator,
        exceeds: &'a ExceedsAvailableHoursConflictValidator<'a>,
        restrictions: &'a ScheduleRestrictionRules<'a>,
        certifications: &'a FakeCertifications,
        labor_structures: &'a FakeLaborStructures,
    ) -> ScheduleMatcher<'a> {
        ScheduleMatcher::new(
            None,
            time_card_calculator,
            ScheduleCheckerDeps {
                exceeds_hours_validator: exceeds,
                schedule_restriction_rules: restrictions,
                certifications,
                labor_structures,
            },
        )
    }

    fn job_with_sort_order(job_id: JobId, sort_order: Vec<LaborStructureSortOrder>) -> LaborStructure {
        LaborStructure::new(
            job_id.into(),
            "Job",
            false,
            None,
            None,
            None,
            false,
            sort_order,
            Vec::new(),
            None,
        )
    }

    #[test]
    fn excludes_employees_without_an_active_job_status_for_the_shifts_job() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                LaborStructure::new(
                    job_id.into(),
                    "Job",
                    false,
                    None,
                    None,
                    None,
                    false,
                    Vec::new(),
                    Vec::new(),
                    None,
                ),
            )]),
        };

        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);

        let matcher = ScheduleMatcher::new(
            None,
            &time_card_calculator,
            ScheduleCheckerDeps {
                exceeds_hours_validator: &exceeds,
                schedule_restriction_rules: &restrictions,
                certifications: &certifications,
                labor_structures: &labor_structures,
            },
        );

        let mut eligible_dataset =
            ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default())
                .with_date_range(DateRange::new(date, date));
        eligible_dataset.set_employee(employee(1, "Eligible", EmployeeType::Regular, job_id, date));

        let mut ineligible_dataset =
            ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default())
                .with_date_range(DateRange::new(date, date));
        ineligible_dataset.set_employee(employee(2, "Ineligible", EmployeeType::Regular, JobId::from_u128(2), date));

        let mut datasets = HashMap::from([(EmployeeId::from_u128(1), eligible_dataset), (EmployeeId::from_u128(2), ineligible_dataset)]);

        let ranked = matcher.employees_for_planned_shift(
            &planned_shift(job_id, date),
            0,
            false,
            &mut datasets,
        );

        let ranked_ids: Vec<EmployeeId> = ranked.iter().map(|(id, _)| *id).collect();
        assert!(ranked_ids.contains(&EmployeeId::from_u128(1)));
        assert!(!ranked_ids.contains(&EmployeeId::from_u128(2)));
    }

    #[test]
    fn is_better_match_prefers_the_earlier_employee_type_in_the_sort_order() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let job = LaborStructure::new(
            job_id.into(),
            "Job",
            false,
            None,
            None,
            None,
            false,
            vec![LaborStructureSortOrder::new(JobSortOrderType::EmployeeType)],
            Vec::new(),
            None,
        );
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(job_id.into(), job)]),
        };

        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);

        let matcher = ScheduleMatcher::new(
            None,
            &time_card_calculator,
            ScheduleCheckerDeps {
                exceeds_hours_validator: &exceeds,
                schedule_restriction_rules: &restrictions,
                certifications: &certifications,
                labor_structures: &labor_structures,
            },
        );

        let mut regular_dataset =
            ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        regular_dataset.set_employee(employee(1, "Regular", EmployeeType::Regular, job_id, date));

        let mut permanent_dataset =
            ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        permanent_dataset.set_employee(employee(
            2,
            "Permanent",
            EmployeeType::Permanent,
            job_id,
            date,
        ));

        assert!(matcher.is_better_match(
            &planned_shift(job_id, date),
            Some(&permanent_dataset),
            Some(&regular_dataset),
        ));
        assert!(!matcher.is_better_match(
            &planned_shift(job_id, date),
            Some(&regular_dataset),
            Some(&permanent_dataset),
        ));
    }

    #[test]
    fn eligible_employees_are_scheduled_and_ranked_then_the_added_shift_is_removed_afterward() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(job_id.into(), job_with_sort_order(job_id, Vec::new()))]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut dataset1 = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default())
            .with_date_range(DateRange::new(date, date));
        dataset1.set_employee(employee(1, "One", EmployeeType::Regular, job_id, date));

        let mut dataset2 = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default())
            .with_date_range(DateRange::new(date, date));
        dataset2.set_employee(employee(2, "Two", EmployeeType::Regular, job_id, date));

        let mut datasets = HashMap::from([(EmployeeId::from_u128(1), dataset1), (EmployeeId::from_u128(2), dataset2)]);

        let ranked = matcher.employees_for_planned_shift(
            &planned_shift(job_id, date),
            0,
            false,
            &mut datasets,
        );

        let ranked_ids: Vec<EmployeeId> = ranked.iter().map(|(id, _)| *id).collect();
        assert!(ranked_ids.contains(&EmployeeId::from_u128(1)));
        assert!(ranked_ids.contains(&EmployeeId::from_u128(2)));
        assert!(datasets[&EmployeeId::from_u128(1)].shifts().is_empty());
        assert!(datasets[&EmployeeId::from_u128(2)].shifts().is_empty());
    }

    #[test]
    fn employees_with_overlapping_approved_time_off_are_excluded_unless_included() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(job_id.into(), job_with_sort_order(job_id, Vec::new()))]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let time_off = EmployeeTimeOff::new(
            date.at_time(LocalTime::of(0, 0, 0)),
            date.at_time(LocalTime::of(23, 59, 0)),
        );

        let mut excluding_dataset =
            ScheduleCalcDataSet::new(Vec::new(), vec![time_off], Default::default())
                .with_date_range(DateRange::new(date, date));
        excluding_dataset.set_employee(employee(
            1,
            "OnTimeOff",
            EmployeeType::Regular,
            job_id,
            date,
        ));
        let mut excluding_datasets = HashMap::from([(EmployeeId::from_u128(1), excluding_dataset)]);

        let excluded = matcher.employees_for_planned_shift(
            &planned_shift(job_id, date),
            0,
            false,
            &mut excluding_datasets,
        );
        assert!(excluded.is_empty());

        let mut including_dataset =
            ScheduleCalcDataSet::new(Vec::new(), vec![time_off], Default::default())
                .with_date_range(DateRange::new(date, date));
        including_dataset.set_employee(employee(
            1,
            "OnTimeOff",
            EmployeeType::Regular,
            job_id,
            date,
        ));
        let mut including_datasets = HashMap::from([(EmployeeId::from_u128(1), including_dataset)]);

        let included = matcher.employees_for_planned_shift(
            &planned_shift(job_id, date),
            0,
            true,
            &mut including_datasets,
        );
        assert!(included.iter().any(|(id, _)| *id == EmployeeId::from_u128(1)));
    }

    #[test]
    fn balance_schedules_prefers_the_employee_scheduled_longer_ago_on_the_same_job() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 3, 1);
        let job = LaborStructure::new(
            job_id.into(),
            "Job",
            true,
            None,
            None,
            None,
            false,
            Vec::new(),
            Vec::new(),
            None,
        );
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(job_id.into(), job)]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut scheduled_long_ago = ScheduleCalcDataSet::new(
            vec![prior_shift(1, job_id, date.minus_days(30))],
            Vec::new(),
            Default::default(),
        );
        scheduled_long_ago.set_employee(employee(
            1,
            "LongAgo",
            EmployeeType::Regular,
            job_id,
            date,
        ));

        let mut scheduled_recently = ScheduleCalcDataSet::new(
            vec![prior_shift(2, job_id, date.minus_days(5))],
            Vec::new(),
            Default::default(),
        );
        scheduled_recently.set_employee(employee(2, "Recent", EmployeeType::Regular, job_id, date));

        let mut no_history = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        no_history.set_employee(employee(
            3,
            "NoHistory",
            EmployeeType::Regular,
            job_id,
            date,
        ));

        let shift = planned_shift(job_id, date);

        assert!(matcher.is_better_match(
            &shift,
            Some(&scheduled_long_ago),
            Some(&scheduled_recently)
        ));
        assert!(!matcher.is_better_match(
            &shift,
            Some(&scheduled_recently),
            Some(&scheduled_long_ago)
        ));
        assert!(matcher.is_better_match(&shift, Some(&no_history), Some(&scheduled_recently)));
    }

    #[test]
    fn is_better_match_returns_false_when_either_dataset_or_employee_is_missing() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(job_id.into(), job_with_sort_order(job_id, Vec::new()))]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut with_employee =
            ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        with_employee.set_employee(employee(1, "One", EmployeeType::Regular, job_id, date));
        let without_employee = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());

        let shift = planned_shift(job_id, date);

        assert!(!matcher.is_better_match(&shift, None, Some(&with_employee)));
        assert!(!matcher.is_better_match(&shift, Some(&with_employee), None));
        assert!(!matcher.is_better_match(&shift, Some(&without_employee), Some(&with_employee)));
    }

    #[test]
    fn is_better_match_returns_false_when_the_job_is_not_found() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::new(),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut employee1 = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        employee1.set_employee(employee(1, "One", EmployeeType::Regular, job_id, date));
        let mut employee2 = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        employee2.set_employee(employee(2, "Two", EmployeeType::Regular, job_id, date));

        assert!(!matcher.is_better_match(
            &planned_shift(job_id, date),
            Some(&employee1),
            Some(&employee2)
        ));
    }

    #[test]
    fn is_better_match_hire_date_prefers_the_earlier_hire_date() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                job_with_sort_order(
                    job_id,
                    vec![LaborStructureSortOrder::new(JobSortOrderType::HireDate)],
                ),
            )]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut earlier = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        earlier.set_employee(employee_with(
            1,
            "Earlier",
            job_id,
            date,
            LocalDate::of(2010, 1, 1),
            date,
            0,
            true,
            Vec::new(),
        ));
        let mut later = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        later.set_employee(employee_with(
            2,
            "Later",
            job_id,
            date,
            LocalDate::of(2020, 1, 1),
            date,
            0,
            true,
            Vec::new(),
        ));

        let shift = planned_shift(job_id, date);
        assert!(matcher.is_better_match(&shift, Some(&earlier), Some(&later)));
        assert!(!matcher.is_better_match(&shift, Some(&later), Some(&earlier)));
    }

    #[test]
    fn is_better_match_skill_date_prefers_the_earlier_seniority_date() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                job_with_sort_order(
                    job_id,
                    vec![LaborStructureSortOrder::new(JobSortOrderType::SkillDate)],
                ),
            )]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut senior = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        senior.set_employee(employee_with(
            1,
            "Senior",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            LocalDate::of(2010, 1, 1),
            0,
            true,
            Vec::new(),
        ));
        let mut junior = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        junior.set_employee(employee_with(
            2,
            "Junior",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            LocalDate::of(2020, 1, 1),
            0,
            true,
            Vec::new(),
        ));

        let shift = planned_shift(job_id, date);
        assert!(matcher.is_better_match(&shift, Some(&senior), Some(&junior)));
        assert!(!matcher.is_better_match(&shift, Some(&junior), Some(&senior)));
    }

    #[test]
    fn is_better_match_skill_rank_prefers_the_lower_rank() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                job_with_sort_order(
                    job_id,
                    vec![LaborStructureSortOrder::new(JobSortOrderType::SkillRank)],
                ),
            )]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut top_rank = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        top_rank.set_employee(employee_with(
            1,
            "Top",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            1,
            true,
            Vec::new(),
        ));
        let mut low_rank = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        low_rank.set_employee(employee_with(
            2,
            "Low",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            5,
            true,
            Vec::new(),
        ));

        let shift = planned_shift(job_id, date);
        assert!(matcher.is_better_match(&shift, Some(&top_rank), Some(&low_rank)));
        assert!(!matcher.is_better_match(&shift, Some(&low_rank), Some(&top_rank)));
    }

    #[test]
    fn is_better_match_labor_structure_rank_prefers_the_lower_rank() {
        let job_id = JobId::from_u128(1);
        let labor_structure_id = 5;
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                job_with_sort_order(
                    job_id,
                    vec![LaborStructureSortOrder::new(JobSortOrderType::LaborStructureRank)],
                ),
            )]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut top_rank = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        top_rank.set_employee(employee_with(
            1,
            "Top",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            true,
            vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(labor_structure_id), 1, 1, true)],
        ));
        let mut low_rank = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        low_rank.set_employee(employee_with(
            2,
            "Low",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            true,
            vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(labor_structure_id), 1, 5, true)],
        ));

        let shift = planned_shift(job_id, date).with_labor_structure_id(Some(LaborStructureId::from_u128(labor_structure_id)));
        assert!(matcher.is_better_match(&shift, Some(&top_rank), Some(&low_rank)));
        assert!(!matcher.is_better_match(&shift, Some(&low_rank), Some(&top_rank)));
    }

    #[test]
    fn is_better_match_labor_structure_rank_falls_back_to_order_no_when_ranks_are_equal() {
        let job_id = JobId::from_u128(1);
        let labor_structure_id = 5;
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                job_with_sort_order(
                    job_id,
                    vec![LaborStructureSortOrder::new(JobSortOrderType::LaborStructureRank)],
                ),
            )]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut top_order = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        top_order.set_employee(employee_with(
            1,
            "Top",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            true,
            vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(labor_structure_id), 1, 2, true)],
        ));
        let mut low_order = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        low_order.set_employee(employee_with(
            2,
            "Low",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            true,
            vec![EmployeeLaborStructure::new(LaborStructureId::from_u128(labor_structure_id), 5, 2, true)],
        ));

        let shift = planned_shift(job_id, date).with_labor_structure_id(Some(LaborStructureId::from_u128(labor_structure_id)));
        assert!(matcher.is_better_match(&shift, Some(&top_order), Some(&low_order)));
        assert!(!matcher.is_better_match(&shift, Some(&low_order), Some(&top_order)));
    }

    #[test]
    fn is_better_match_fulltime_prefers_fulltime_employees() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                job_with_sort_order(
                    job_id,
                    vec![LaborStructureSortOrder::new(JobSortOrderType::Fulltime)],
                ),
            )]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut fulltime = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        fulltime.set_employee(employee_with(
            1,
            "Fulltime",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            true,
            Vec::new(),
        ));
        let mut parttime = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        parttime.set_employee(employee_with(
            2,
            "Parttime",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            false,
            Vec::new(),
        ));

        let shift = planned_shift(job_id, date);
        assert!(matcher.is_better_match(&shift, Some(&fulltime), Some(&parttime)));
        assert!(!matcher.is_better_match(&shift, Some(&parttime), Some(&fulltime)));
    }

    #[test]
    fn is_better_match_default_orders_by_name() {
        let job_id = JobId::from_u128(1);
        let date = LocalDate::of(2024, 1, 1);
        let labor_structures = FakeLaborStructures {
            by_id: HashMap::from([(
                job_id.into(),
                job_with_sort_order(
                    job_id,
                    vec![LaborStructureSortOrder::new(JobSortOrderType::Default)],
                ),
            )]),
        };
        let current_user = FakeCurrentUser;
        let certifications = FakeCertifications;
        let rules = FakeRestrictionRules;
        let time_card_calculator = NoOpTimeCardCalculator;
        let exceeds = ExceedsAvailableHoursConflictValidator::new(&current_user);
        let restrictions = ScheduleRestrictionRules::new(&rules);
        let matcher = make_matcher(
            &time_card_calculator,
            &exceeds,
            &restrictions,
            &certifications,
            &labor_structures,
        );

        let mut alice = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        alice.set_employee(employee_with(
            1,
            "Alice",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            true,
            Vec::new(),
        ));
        let mut bob = ScheduleCalcDataSet::new(Vec::new(), Vec::new(), Default::default());
        bob.set_employee(employee_with(
            2,
            "Bob",
            job_id,
            date,
            LocalDate::of(2000, 1, 1),
            date,
            0,
            true,
            Vec::new(),
        ));

        let shift = planned_shift(job_id, date);
        assert!(matcher.is_better_match(&shift, Some(&alice), Some(&bob)));
        assert!(!matcher.is_better_match(&shift, Some(&bob), Some(&alice)));
    }
}
