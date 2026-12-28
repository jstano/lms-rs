//! Port of `com.unifocus.watson.server.hibernate.entity.Assignment`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/hibernate/entity/Assignment.java`
//! (1,133 lines). A job, or any node of the labor-structure tree — Java uses the same class for
//! both, and `Assignment.getJob()` on a leaf labor structure returns itself. Only the fields
//! `process/comparators/`, `process/plannedshiftsorters/`, `process/checkers/`, and
//! `engine/model/` read are here; see `entity` module docs and `DATA_MODEL.md` §3.
//!
//! `new` takes the fields every caller needs; the rest are optional builder methods
//! (`with_*`, following `workrules::entity::labor_structure::LaborStructure::with_pay_rates`) so adding
//! another narrow slice later doesn't grow an already-long positional constructor.

use ids::{JobId, LaborStructureId};
use crate::entity::labor_structure_sort_order::LaborStructureSortOrder;
use crate::entity::planned_shift_sorting_method::PlannedShiftSortingMethod;
use crate::entity::projected_hours_reduction_method::ProjectedHoursReductionMethod;
use crate::entity::rotation_plan::RotationPlan;
use crate::entity::scheduling_method::SchedulingMethod;
use joda_rs::DayOfWeek;

/// A job / labor-structure node. `Assignment`.
#[derive(Debug, Clone, PartialEq)]
pub struct LaborStructure {
    id: LaborStructureId,
    full_name: String,
    is_balance_schedules: bool,
    min_hours_off: Option<f64>,
    min_days_off: Option<i32>,
    parent_labor_structure_id: Option<LaborStructureId>,
    is_departmental_seniority: bool,
    sort_order: Vec<LaborStructureSortOrder>,
    day_of_week_order: Vec<DayOfWeek>,
    planned_shift_sorting_method: Option<PlannedShiftSortingMethod>,
    rotation_plan: Option<RotationPlan>,
    job_rotation_plan: Option<RotationPlan>,
    projected_hours_reduction_method: Option<ProjectedHoursReductionMethod>,
    scheduling_method: Option<SchedulingMethod>,
    min_shift: f64,
    max_shift: f64,
}

impl LaborStructure {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: LaborStructureId,
        full_name: impl Into<String>,
        is_balance_schedules: bool,
        min_hours_off: Option<f64>,
        min_days_off: Option<i32>,
        parent_labor_structure_id: Option<LaborStructureId>,
        is_departmental_seniority: bool,
        sort_order: Vec<LaborStructureSortOrder>,
        day_of_week_order: Vec<DayOfWeek>,
        planned_shift_sorting_method: Option<PlannedShiftSortingMethod>,
    ) -> Self {
        Self {
            id,
            full_name: full_name.into(),
            is_balance_schedules,
            min_hours_off,
            min_days_off,
            parent_labor_structure_id,
            is_departmental_seniority,
            sort_order,
            day_of_week_order,
            planned_shift_sorting_method,
            rotation_plan: None,
            job_rotation_plan: None,
            projected_hours_reduction_method: None,
            scheduling_method: None,
            min_shift: 0.0,
            max_shift: 0.0,
        }
    }

    /// `setRotationPlan(RotationPlan)` — the labor structure's own rotation plan, walked up the
    /// parent chain by `EmployeeLaborStructureRotationChecker`.
    #[must_use]
    pub fn with_rotation_plan(mut self, rotation_plan: RotationPlan) -> Self {
        self.rotation_plan = Some(rotation_plan);
        self
    }

    /// `setJobRotationPlan(RotationPlan)` — read directly by `EmployeeJobRotationChecker`, no
    /// chain walk.
    #[must_use]
    pub fn with_job_rotation_plan(mut self, job_rotation_plan: RotationPlan) -> Self {
        self.job_rotation_plan = Some(job_rotation_plan);
        self
    }

    /// `setProjectedHoursReductionMethod(ProjectedHoursReductionMethod)`.
    #[must_use]
    pub fn with_projected_hours_reduction_method(
        mut self,
        projected_hours_reduction_method: ProjectedHoursReductionMethod,
    ) -> Self {
        self.projected_hours_reduction_method = Some(projected_hours_reduction_method);
        self
    }

    /// `setSchedulingMethod(SchedulingMethod)` — `VariableJobSchedulingProcess`'s dispatch key
    /// (Phase 2 step 9).
    #[must_use]
    pub fn with_scheduling_method(mut self, scheduling_method: SchedulingMethod) -> Self {
        self.scheduling_method = Some(scheduling_method);
        self
    }

    /// `getMinShift()` — Java's real getter is `@Deprecated`, resolving through
    /// `InheritedPlannerSettingsService`/`StandardSet` (the `planner` crate's domain, which
    /// `scheduler` deliberately doesn't depend on — `PLAN_SCHEDULER.md`). Modeled as a flat,
    /// pre-resolved value, same treatment as `job_rotation_plan`/`projected_hours_reduction_method`.
    #[must_use]
    pub fn with_min_shift(mut self, min_shift: f64) -> Self {
        self.min_shift = min_shift;
        self
    }

    /// `getMaxShift()` — see [`with_min_shift`](Self::with_min_shift).
    #[must_use]
    pub fn with_max_shift(mut self, max_shift: f64) -> Self {
        self.max_shift = max_shift;
        self
    }

    /// `getID()`.
    /// The ID of a node that is used as a job.
    pub fn job_id(&self) -> JobId {
        JobId::from_uuid(self.id.uuid())
    }

    pub fn id(&self) -> LaborStructureId {
        self.id
    }

    /// `getFullName()`. Used for the case-insensitive job-name sort in
    /// `JobList.getAllJobs()`/`ScheduleModel.getJobScheduleLogs()`.
    pub fn full_name(&self) -> &str {
        &self.full_name
    }

    /// `getSchedulingMethod()`.
    pub fn scheduling_method(&self) -> Option<SchedulingMethod> {
        self.scheduling_method
    }

    /// `isBalanceSchedules()`.
    pub fn is_balance_schedules(&self) -> bool {
        self.is_balance_schedules
    }

    /// `getMinHoursOff()` — `null` in Java means "no override at this level", walked up the
    /// parent-node chain by the caller (`EmployeeData.getMinHoursOff`).
    pub fn min_hours_off(&self) -> Option<f64> {
        self.min_hours_off
    }

    /// `getMinDaysOff()` — same nullable-override shape as `min_hours_off`.
    pub fn min_days_off(&self) -> Option<i32> {
        self.min_days_off
    }

    /// `getMinShift()`.
    pub fn min_shift(&self) -> f64 {
        self.min_shift
    }

    /// `getMaxShift()`.
    pub fn max_shift(&self) -> f64 {
        self.max_shift
    }

    /// `getParentAssignment().getID()`.
    pub fn parent_labor_structure_id(&self) -> Option<LaborStructureId> {
        self.parent_labor_structure_id
    }

    /// `isDepartmentalSeniority()`.
    pub fn is_departmental_seniority(&self) -> bool {
        self.is_departmental_seniority
    }

    /// `getSortOrder()` — the ordered tie-break chain `EmployeeSeniorityComparator` walks.
    pub fn sort_order(&self) -> &[LaborStructureSortOrder] {
        &self.sort_order
    }

    /// `getDayOfWeekOrder()` — the day-of-week priority order `DayOfWeekPlannedShiftSorter`
    /// sorts a job's planned-shift dates by.
    pub fn day_of_week_order(&self) -> &[DayOfWeek] {
        &self.day_of_week_order
    }

    /// `getPlannedShiftSortingMethod()` — `null` in Java falls back to the default sorter.
    pub fn planned_shift_sorting_method(&self) -> Option<PlannedShiftSortingMethod> {
        self.planned_shift_sorting_method
    }

    /// `getRotationPlan()`.
    pub fn rotation_plan(&self) -> Option<RotationPlan> {
        self.rotation_plan
    }

    /// `getJobRotationPlan()`.
    pub fn job_rotation_plan(&self) -> Option<RotationPlan> {
        self.job_rotation_plan
    }

    /// `getProjectedHoursReductionMethod()`.
    pub fn projected_hours_reduction_method(&self) -> Option<ProjectedHoursReductionMethod> {
        self.projected_hours_reduction_method
    }
}
