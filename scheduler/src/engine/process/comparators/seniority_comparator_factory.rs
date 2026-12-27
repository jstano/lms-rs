//! Port of `com.unifocus.watson.server.scheduler.engine.process.comparators.
//! SeniorityComparatorFactory`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/process/comparators/
//! SeniorityComparatorFactory.java`. Java's map lookup can return `null` for an unmapped
//! `JCSortOrderType` (NPEs at the call site); [`JobSortOrderType`] only has the eight variants
//! this factory maps, so the lookup here is exhaustive and infallible instead — see that enum's
//! doc for why the variant set might be incomplete.

use crate::engine::process::comparators::labor_structure_order_comparator::LaborStructureOrderComparator;
use crate::engine::process::comparators::labor_structure_rank_comparator::LaborStructureRankComparator;
use crate::engine::process::comparators::default_seniority_comparator::DefaultSeniorityComparator;
use crate::engine::process::comparators::employee_type_comparator::EmployeeTypeComparator;
use crate::engine::process::comparators::full_time_comparator::FullTimeComparator;
use crate::engine::process::comparators::hire_date_comparator::HireDateComparator;
use crate::engine::process::comparators::job_rank_comparator::JobRankComparator;
use crate::engine::process::comparators::job_seniority_date_comparator::JobSeniorityDateComparator;
use crate::engine::process::comparators::seniority_comparator::SeniorityComparator;
use crate::entity::job_sort_order_type::JobSortOrderType;

/// `SeniorityComparatorFactory`.
pub struct SeniorityComparatorFactory;

impl SeniorityComparatorFactory {
    /// `getComparator(JCSortOrderType)`.
    pub fn comparator(sort_type: JobSortOrderType) -> &'static dyn SeniorityComparator {
        match sort_type {
            JobSortOrderType::LaborStructureOrder => &LaborStructureOrderComparator,
            JobSortOrderType::LaborStructureRank => &LaborStructureRankComparator,
            JobSortOrderType::Default => &DefaultSeniorityComparator,
            JobSortOrderType::EmployeeType => &EmployeeTypeComparator,
            JobSortOrderType::Fulltime => &FullTimeComparator,
            JobSortOrderType::HireDate => &HireDateComparator,
            JobSortOrderType::SkillDate => &JobSeniorityDateComparator,
            JobSortOrderType::SkillRank => &JobRankComparator,
        }
    }
}
