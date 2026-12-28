//! ID newtypes shared by the crates, so that one kind of ID can't be passed as another.
//!
//! `new` makes the ID of a new row; `from_uuid` and `uuid` load and store an existing one.

pub use uuid::Uuid;

macro_rules! id_type {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
            pub struct $name(Uuid);

            impl $name {
                pub fn new() -> Self {
                    Self(Uuid::now_v7())
                }

                pub const fn from_uuid(uuid: Uuid) -> Self {
                    Self(uuid)
                }

                /// A fixed ID, for tests and seed data.
                pub const fn from_u128(value: u128) -> Self {
                    Self(Uuid::from_u128(value))
                }

                pub const fn uuid(self) -> Uuid {
                    self.0
                }
            }
        )+
    };
}

id_type!(
    BusinessDriverConfigId,
    BusinessDriverId,
    BusinessDriverSetId,
    CalendarPlanId,
    DayOffPlanId,
    DynamicSpreadStandardId,
    EmployeeId,
    EmployeeShiftId,
    EnvironmentId,
    FlowPatternId,
    FlowPlanId,
    /// A `labor_structure` node at the job level.
    JobId,
    JobMinMaxCoverageId,
    JobShiftId,
    /// A `labor_structure` node: below the job where the row also has a job ID, otherwise any node.
    LaborStructureId,
    PlannedShiftId,
    PreScheduleId,
    PropertyId,
    RecurringTaskStandardId,
    RevenueCenterPeriodId,
    RevenueCenterPeriodStandardSetId,
    SeasonId,
    ShiftCategoryId,
    ShiftStandardId,
    SpreadStandardId,
    SpreadStandardValueId,
    StandardSetId,
    WorkContentId,
);

/// Every job is a `labor_structure` node. The reverse does not hold, so there is no conversion back.
impl From<JobId> for LaborStructureId {
    fn from(id: JobId) -> Self {
        Self::from_uuid(id.uuid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_stored_uuid() {
        let uuid = Uuid::now_v7();

        assert_eq!(JobId::from_uuid(uuid).uuid(), uuid);
    }

    #[test]
    fn new_ids_are_v7_and_distinct() {
        let first = JobId::new();
        let second = JobId::new();

        assert_eq!(first.uuid().get_version_num(), 7);
        assert_ne!(first, second);
    }
}
