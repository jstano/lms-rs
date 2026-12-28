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

            /// The UUID text form, as rule parameters store IDs.
            impl std::fmt::Display for $name {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    self.0.fmt(f)
                }
            }

            impl std::str::FromStr for $name {
                type Err = uuid::Error;

                fn from_str(value: &str) -> Result<Self, Self::Err> {
                    value.parse().map(Self)
                }
            }
        )+
    };
}

id_type!(
    AccrualTransactionId,
    BusinessDriverConfigId,
    BusinessDriverId,
    BusinessDriverSetId,
    CalendarPlanId,
    CertificationId,
    DayOffPlanId,
    DynamicSpreadStandardId,
    EarningTypeId,
    EmployeeEarningId,
    EmployeeId,
    EmployeeJobStatusId,
    EmployeeShiftId,
    EmployeeShiftPunchId,
    EnvironmentId,
    FlowPatternId,
    FlowPlanId,
    HolidayEligibilityId,
    HolidayId,
    HolidayTypeId,
    HoursDistributionId,
    HoursDistributionTypeId,
    /// A `labor_structure` node at the job level.
    JobId,
    JobMinMaxCoverageId,
    JobShiftId,
    /// A `labor_structure` node: below the job where the row also has a job ID, otherwise any node.
    LaborStructureId,
    PayGroupId,
    PlannedShiftId,
    PreScheduleId,
    PropertyId,
    RecurringTaskStandardId,
    RevenueCenterPeriodId,
    RevenueCenterPeriodStandardSetId,
    RuleItemId,
    RuleSetId,
    SalaryDistId,
    ScheduleLabelId,
    SeasonId,
    ShiftCategoryId,
    ShiftStandardId,
    SpreadStandardId,
    SpreadStandardValueId,
    StandardSetId,
    TimeOffTypeId,
    UserId,
    WorkContentId,
);

/// Every job is a `labor_structure` node. The reverse does not hold, so there is no conversion back.
impl LaborStructureId {
    /// This node as a job, for when the caller knows it is at the job level.
    pub const fn as_job_id(self) -> JobId {
        JobId::from_uuid(self.0)
    }
}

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
