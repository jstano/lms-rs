//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeAssignment`.
//!
//! Ground truth not read directly — only the fields `AssignmentOrderComparator`/
//! `AssignmentRankComparator` read.

use ids::LaborStructureId;
/// One employee's standing on one labor structure. `EmployeeAssignment`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmployeeLaborStructure {
    labor_structure_id: LaborStructureId,
    order_no: i32,
    rank: i32,
    is_active: bool,
}

impl EmployeeLaborStructure {
    pub fn new(labor_structure_id: LaborStructureId, order_no: i32, rank: i32, is_active: bool) -> Self {
        Self {
            labor_structure_id,
            order_no,
            rank,
            is_active,
        }
    }

    /// The labor structure this standing is for — `Employee.getAssignment(int)` looks this collection
    /// up by it.
    pub fn labor_structure_id(&self) -> LaborStructureId {
        self.labor_structure_id
    }

    /// `getOrderNo()`.
    pub fn order_no(&self) -> i32 {
        self.order_no
    }

    /// `getRank()`.
    pub fn rank(&self) -> i32 {
        self.rank
    }

    /// `isActive()`.
    pub fn is_active(&self) -> bool {
        self.is_active
    }
}
