//! Port of `com.unifocus.watson.server.hibernate.entity.TORDistribution`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/hibernate/entity/TORDistribution.java`.
//!
//! One day's share of a time-off request: hours of time off on a date, on a job,
//! to be paid as a given earning type. The request owns its distributions, so the
//! `timeOffRequest` back-reference is not carried.

use ids::{EarningTypeId, JobId};
use joda_rs::LocalDate;

/// A day's share of a time-off request. `TORDistribution`.
#[derive(Debug, Clone, PartialEq)]
pub struct TorDistribution {
    date: LocalDate,
    hours: f64,
    job_id: JobId,
    earning_type_id: Option<EarningTypeId>,
}

impl TorDistribution {
    /// Build a distribution. `earning_type_id` is `None` where Java's lookup
    /// finds nothing and stores null.
    pub fn new(date: LocalDate, hours: f64, job_id: JobId, earning_type_id: Option<EarningTypeId>) -> Self {
        Self {
            date,
            hours,
            job_id,
            earning_type_id,
        }
    }

    /// `getDate()`.
    pub fn date(&self) -> LocalDate {
        self.date
    }

    /// `getHours()`.
    pub fn hours(&self) -> f64 {
        self.hours
    }

    /// `setHours()`.
    pub fn set_hours(&mut self, hours: f64) {
        self.hours = hours;
    }

    /// `getJob().getID()`.
    pub fn job_id(&self) -> JobId {
        self.job_id
    }

    /// `getEarningType().getID()`, if one was found.
    pub fn earning_type_id(&self) -> Option<EarningTypeId> {
        self.earning_type_id
    }
}
