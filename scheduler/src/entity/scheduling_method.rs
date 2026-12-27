//! Port of `com.unifocus.watson.common.enums.SchedulingMethod`.

/// `SchedulingMethod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SchedulingMethod {
    ByJobScheduleOrder,
    BySeniority,
    ByEmployeeSet,
}

crate::coded::coded!(SchedulingMethod {
    ByJobScheduleOrder => "1",
    BySeniority => "2",
    ByEmployeeSet => "3",
});
