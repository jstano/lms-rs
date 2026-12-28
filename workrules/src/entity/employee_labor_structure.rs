//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeAssignment`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/hibernate/entity/EmployeeAssignment.java`.
//!
//! A labor structure an employee is entitled to work, which can be switched off. Only the
//! labor structure's id and the `active` flag come across.

use ids::LaborStructureId;
/// A labor structure an employee may work. `EmployeeAssignment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmployeeLaborStructure {
    labor_structure_id: LaborStructureId,
    active: bool,
}

impl EmployeeLaborStructure {
    /// Build one.
    pub fn new(labor_structure_id: LaborStructureId, active: bool) -> Self {
        Self {
            labor_structure_id,
            active,
        }
    }

    /// `getAssignment().getID()`.
    pub fn labor_structure_id(&self) -> LaborStructureId {
        self.labor_structure_id
    }

    /// `isActive()`.
    pub fn is_active(&self) -> bool {
        self.active
    }
}
