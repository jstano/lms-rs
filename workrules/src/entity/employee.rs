//! Port of `com.unifocus.watson.server.hibernate.entity.Employee`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/hibernate/entity/Employee.java`.
//!
//! The Java entity is 1,486 lines and around 70 fields; rules read about
//! thirteen. The rest — address, phone, emergency contact, marital status,
//! locale, portal credentials — is HR profile data no rule consults, and none
//! of it comes across.
//!
//! What rules do need is the job statuses (to find the rate in force on a date)
//! and the employee-level rule sets, which are the first step of resolution.

use ids::{EmployeeId, JobId, PayGroupId, PropertyId};
use crate::common::enums::employee_avail_type::EmployeeAvailType;
use crate::common::enums::employee_status_type::EmployeeStatusType;
use crate::entity::labor_structure::LaborStructure;
use crate::entity::employee_labor_structure::EmployeeLaborStructure;
use crate::entity::employee_availability::EmployeeAvailability;
use crate::entity::employee_certification::EmployeeCertification;
use crate::entity::employee_job_status::EmployeeJobStatus;
use crate::entity::employee_status::EmployeeStatus;
use crate::entity::rule_set::RuleSet;
use crate::rules::rule_type::RuleType;
use date_range_rs::DateRange;
use joda_rs::LocalDate;

/// A person. `Employee`.
#[derive(Debug, Clone, PartialEq)]
pub struct Employee {
    id: EmployeeId,
    property_id: PropertyId,
    name: String,
    emp_id: String,
    hire_date: LocalDate,
    seniority_date: LocalDate,
    birth_date: Option<LocalDate>,
    pay_group_id: PayGroupId,
    employee_job_statuses: Vec<EmployeeJobStatus>,
    statuses: Vec<EmployeeStatus>,
    rule_sets: Vec<RuleSet>,
    availability: Vec<EmployeeAvailability>,
    certifications: Vec<EmployeeCertification>,
    labor_structures: Vec<EmployeeLaborStructure>,
}

impl Employee {
    /// Build an employee with their job statuses.
    pub fn new(
        id: EmployeeId,
        property_id: PropertyId,
        pay_group_id: PayGroupId,
        name: impl Into<String>,
        hire_date: LocalDate,
        seniority_date: LocalDate,
        employee_job_statuses: Vec<EmployeeJobStatus>,
    ) -> Self {
        Self {
            id,
            property_id,
            name: name.into(),
            emp_id: String::new(),
            hire_date,
            seniority_date,
            birth_date: None,
            pay_group_id,
            employee_job_statuses,
            statuses: Vec::new(),
            rule_sets: Vec::new(),
            availability: Vec::new(),
            certifications: Vec::new(),
            labor_structures: Vec::new(),
        }
    }

    /// Attach employee-level rule sets — the ones that win resolution outright.
    #[must_use]
    pub fn with_rule_sets(mut self, rule_sets: Vec<RuleSet>) -> Self {
        self.rule_sets = rule_sets;
        self
    }

    /// Every job status in effect on a date, not only the home one.
    /// `getActiveEmployeeJobStatusesForDate(LocalDate)`.
    pub fn active_job_statuses_for_date(&self, date: LocalDate) -> Vec<&EmployeeJobStatus> {
        self.employee_job_statuses
            .iter()
            .filter(|status| status.contains_date(date))
            .collect()
    }

    /// Attach the labor structures the employee may work. `setAssignments()`.
    #[must_use]
    pub fn with_labor_structures(mut self, labor_structures: Vec<EmployeeLaborStructure>) -> Self {
        self.labor_structures = labor_structures;
        self
    }

    /// The labor structures under `job` (at any depth) that the employee may currently work,
    /// in the order [`LaborStructure::labor_structures_and_sub_labor_structures`] gives them.
    /// `assignmentsEmployeeHasAccessTo(job)`.
    pub fn labor_structures_employee_has_access_to(
        &self,
        job: &LaborStructure,
        labor_structures: &dyn crate::rules::ports::LaborStructurePort,
    ) -> Vec<LaborStructure> {
        job.labor_structures_and_sub_labor_structures(labor_structures)
            .into_iter()
            .filter(|a| {
                self.labor_structures
                    .iter()
                    .any(|e| e.is_active() && e.labor_structure_id() == a.id())
            })
            .collect()
    }

    /// Attach the certifications the employee holds. `setCertifications()`.
    #[must_use]
    pub fn with_certifications(mut self, certifications: Vec<EmployeeCertification>) -> Self {
        self.certifications = certifications;
        self
    }

    /// `getCertifications()`.
    pub fn certifications(&self) -> &[EmployeeCertification] {
        &self.certifications
    }

    /// Attach the birth date. `setBirthDate()`.
    #[must_use]
    pub fn with_birth_date(mut self, birth_date: Option<LocalDate>) -> Self {
        self.birth_date = birth_date;
        self
    }

    /// Attach the employment intervals. `setStatus()`.
    #[must_use]
    pub fn with_statuses(mut self, statuses: Vec<EmployeeStatus>) -> Self {
        self.statuses = statuses;
        self
    }

    /// Does the employee have a home job on **every** date of `period`?
    /// `isActiveHomeJobStatusAllPeriod(DateRange)`.
    pub fn is_active_home_job_status_all_period(&self, period: &DateRange) -> bool {
        period
            .dates()
            .into_iter()
            .all(|date| self.home_employee_job_status(date).is_some())
    }

    /// The first employment interval covering a date. `getStatusForDate(LocalDate)`.
    pub fn status_for_date(&self, date: LocalDate) -> Option<&EmployeeStatus> {
        self.statuses
            .iter()
            .find(|status| status.contains_date(date))
    }

    /// Was the employee working on `date`? `isActiveOnDate(LocalDate)`.
    ///
    /// `ACTIVE` and `REHIRE` count; `LEAVE_OF_ABSENCE` does not; `TERMINATED`
    /// counts **only on the termination day itself** (the status's start date),
    /// so the last day's work can still be paid. `TRANSFERRED` and no status at
    /// all are inactive. An employee built without statuses is therefore
    /// inactive on every date.
    pub fn is_active_on_date(&self, date: LocalDate) -> bool {
        match self.status_for_date(date) {
            None => false,
            Some(status) => match status.status_type() {
                EmployeeStatusType::Active | EmployeeStatusType::Rehire => true,
                EmployeeStatusType::LeaveOfAbsence => false,
                EmployeeStatusType::Terminated => status.start_date() == date,
                EmployeeStatusType::Transferred => false,
            },
        }
    }

    /// Was the employee working **or on leave of absence** on `date`?
    /// `isActiveOnDateIncludeLoa(LocalDate)`. As [`is_active_on_date`](Self::is_active_on_date)
    /// but leave counts.
    pub fn is_active_on_date_include_loa(&self, date: LocalDate) -> bool {
        match self.status_for_date(date) {
            None => false,
            Some(status) => match status.status_type() {
                EmployeeStatusType::Active
                | EmployeeStatusType::Rehire
                | EmployeeStatusType::LeaveOfAbsence => true,
                EmployeeStatusType::Terminated => status.start_date() == date,
                EmployeeStatusType::Transferred => false,
            },
        }
    }

    /// Was the employee active on at least one day of the period?
    /// `isActiveDuringPeriod(DateRange)`.
    pub fn is_active_during_period(&self, period: &DateRange) -> bool {
        period
            .dates()
            .into_iter()
            .any(|date| self.is_active_on_date(date))
    }

    /// The latest date in the period the employee was active or on leave, if any.
    /// `getLastStatusActiveDate(DateRange)`.
    pub fn last_status_active_date(&self, period: &DateRange) -> Option<LocalDate> {
        let mut dates = period.dates();
        dates.sort();
        dates
            .into_iter()
            .rev()
            .find(|&date| self.is_active_on_date_include_loa(date))
    }

    /// `getID()`.
    pub fn id(&self) -> EmployeeId {
        self.id
    }

    /// `getProperty().getID()`.
    pub fn property_id(&self) -> PropertyId {
        self.property_id
    }

    /// `getName()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The customer-facing employee number. `getEmpID()`.
    pub fn emp_id(&self) -> &str {
        &self.emp_id
    }

    /// Attach the employee's weekly availability rows. `setAvailability()`.
    #[must_use]
    pub fn with_availability(mut self, availability: Vec<EmployeeAvailability>) -> Self {
        self.availability = availability;
        self
    }

    /// Is there a **whole-day required-off** row for this date's weekday?
    /// `employeeIsRequiredOffForDay(LocalDate)`.
    pub fn is_required_off_for_day(&self, date: LocalDate) -> bool {
        self.availability.iter().any(|row| {
            row.request_type() == EmployeeAvailType::RequiredOff
                && row.is_all_day()
                && row.iso_day_of_week() == date.day_of_week().value()
        })
    }

    /// `getHireDate()`.
    pub fn hire_date(&self) -> LocalDate {
        self.hire_date
    }

    /// `getSeniorityDate()`.
    pub fn seniority_date(&self) -> LocalDate {
        self.seniority_date
    }

    /// `getBirthDate()`.
    pub fn birth_date(&self) -> Option<LocalDate> {
        self.birth_date
    }

    /// `getPayGroup().getID()`.
    pub fn pay_group_id(&self) -> PayGroupId {
        self.pay_group_id
    }

    /// The job statuses, writable, for the reconcile rules that rewrite them.
    pub fn employee_job_statuses_mut(&mut self) -> &mut Vec<EmployeeJobStatus> {
        &mut self.employee_job_statuses
    }

    /// Every job status, current or not. `getEmployeeJobStatuses()`.
    pub fn employee_job_statuses(&self) -> &[EmployeeJobStatus] {
        &self.employee_job_statuses
    }

    /// The job statuses in force on a date. `getEmployeeJobStatuses(LocalDate)`.
    pub fn employee_job_statuses_on(&self, date: LocalDate) -> Vec<&EmployeeJobStatus> {
        self.employee_job_statuses
            .iter()
            .filter(|status| status.contains_date(date))
            .collect()
    }

    /// The status for one job on a date. `getEmployeeJobStatus(Assignment, LocalDate)`.
    pub fn employee_job_status(&self, job_id: JobId, date: LocalDate) -> Option<&EmployeeJobStatus> {
        self.employee_job_statuses
            .iter()
            .find(|status| status.job_id() == job_id && status.contains_date(date))
    }

    /// The home job status on a date. `getHomeEmployeeJobStatus(LocalDate)`.
    ///
    /// Runners fall back to this when a punch or request does not name a job.
    pub fn home_employee_job_status(&self, date: LocalDate) -> Option<&EmployeeJobStatus> {
        self.employee_job_statuses
            .iter()
            .find(|status| status.home() && status.contains_date(date))
    }

    /// The first home job status held on any date of `period`, scanning
    /// forward. `BasicEmployee.getFirstHomeEmployeeJobStatusForPeriod(DateRange)`.
    ///
    /// Java iterates the period's dates in order and returns the first date's
    /// home status, so a period that opens before the employee was hired
    /// answers with the status covering the first date they held one.
    pub fn first_home_employee_job_status_for_period(
        &self,
        period: &DateRange,
    ) -> Option<&EmployeeJobStatus> {
        period
            .dates()
            .into_iter()
            .find_map(|date| self.home_employee_job_status(date))
    }

    /// The last one, scanning backward.
    /// `getLastHomeEmployeeJobStatusForPeriod(DateRange)`.
    pub fn last_home_employee_job_status_for_period(
        &self,
        period: &DateRange,
    ) -> Option<&EmployeeJobStatus> {
        period
            .dates()
            .into_iter()
            .rev()
            .find_map(|date| self.home_employee_job_status(date))
    }

    /// The status covering one job on a date. `getEffectiveJobStatus(LocalDate,
    /// Assignment)` — the same lookup as [`employee_job_status`](Self::employee_job_status)
    /// with its arguments in Java's order. Kept as its own method (rather than
    /// just calling the existing one at each site) because
    /// `CombinationJobsRegRateRuleImpl` is the first caller to need its
    /// **period** sibling below, and the two read as a pair in the Java.
    pub fn effective_job_status(&self, date: LocalDate, job_id: JobId) -> Option<&EmployeeJobStatus> {
        self.employee_job_status(job_id, date)
    }

    /// The status covering one job on the **last** date of `period` that has
    /// one, scanning backward. `getLastEffectiveJobStatusForPeriod(DateRange,
    /// Assignment)`.
    ///
    /// Distinct from [`last_home_employee_job_status_for_period`](Self::last_home_employee_job_status_for_period):
    /// that one asks "who is home on this date", this one asks "who holds
    /// *this* job on this date" — `CombinationJobsRegRateRuleImpl`'s weekly
    /// candidate uses it to price a job at whatever rate is in force at the
    /// end of the target week, not at each shift's own date.
    pub fn last_effective_job_status_for_period(
        &self,
        period: &DateRange,
        job_id: JobId,
    ) -> Option<&EmployeeJobStatus> {
        period
            .dates()
            .into_iter()
            .rev()
            .find_map(|date| self.effective_job_status(date, job_id))
    }

    /// Is the employee active in a job on a date? `isActiveJobOnDate`.
    pub fn is_active_job_on_date(&self, job_id: JobId, date: LocalDate) -> bool {
        self.employee_job_status(job_id, date).is_some()
    }

    /// The employee-level rule set for a type, if one is configured.
    /// `getRuleSetForType(RuleType)` — the first step of resolution, and the
    /// only one that wins outright.
    pub fn rule_set_for_type(&self, rule_type: RuleType) -> Option<&RuleSet> {
        self.rule_sets
            .iter()
            .find(|rule_set| rule_set.rule_type() == rule_type)
    }
}

#[cfg(test)]
impl Employee {
    /// An employee for tests that don't care about the pay group or dates. Both dates are
    /// 2000-01-01, before every period the tests use.
    pub(crate) fn test(
        id: EmployeeId,
        property_id: PropertyId,
        name: impl Into<String>,
        employee_job_statuses: Vec<EmployeeJobStatus>,
    ) -> Self {
        let long_ago = LocalDate::of(2000, 1, 1);
        Self::new(
            id,
            property_id,
            PayGroupId::from_u128(1),
            name,
            long_ago,
            long_ago,
            employee_job_statuses,
        )
    }

    pub(crate) fn with_hire_date(mut self, hire_date: LocalDate) -> Self {
        self.hire_date = hire_date;
        self
    }

    pub(crate) fn with_seniority_date(mut self, seniority_date: LocalDate) -> Self {
        self.seniority_date = seniority_date;
        self
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeJobStatusId, RuleSetId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;

    fn status(id: EmployeeJobStatusId, job_id: JobId, home: bool) -> EmployeeJobStatus {
        EmployeeJobStatus::test(
            id,
            EmployeeId::from_u128(100),
            job_id,
            LocalDate::of(2010, 1, 1),
            LocalDate::of(2010, 12, 31),
            EmployeePayType::Hourly,
            12.50,
            home,
        )
    }

    fn employee() -> Employee {
        Employee::test(
            EmployeeId::from_u128(100),
            PropertyId::from_u128(11),
            "Alex Kim",
            vec![status(EmployeeJobStatusId::from_u128(1), JobId::from_u128(200), true), status(EmployeeJobStatusId::from_u128(2), JobId::from_u128(201), false)],
        )
    }

    #[test]
    fn an_employee_carries_their_job_statuses() {
        let e = employee();
        assert_eq!(e.id(), EmployeeId::from_u128(100));
        assert_eq!(e.property_id(), PropertyId::from_u128(11));
        assert_eq!(e.name(), "Alex Kim");
        assert_eq!(e.employee_job_statuses().len(), 2);
    }

    #[test]
    fn the_home_job_status_is_the_one_flagged_home() {
        let e = employee();
        let home = e
            .home_employee_job_status(LocalDate::of(2010, 6, 1))
            .unwrap();
        assert_eq!(home.job_id(), JobId::from_u128(200));
    }

    #[test]
    fn there_is_no_home_job_status_outside_its_dates() {
        assert!(
            employee()
                .home_employee_job_status(LocalDate::of(2011, 1, 1))
                .is_none()
        );
    }

    #[test]
    fn a_job_status_is_found_by_job_and_date() {
        let e = employee();
        assert!(
            e.employee_job_status(JobId::from_u128(201), LocalDate::of(2010, 6, 1))
                .is_some()
        );
        assert!(
            e.employee_job_status(JobId::from_u128(999), LocalDate::of(2010, 6, 1))
                .is_none()
        );
        assert!(
            e.employee_job_status(JobId::from_u128(201), LocalDate::of(2009, 1, 1))
                .is_none()
        );
    }

    #[test]
    fn active_on_a_date_follows_the_job_status() {
        let e = employee();
        assert!(e.is_active_job_on_date(JobId::from_u128(200), LocalDate::of(2010, 6, 1)));
        assert!(!e.is_active_job_on_date(JobId::from_u128(200), LocalDate::of(2011, 6, 1)));
    }

    #[test]
    fn statuses_on_a_date_returns_every_match() {
        assert_eq!(
            employee()
                .employee_job_statuses_on(LocalDate::of(2010, 6, 1))
                .len(),
            2
        );
        assert!(
            employee()
                .employee_job_statuses_on(LocalDate::of(2009, 1, 1))
                .is_empty()
        );
    }

    #[test]
    fn an_employee_has_no_rule_sets_unless_given_some() {
        assert!(
            employee()
                .rule_set_for_type(RuleType::PunchRounding)
                .is_none()
        );
    }

    #[test]
    fn an_employee_level_rule_set_is_found_by_type() {
        let e = employee().with_rule_sets(vec![RuleSet::new(
            RuleSetId::from_u128(1),
            PropertyId::from_u128(11),
            "Override",
            RuleType::PunchRounding,
            0,
            Vec::new(),
        )]);

        assert_eq!(
            e.rule_set_for_type(RuleType::PunchRounding).unwrap().name(),
            "Override"
        );
        assert!(e.rule_set_for_type(RuleType::BenefitAccrual).is_none());
    }

    #[test]
    fn last_effective_job_status_for_period_picks_the_rate_in_force_at_periods_end() {
        let early = EmployeeJobStatus::test(
            EmployeeJobStatusId::from_u128(1),
            EmployeeId::from_u128(100),
            JobId::from_u128(200),
            LocalDate::of(2010, 1, 1),
            LocalDate::of(2010, 1, 15),
            EmployeePayType::Hourly,
            10.0,
            false,
        );
        let late = EmployeeJobStatus::test(
            EmployeeJobStatusId::from_u128(2),
            EmployeeId::from_u128(100),
            JobId::from_u128(200),
            LocalDate::of(2010, 1, 16),
            LocalDate::of(2010, 12, 31),
            EmployeePayType::Hourly,
            15.0,
            false,
        );
        let e = Employee::test(EmployeeId::from_u128(100), PropertyId::from_u128(11), "Alex Kim", vec![early, late]);
        let week = DateRange::new(LocalDate::of(2010, 1, 10), LocalDate::of(2010, 1, 16));

        let status = e.last_effective_job_status_for_period(&week, JobId::from_u128(200)).unwrap();
        assert_eq!(
            status.hourly_rate(),
            15.0,
            "the week-end date, the 16th, is on the new rate"
        );
    }

    #[test]
    fn the_birth_date_defaults_to_absent() {
        assert_eq!(employee().birth_date(), None);
        let born = employee().with_birth_date(Some(LocalDate::of(1980, 3, 1)));
        assert_eq!(born.birth_date(), Some(LocalDate::of(1980, 3, 1)));
    }

    mod active_on_date {
        use super::*;
        use crate::common::enums::employee_status_type::EmployeeStatusType as T;
        use crate::entity::employee_status::EmployeeStatus;

        fn on(day: i32) -> LocalDate {
            LocalDate::of(2014, 5, day)
        }

        fn with(status: T) -> Employee {
            Employee::test(EmployeeId::from_u128(1), PropertyId::from_u128(1), "Pat", Vec::new()).with_statuses(vec![EmployeeStatus::new(
                on(5),
                on(10),
                status,
            )])
        }

        #[test]
        fn active_and_rehire_count_across_the_interval() {
            for status in [T::Active, T::Rehire] {
                let e = with(status);
                assert!(e.is_active_on_date(on(5)) && e.is_active_on_date(on(10)));
                assert!(!e.is_active_on_date(on(4)) && !e.is_active_on_date(on(11)));
            }
        }

        #[test]
        fn leave_of_absence_and_transfer_never_count() {
            for status in [T::LeaveOfAbsence, T::Transferred] {
                assert!(!with(status).is_active_on_date(on(7)));
            }
        }

        #[test]
        fn terminated_counts_only_on_the_termination_day() {
            let e = with(T::Terminated);
            assert!(e.is_active_on_date(on(5)));
            assert!(!e.is_active_on_date(on(6)));
        }

        #[test]
        fn no_statuses_means_never_active() {
            assert!(!Employee::test(EmployeeId::from_u128(1), PropertyId::from_u128(1), "Pat", Vec::new()).is_active_on_date(on(7)));
        }

        #[test]
        fn the_first_matching_interval_wins() {
            let e = Employee::test(EmployeeId::from_u128(1), PropertyId::from_u128(1), "Pat", Vec::new()).with_statuses(vec![
                EmployeeStatus::new(on(1), on(10), T::LeaveOfAbsence),
                EmployeeStatus::new(on(5), on(10), T::Active),
            ]);
            assert!(!e.is_active_on_date(on(7)));
        }
    }
}
