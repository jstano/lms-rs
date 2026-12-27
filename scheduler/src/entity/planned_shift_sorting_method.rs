//! Port of `com.unifocus.watson.common.enums.PlannedShiftSortingMethod`.

/// How a job's planned shifts are ordered before being offered for scheduling.
/// `PlannedShiftSortingMethod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlannedShiftSortingMethod {
    ByDay,
    Cascade,
    ModifiedPeak,
    Peak,
}

crate::coded::coded!(PlannedShiftSortingMethod {
    ByDay => "DY",
    Cascade => "CS",
    ModifiedPeak => "MP",
    Peak => "PK",
});
