//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeRegularPeriod`.
//!
//! Ground truth not read directly — only the fields `RegularSchedule`'s constructor reads.

use ids::{EmployeeId, JobId, LaborStructureId};
use joda_rs::{DayOfWeek, LocalTime};

/// One weekly recurring work period for an employee. `EmployeeRegularPeriod`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmployeeRegularPeriod {
    employee_id: EmployeeId,
    job_id: Option<JobId>,
    labor_structure_id: Option<LaborStructureId>,
    day_of_week: DayOfWeek,
    start_time: LocalTime,
    end_time: LocalTime,
    duration: f64,
}

impl EmployeeRegularPeriod {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        employee_id: EmployeeId,
        job_id: Option<JobId>,
        labor_structure_id: Option<LaborStructureId>,
        day_of_week: DayOfWeek,
        start_time: LocalTime,
        end_time: LocalTime,
        duration: f64,
    ) -> Self {
        Self {
            employee_id,
            job_id,
            labor_structure_id,
            day_of_week,
            start_time,
            end_time,
            duration,
        }
    }

    /// `getEmployee().getID()`.
    pub fn employee_id(&self) -> EmployeeId {
        self.employee_id
    }

    /// `getJob()` — `getID()`; `null` in Java when the period has no explicit job.
    pub fn job_id(&self) -> Option<JobId> {
        self.job_id
    }

    /// `getAssignment().getID()` — `null` in Java when the period has no labor structure.
    pub fn labor_structure_id(&self) -> Option<LaborStructureId> {
        self.labor_structure_id
    }

    /// `getDayOfWeek()`.
    pub fn day_of_week(&self) -> DayOfWeek {
        self.day_of_week
    }

    /// `getStartTime()`.
    pub fn start_time(&self) -> LocalTime {
        self.start_time
    }

    /// `getEndTime()`.
    pub fn end_time(&self) -> LocalTime {
        self.end_time
    }

    /// `getDuration()`.
    pub fn duration(&self) -> f64 {
        self.duration
    }
}
