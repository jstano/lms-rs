//! Port of `com.unifocus.watson.timeclock.common.PunchLogDTO`.
//!
//! Ground truth: `~/workspace/unifocus/uftc/ui-swing/src/main/java/com/unifocus/watson/timeclock/common/PunchLogDTO.java`
//! (the time clock's own module; `taps` consumes it as a jar).
//!
//! A punch as the time clock reports it, before it has been matched to a shift.
//! The punch-validation rules take one of these and decide whether the clock
//! should accept it.
//!
//! Every field of the DTO comes across: when the punch happened, its type, the
//! employee's badge/id as the clock reported it, the job punched into (zero when the
//! clock did not say), the clock's extra data and other info, whether it was sent
//! offline (and when), auto-punch mode, and the GPS fix. The rules read only the first four.

use ids::LaborStructureId;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use joda_rs::LocalDateTime;

/// A punch reported by a time clock. `PunchLogDTO`.
#[derive(Debug, Clone, PartialEq)]
pub struct PunchLog {
    punch_date_time: LocalDateTime,
    punch_type: UFTCPunchType,
    emp_id: String,
    labor_structure_id: Option<LaborStructureId>,
    extra_data: Option<String>,
    offline: bool,
    offline_sent: Option<LocalDateTime>,
    other_info: Option<String>,
    auto_punch_mode: bool,
    latitude: Option<f64>,
    longitude: Option<f64>,
    accuracy: Option<i32>,
}

impl PunchLog {
    /// Build a punch log entry.
    pub fn new(punch_date_time: LocalDateTime, punch_type: UFTCPunchType) -> Self {
        Self {
            punch_date_time,
            punch_type,
            emp_id: String::new(),
            labor_structure_id: None,
            extra_data: None,
            offline: false,
            offline_sent: None,
            other_info: None,
            auto_punch_mode: false,
            latitude: None,
            longitude: None,
            accuracy: None,
        }
    }

    /// Set the employee id the clock reported. `setEmpID()`.
    #[must_use]
    pub fn with_emp_id(mut self, emp_id: impl Into<String>) -> Self {
        self.emp_id = emp_id.into();
        self
    }

    /// Set the job punched into. `setAssignmentID()`.
    #[must_use]
    pub fn with_labor_structure_id(mut self, labor_structure_id: LaborStructureId) -> Self {
        self.labor_structure_id = Some(labor_structure_id);
        self
    }

    /// The employee id the clock reported. `getEmpID()`.
    pub fn emp_id(&self) -> &str {
        &self.emp_id
    }

    /// The job punched into; zero if the clock did not say. `getAssignmentID()`.
    pub fn labor_structure_id(&self) -> Option<LaborStructureId> {
        self.labor_structure_id
    }

    /// Set the clock's extra data. `setExtraData()`.
    #[must_use]
    pub fn with_extra_data(mut self, extra_data: impl Into<String>) -> Self {
        self.extra_data = Some(extra_data.into());
        self
    }

    /// Mark the punch as sent from an offline clock, at `sent`. `setOffline()`, `setOfflineSent()`.
    #[must_use]
    pub fn with_offline_sent(mut self, sent: LocalDateTime) -> Self {
        self.offline = true;
        self.offline_sent = Some(sent);
        self
    }

    /// Set the free-text other info. `setOtherInfo()`.
    #[must_use]
    pub fn with_other_info(mut self, other_info: impl Into<String>) -> Self {
        self.other_info = Some(other_info.into());
        self
    }

    /// Mark the punch as made in auto-punch mode. `setAutoPunchMode()`.
    #[must_use]
    pub fn with_auto_punch_mode(mut self, auto_punch_mode: bool) -> Self {
        self.auto_punch_mode = auto_punch_mode;
        self
    }

    /// Set the GPS fix. `setLatitude()`, `setLongitude()`, `setAccuracy()`.
    #[must_use]
    pub fn with_location(mut self, latitude: f64, longitude: f64, accuracy: i32) -> Self {
        self.latitude = Some(latitude);
        self.longitude = Some(longitude);
        self.accuracy = Some(accuracy);
        self
    }

    /// `getExtraData()`.
    pub fn extra_data(&self) -> Option<&str> {
        self.extra_data.as_deref()
    }
    /// `isOffline()`.
    pub fn is_offline(&self) -> bool {
        self.offline
    }
    /// `getOfflineSent()`.
    pub fn offline_sent(&self) -> Option<LocalDateTime> {
        self.offline_sent
    }
    /// `getOtherInfo()`.
    pub fn other_info(&self) -> Option<&str> {
        self.other_info.as_deref()
    }
    /// `isAutoPunchMode()`.
    pub fn is_auto_punch_mode(&self) -> bool {
        self.auto_punch_mode
    }
    /// `getLatitude()`.
    pub fn latitude(&self) -> Option<f64> {
        self.latitude
    }
    /// `getLongitude()`.
    pub fn longitude(&self) -> Option<f64> {
        self.longitude
    }
    /// `getAccuracy()`.
    pub fn accuracy(&self) -> Option<i32> {
        self.accuracy
    }

    /// Change the punch type. `setPunchType()`.
    pub fn set_punch_type(&mut self, punch_type: UFTCPunchType) {
        self.punch_type = punch_type;
    }

    /// When the punch happened. `getPunchDateTime()`.
    pub fn punch_date_time(&self) -> LocalDateTime {
        self.punch_date_time
    }

    /// What kind of punch it is. `getPunchType()`.
    pub fn punch_type(&self) -> UFTCPunchType {
        self.punch_type
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_punch_log_carries_its_time_and_type() {
        let log = PunchLog::new(LocalDateTime::of(2010, 1, 2, 12, 0, 0), UFTCPunchType::In);

        assert_eq!(
            log.punch_date_time(),
            LocalDateTime::of(2010, 1, 2, 12, 0, 0)
        );
        assert_eq!(log.punch_type(), UFTCPunchType::In);
    }
}
