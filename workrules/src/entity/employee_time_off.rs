//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeTimeOff`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/hibernate/entity/EmployeeTimeOff.java`.
//!
//! A request for time away. Only what the rules read comes across: the status,
//! the span, whether it is a full-day request, the type's id and default earning
//! type, the hours requested and the day-by-day distributions. The approval trail
//! and the notes do not.

use ids::{EarningTypeId, TimeOffTypeId};
use crate::common::enums::time_off_status::TimeOffStatus;
use crate::entity::tor_distribution::TorDistribution;
use date_range_rs::datetimerange::date_time_range::DateTimeRange;
use joda_rs::{LocalDate, LocalDateTime};

/// A time-off request. `EmployeeTimeOff`.
#[derive(Debug, Clone, PartialEq)]
pub struct EmployeeTimeOff {
    start: LocalDateTime,
    end: LocalDateTime,
    status: TimeOffStatus,
    time_off_type_id: TimeOffTypeId,
    full_day: bool,
    hours_requested: f64,
    default_earning_type_id: Option<EarningTypeId>,
    tor_distributions: Vec<TorDistribution>,
}

impl EmployeeTimeOff {
    /// Build a request (not full-day).
    pub fn new(
        start: LocalDateTime,
        end: LocalDateTime,
        status: TimeOffStatus,
        time_off_type_id: TimeOffTypeId,
    ) -> Self {
        Self {
            start,
            end,
            status,
            time_off_type_id,
            full_day: false,
            hours_requested: 0.0,
            default_earning_type_id: None,
            tor_distributions: Vec::new(),
        }
    }

    /// Make this a full-day request: its range then runs to the **end of the
    /// last day**. `setFullDay()`.
    #[must_use]
    pub fn with_full_day(mut self, full_day: bool) -> Self {
        self.full_day = full_day;
        self
    }

    /// Set the hours requested. `setHoursRequested()`.
    #[must_use]
    pub fn with_hours_requested(mut self, hours: f64) -> Self {
        self.hours_requested = hours;
        self
    }

    /// Set the id of the time-off type's default earning type.
    /// `getTimeOffType().getDefaultEarningType().getID()`.
    #[must_use]
    pub fn with_default_earning_type_id(mut self, earning_type_id: Option<EarningTypeId>) -> Self {
        self.default_earning_type_id = earning_type_id;
        self
    }

    /// `getHoursRequested()`.
    pub fn hours_requested(&self) -> f64 {
        self.hours_requested
    }

    /// `getTimeOffType().getDefaultEarningType()`'s id, if the type has one.
    pub fn default_earning_type_id(&self) -> Option<EarningTypeId> {
        self.default_earning_type_id
    }

    /// `getTORDistributions()`.
    pub fn tor_distributions(&self) -> &[TorDistribution] {
        &self.tor_distributions
    }

    /// `getTORDistributions().addAll(...)`.
    pub fn add_tor_distributions(&mut self, distributions: Vec<TorDistribution>) {
        self.tor_distributions.extend(distributions);
    }

    /// `toDateRange()`: the calendar days from the start's date to the end's date.
    pub fn to_date_range(&self) -> date_range_rs::DateRange {
        date_range_rs::DateRange::new(self.start.to_local_date(), self.end.to_local_date())
    }

    /// `getStartDateTime()`.
    pub fn start_date_time(&self) -> LocalDateTime {
        self.start
    }

    /// `getEndDateTime()`.
    pub fn end_date_time(&self) -> LocalDateTime {
        self.end
    }

    /// `getStatus()`.
    pub fn status(&self) -> TimeOffStatus {
        self.status
    }

    /// `getTimeOffType().getID()`.
    pub fn time_off_type_id(&self) -> TimeOffTypeId {
        self.time_off_type_id
    }

    /// Does the request's **calendar-date span** include `date`? The date parts
    /// of the start and end, both inclusive.
    pub fn covers_date(&self, date: LocalDate) -> bool {
        self.start.to_local_date() <= date && date <= self.end.to_local_date()
    }

    /// `toDateTimeRange()`: start to end, or for a full-day request start to
    /// the end of the last day (`end + 1 day`).
    pub fn to_date_time_range(&self) -> DateTimeRange {
        if self.full_day {
            DateTimeRange::of(self.start, self.end.plus_days(1))
        } else {
            DateTimeRange::of(self.start, self.end)
        }
    }
}
