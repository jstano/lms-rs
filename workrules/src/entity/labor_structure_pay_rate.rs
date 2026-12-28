//! Port of `com.unifocus.watson.server.hibernate.entity.AssignmentPayRate`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/hibernate/entity/AssignmentPayRate.java`.
//!
//! One dated rate on a job: `Assignment.getEffectiveHourlyPayRate` picks the
//! latest of these on or before a date, walking up the parent-assignment chain
//! when the job itself has none. The Java entity also carries a tip rate and a
//! minimum wage, effective the same way; the tip rate comes across (the
//! under-reported-tips rule reads it), the minimum wage does not.

use joda_rs::LocalDate;

/// A job's hourly rate as of some date. `AssignmentPayRate`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaborStructurePayRate {
    effective_date: LocalDate,
    hourly_rate: f64,
    tip_rate: f64,
}

impl LaborStructurePayRate {
    /// Build a pay rate.
    pub fn new(effective_date: LocalDate, hourly_rate: f64) -> Self {
        Self {
            effective_date,
            hourly_rate,
            tip_rate: 0.0,
        }
    }

    /// Set the tip rate. `setTipRate()`.
    #[must_use]
    pub fn with_tip_rate(mut self, tip_rate: f64) -> Self {
        self.tip_rate = tip_rate;
        self
    }

    /// `getTipRate()`.
    pub fn tip_rate(&self) -> f64 {
        self.tip_rate
    }

    /// `getEffectiveDate()`.
    pub fn effective_date(&self) -> LocalDate {
        self.effective_date
    }

    /// `getHourlyRate()`.
    pub fn hourly_rate(&self) -> f64 {
        self.hourly_rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pay_rate_carries_its_date_and_rate() {
        let rate = LaborStructurePayRate::new(LocalDate::of(1999, 1, 1), 6.5);
        assert_eq!(rate.effective_date(), LocalDate::of(1999, 1, 1));
        assert_eq!(rate.hourly_rate(), 6.5);
    }
}
