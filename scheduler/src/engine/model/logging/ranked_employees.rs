//! Port of `com.unifocus.watson.server.scheduler.engine.model.logging.RankedEmployees`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/model/logging/
//! RankedEmployees.java`. `Stack<EmployeeData>`, only ever pushed — ported as a plain
//! `Vec<EmployeeId>` (see `EmployeeLogEntry`'s doc on id-keying); no need for real stack
//! `pop`/`peek` semantics unless a later-ported caller turns out to use them.

use ids::EmployeeId;
/// `RankedEmployees`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RankedEmployees {
    employee_ids: Vec<EmployeeId>,
}

impl RankedEmployees {
    pub fn new() -> Self {
        Self::default()
    }

    /// `pushEmployee(EmployeeData)`.
    pub fn push_employee(&mut self, employee_id: EmployeeId) {
        self.employee_ids.push(employee_id);
    }

    /// `getEmployeeStack()`.
    pub fn employee_ids(&self) -> &[EmployeeId] {
        &self.employee_ids
    }
}
