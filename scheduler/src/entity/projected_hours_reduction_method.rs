//! Port of `com.unifocus.watson.common.enums.ProjectedHoursReductionMethod`.

/// `ProjectedHoursReductionMethod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectedHoursReductionMethod {
    Flat,
    Percent,
}

crate::coded::coded!(ProjectedHoursReductionMethod {
    Flat => "FL",
    Percent => "PR",
});
