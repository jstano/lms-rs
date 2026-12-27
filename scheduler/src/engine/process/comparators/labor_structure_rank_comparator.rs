//! Port of `com.unifocus.watson.server.scheduler.engine.process.comparators.
//! AssignmentRankComparator`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/process/comparators/
//! AssignmentRankComparator.java`.

use crate::engine::model::employee_data::EmployeeData;
use crate::engine::process::comparators::seniority_comparator::SeniorityComparator;
use crate::entity::labor_structure::LaborStructure;
use joda_rs::LocalDate;
use std::cmp::Ordering;

/// `AssignmentRankComparator`.
pub struct LaborStructureRankComparator;

impl SeniorityComparator for LaborStructureRankComparator {
    fn compare(
        &self,
        _job: &LaborStructure,
        labor_structure: Option<&LaborStructure>,
        _shift_date: LocalDate,
        employee_data1: &EmployeeData,
        employee_data2: &EmployeeData,
    ) -> Ordering {
        let Some(labor_structure) = labor_structure else {
            return Ordering::Equal;
        };

        let rank = |employee_data: &EmployeeData| -> i32 {
            employee_data
                .employee()
                .labor_structure(labor_structure.id())
                .filter(|ea| ea.is_active())
                .map_or(i32::MAX, |ea| ea.rank())
        };

        rank(employee_data1).cmp(&rank(employee_data2))
    }
}
