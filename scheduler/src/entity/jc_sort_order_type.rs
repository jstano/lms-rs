//! Port of `com.unifocus.watson.common.enums.JCSortOrderType`.

/// A job's seniority tie-break rule. `JCSortOrderType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JcSortOrderType {
    AssignmentOrder,
    AssignmentRank,
    Default,
    EmployeeType,
    Fulltime,
    HireDate,
    SkillDate,
    SkillRank,
}

crate::coded::coded!(JcSortOrderType {
    AssignmentOrder => "AO",
    AssignmentRank => "AR",
    Default => "AL",
    EmployeeType => "ET",
    Fulltime => "FT",
    HireDate => "HD",
    SkillDate => "SD",
    SkillRank => "SR",
});
