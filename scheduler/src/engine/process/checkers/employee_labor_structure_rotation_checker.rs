//! Port of `com.unifocus.watson.server.scheduler.engine.process.checkers.
//! EmployeeAssignmentRotationChecker`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/process/checkers/
//! EmployeeAssignmentRotationChecker.java`.

use ids::LaborStructureId;
use crate::engine::model::employee_data::EmployeeData;
use crate::engine::model::schedule_model::ScheduleModel;
use crate::engine::process::checkers::abstract_can_work_checker::set_notes_for_employee;
use crate::engine::process::checkers::can_work_checker::CanWorkChecker;
use crate::engine::process::checkers::rotationplans::rotation_plan_checker_factory::RotationPlanCheckerFactory;
use crate::engine::process::ports::LaborStructurePort;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::rotation_plan::RotationPlan;

/// `EmployeeAssignmentRotationChecker`.
pub struct EmployeeLaborStructureRotationChecker<'a> {
    rotation_plan_checker_factory: RotationPlanCheckerFactory,
    labor_structures: &'a dyn LaborStructurePort,
}

impl<'a> EmployeeLaborStructureRotationChecker<'a> {
    pub fn new(labor_structures: &'a dyn LaborStructurePort) -> Self {
        Self {
            rotation_plan_checker_factory: RotationPlanCheckerFactory::new(),
            labor_structures,
        }
    }

    /// Walks `labor_structure_id` up its parent chain for the first `RotationPlan` set anywhere,
    /// `getRotationPlan()` — not `getJobRotationPlan()`, see `EmployeeJobRotationChecker`.
    fn rotation_plan(&self, labor_structure_id: Option<LaborStructureId>) -> Option<RotationPlan> {
        let mut current_id = labor_structure_id;

        while let Some(id) = current_id {
            let labor_structure = self.labor_structures.find_by_id(id)?;
            if let Some(rotation_plan) = labor_structure.rotation_plan() {
                return Some(rotation_plan);
            }
            current_id = labor_structure.parent_labor_structure_id();
        }

        None
    }
}

impl CanWorkChecker for EmployeeLaborStructureRotationChecker<'_> {
    fn can_employee_work_shift(
        &self,
        schedule_model: &mut ScheduleModel,
        employee_data: &mut EmployeeData,
        employee_shift: &EmployeeShift,
    ) -> bool {
        let Some(rotation_plan) = self.rotation_plan(employee_shift.labor_structure_id()) else {
            return true;
        };

        let can_work = self
            .rotation_plan_checker_factory
            .labor_structure_rotation_plan_checker(rotation_plan)
            .can_employee_work_shift(employee_data, employee_shift, rotation_plan);

        if !can_work {
            set_notes_for_employee(
                schedule_model,
                employee_data.employee().id(),
                "Planned shift conflicts with the job rotation plan rules",
            );
        }

        can_work
    }
}
