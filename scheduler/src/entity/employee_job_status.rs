//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeJobStatus`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/hibernate/entity/EmployeeJobStatus.java`
//! for `containsDate`/`overlapsPeriod`; the rest inferred from call sites (`JobRankComparator`,
//! `JobSeniorityDateComparator`, `EmployeeData.hasJobAtAnyLevel`/`hasJobAtLevel`,
//! `Employee`/`BasicEmployee`'s lookup methods).
//!
//! `job` is *not* a nested [`LaborStructure`](crate::entity::labor_structure::LaborStructure) here — see the
//! `entity` module doc for why: the engine only ever reads the job's own id and its parent's id
//! off `EmployeeJobStatus.getJob()`, both carried flat as `job_id`/`job_parent_labor_structure_id`.

use ids::{JobId, LaborStructureId};
use crate::entity::employee_pay_type::EmployeePayType;
use joda_rs::LocalDate;

/// One employee's standing on one job for a date range. `EmployeeJobStatus`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmployeeJobStatus {
    job_id: JobId,
    job_parent_labor_structure_id: Option<LaborStructureId>,
    start_date: LocalDate,
    end_date: LocalDate,
    is_home: bool,
    rank: i32,
    seniority_date: LocalDate,
    /// `None` means no contract hours. Java stores that as NULL and reads it back as `0.0`.
    contract_hours: Option<f64>,
    is_sub_only: bool,
    schedule_order: i32,
    pay_type: EmployeePayType,
}

impl EmployeeJobStatus {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        job_id: JobId,
        job_parent_labor_structure_id: Option<LaborStructureId>,
        start_date: LocalDate,
        end_date: LocalDate,
        is_home: bool,
        rank: i32,
        seniority_date: LocalDate,
        contract_hours: Option<f64>,
        is_sub_only: bool,
        schedule_order: i32,
        pay_type: EmployeePayType,
    ) -> Self {
        Self {
            job_id,
            job_parent_labor_structure_id,
            start_date,
            end_date,
            is_home,
            rank,
            seniority_date,
            contract_hours,
            is_sub_only,
            schedule_order,
            pay_type,
        }
    }

    /// An hourly status with no contract hours, for tests that don't care about either.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn test(
        job_id: JobId,
        job_parent_labor_structure_id: Option<LaborStructureId>,
        start_date: LocalDate,
        end_date: LocalDate,
        is_home: bool,
        rank: i32,
        seniority_date: LocalDate,
        is_sub_only: bool,
        schedule_order: i32,
    ) -> Self {
        Self::new(
            job_id,
            job_parent_labor_structure_id,
            start_date,
            end_date,
            is_home,
            rank,
            seniority_date,
            None,
            is_sub_only,
            schedule_order,
            EmployeePayType::Hourly,
        )
    }

    /// `getPayType()`.
    pub fn pay_type(&self) -> EmployeePayType {
        self.pay_type
    }

    /// `getJob().getID()`.
    pub fn job_id(&self) -> JobId {
        self.job_id
    }

    /// `getJob().getParentAssignment().getID()` — the department, for the
    /// `isDepartmentalSeniority()` comparator path.
    pub fn job_parent_labor_structure_id(&self) -> Option<LaborStructureId> {
        self.job_parent_labor_structure_id
    }

    /// `getStartDate()`.
    pub fn start_date(&self) -> LocalDate {
        self.start_date
    }

    /// `getEndDate()`.
    pub fn end_date(&self) -> LocalDate {
        self.end_date
    }

    /// `containsDate(LocalDate)` — `startDate <= date && endDate >= date`.
    pub fn contains_date(&self, date: LocalDate) -> bool {
        self.start_date.is_on_or_before(date) && self.end_date.is_on_or_after(date)
    }

    /// `overlapsPeriod(DateRange)` — `Employee::is_active_job_during_period`'s dependency
    /// (Phase 3's `autosched` wave, its first real caller).
    pub fn overlaps_period(&self, period: &date_range_rs::DateRange) -> bool {
        self.start_date.is_on_or_before(period.end_date())
            && self.end_date.is_on_or_after(period.start_date())
    }

    /// `isHome()`.
    pub fn is_home(&self) -> bool {
        self.is_home
    }

    /// `getRank()`.
    pub fn rank(&self) -> i32 {
        self.rank
    }

    /// `getSeniorityDate()`.
    pub fn seniority_date(&self) -> LocalDate {
        self.seniority_date
    }

    /// `getContractHours()`.
    pub fn contract_hours(&self) -> Option<f64> {
        self.contract_hours
    }

    /// `isSubOnly()`.
    pub fn is_sub_only(&self) -> bool {
        self.is_sub_only
    }

    /// `getScheduleOrder()`.
    pub fn schedule_order(&self) -> i32 {
        self.schedule_order
    }
}
