//! Port of `com.unifocus.watson.server.hibernate.entity.RawPunchLog`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/hibernate/entity/RawPunchLog.java`.
//!
//! A punch exactly as the clock reported it, kept even when it was rejected. The
//! post-punch rules read **rejected** ones to find the IN of a shift whose OUT was
//! accepted: only the time and the job come across.

use ids::LaborStructureId;
use crate::common::enums::punch_type::PunchType;
use joda_rs::LocalDateTime;

/// A raw punch from the clock. `RawPunchLog`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawPunchLog {
    punch_date_time: LocalDateTime,
    punch_type: PunchType,
    labor_structure_id: Option<LaborStructureId>,
}

impl RawPunchLog {
    /// Build a raw punch. `labor_structure_id` is `None` where the clock gave no job.
    pub fn new(
        punch_date_time: LocalDateTime,
        punch_type: PunchType,
        labor_structure_id: Option<LaborStructureId>,
    ) -> Self {
        Self {
            punch_date_time,
            punch_type,
            labor_structure_id,
        }
    }

    /// `getPunchDateTime()`.
    pub fn punch_date_time(&self) -> LocalDateTime {
        self.punch_date_time
    }

    /// `getPunchType()`.
    pub fn punch_type(&self) -> PunchType {
        self.punch_type
    }

    /// `getAssignment().getID()`, if the clock named a job.
    pub fn labor_structure_id(&self) -> Option<LaborStructureId> {
        self.labor_structure_id
    }
}
