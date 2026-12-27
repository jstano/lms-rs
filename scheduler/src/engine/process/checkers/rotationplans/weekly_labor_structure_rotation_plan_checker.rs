//! Port of `com.unifocus.watson.server.scheduler.engine.process.checkers.rotationplans.
//! WeeklyAssignmentRotationPlanChecker`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/process/checkers/
//! rotationplans/WeeklyAssignmentRotationPlanChecker.java`.

use crate::engine::model::employee_data::EmployeeData;
use crate::engine::model::schedules::Schedules;
use crate::engine::process::checkers::rotationplans::rotation_plan_checker::RotationPlanChecker;
use crate::engine::process::checkers::rotationplans::weekly_rotation_plan_checker_context::WeeklyRotationPlanCheckerContext;
use crate::engine::process::checkers::rotationplans::weekly_rotation_plan_checker_factory::WeeklyRotationPlanCheckerFactory;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::rotation_plan::RotationPlan;
use joda_rs::LocalDate;

/// `WeeklyAssignmentRotationPlanChecker`.
pub struct WeeklyLaborStructureRotationPlanChecker {
    factory: WeeklyRotationPlanCheckerFactory,
}

impl WeeklyLaborStructureRotationPlanChecker {
    pub fn new() -> Self {
        Self {
            factory: WeeklyRotationPlanCheckerFactory,
        }
    }
}

impl Default for WeeklyLaborStructureRotationPlanChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl RotationPlanChecker for WeeklyLaborStructureRotationPlanChecker {
    fn can_employee_work_shift(
        &self,
        employee_data: &EmployeeData,
        employee_shift: &EmployeeShift,
        rotation_plan: RotationPlan,
    ) -> bool {
        self.factory.instance(self).can_employee_work_shift(
            employee_data,
            employee_shift,
            rotation_plan,
        )
    }
}

impl WeeklyRotationPlanCheckerContext for WeeklyLaborStructureRotationPlanChecker {
    /// Same null-shortcut divergence as `DailyLaborStructureRotationPlanChecker` — see its doc.
    fn has_matching_shift_on_date(
        &self,
        schedules: &Schedules,
        employee_shift: &EmployeeShift,
        date: LocalDate,
    ) -> bool {
        match employee_shift.labor_structure_id() {
            Some(labor_structure_id) => schedules.has_shift_with_labor_structure_on_date(labor_structure_id, date),
            None => false,
        }
    }
}
