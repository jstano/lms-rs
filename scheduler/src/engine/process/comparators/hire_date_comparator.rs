//! Port of `com.unifocus.watson.server.scheduler.engine.process.comparators.HireDateComparator`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/process/comparators/
//! HireDateComparator.java`.

use crate::engine::model::employee_data::EmployeeData;
use crate::engine::process::comparators::seniority_comparator::SeniorityComparator;
use crate::entity::labor_structure::LaborStructure;
use joda_rs::LocalDate;
use std::cmp::Ordering;

/// `HireDateComparator`.
pub struct HireDateComparator;

impl SeniorityComparator for HireDateComparator {
    fn compare(
        &self,
        _job: &LaborStructure,
        _labor_structure: Option<&LaborStructure>,
        _shift_date: LocalDate,
        employee_data1: &EmployeeData,
        employee_data2: &EmployeeData,
    ) -> Ordering {
        employee_data1
            .employee()
            .hire_date()
            .cmp(&employee_data2.employee().hire_date())
    }
}
