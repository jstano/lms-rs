//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeAssignment`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/hibernate/entity/EmployeeAssignment.java`.
//!
//! An assignment an employee is entitled to work, which can be switched off. Only the
//! assignment's id and the `active` flag come across.

/// An assignment an employee may work. `EmployeeAssignment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmployeeAssignment {
    assignment_id: i32,
    active: bool,
}

impl EmployeeAssignment {
    /// Build one.
    pub fn new(assignment_id: i32, active: bool) -> Self {
        Self {
            assignment_id,
            active,
        }
    }

    /// `getAssignment().getID()`.
    pub fn assignment_id(&self) -> i32 {
        self.assignment_id
    }

    /// `isActive()`.
    pub fn is_active(&self) -> bool {
        self.active
    }
}
