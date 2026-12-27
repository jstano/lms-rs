//! Port of `com.unifocus.watson.server.hibernate.entity.AssignmentSortOrder`.
//!
//! Ground truth not read directly — inferred entirely from `EmployeeSeniorityComparator`'s usage
//! (`assignmentSortOrder.getType()`), which is the only field the engine reads off it so far.

use crate::entity::job_sort_order_type::JobSortOrderType;

/// One entry in a job's ordered seniority tie-break chain. `AssignmentSortOrder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaborStructureSortOrder {
    sort_type: JobSortOrderType,
}

impl LaborStructureSortOrder {
    pub fn new(sort_type: JobSortOrderType) -> Self {
        Self { sort_type }
    }

    /// `getType()`.
    pub fn sort_type(&self) -> JobSortOrderType {
        self.sort_type
    }
}
