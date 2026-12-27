//! Port of `com.unifocus.watson.common.enums.ScheduleMode`.

/// How a property's schedules are period-bounded. `ScheduleMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScheduleMode {
    Weekly,
    Monthly,
}

crate::coded::coded!(ScheduleMode {
    Weekly => "W",
    Monthly => "M",
});
