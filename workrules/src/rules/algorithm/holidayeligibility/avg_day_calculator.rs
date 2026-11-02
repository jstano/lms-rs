//! `AvgDayCalculator`: the average hours worked per working day over a window.
//!
//! Hours are bucketed into weeks counted from the window's start, each week is
//! divided by the typical working days per week, and a trailing partial week is
//! scaled up to a full week before averaging. With `only_weeks_worked`
//! (the `LAST_X_WEEKS_WORKED` window) zero-average weeks are dropped from the
//! mean. The result is capped at `avg_hrs_cap`.

use super::hours::HolidayEligibilityHours;
use crate::common::dates::days_between;
use crate::common::numbers::round_to;
use date_range_rs::DateRange;

/// `AvgDayCalculator`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AvgDayCalculator {
    days_in_work_week: i32,
    include_ot: bool,
    avg_hrs_cap: f64,
    only_weeks_worked: bool,
}

impl AvgDayCalculator {
    /// `new AvgDayCalculator(daysInWorkWeek, includeOT, avgHrsCap, onlyWeeksWorked)`.
    pub fn new(
        days_in_work_week: i32,
        include_ot: bool,
        avg_hrs_cap: f64,
        only_weeks_worked: bool,
    ) -> Self {
        Self {
            days_in_work_week,
            include_ot,
            avg_hrs_cap,
            only_weeks_worked,
        }
    }

    /// `calcAverageDay(hrsList, calcPeriod)`. A missing window answers 0.
    pub fn calc_average_day(
        &self,
        hours: &[HolidayEligibilityHours],
        period: Option<&DateRange>,
    ) -> f64 {
        let Some(period) = period else { return 0.0 };
        let days = f64::from(self.days_in_work_week);
        let span = days_between(period.start_date(), period.end_date()) + 1;
        let weeks = (f64::from(span) / 7.0).ceil() as usize;

        let mut totals = vec![0.0_f64; weeks];
        for h in hours {
            if period.contains_date(h.hrs_date) {
                let week = (days_between(period.start_date(), h.hrs_date) / 7) as usize;
                let add = if self.include_ot {
                    h.net_hours
                } else {
                    h.reg_hours
                }
                .unwrap_or(0.0);
                totals[week] = round_to(totals[week] + add, 2);
            }
        }

        let mut averages: Vec<f64> = totals.iter().map(|t| round_to(t / days, 2)).collect();
        let days_in_last_week = span % 7;
        if days_in_last_week != 0 {
            let last = weeks - 1;
            averages[last] = round_to(totals[last] / f64::from(days_in_last_week) * 7.0 / days, 2);
        }

        let mut total = 0.0;
        let mut eligible_weeks = 0.0;
        for avg in &averages {
            if *avg == 0.0 && self.only_weeks_worked {
                continue;
            }
            total = round_to(total + avg, 2);
            eligible_weeks += 1.0;
        }
        if days_in_last_week != 0 {
            eligible_weeks = (eligible_weeks - 1.0) + f64::from(days_in_last_week) / days;
        }

        let avg_day = round_to(total / eligible_weeks, 2);
        if avg_day > self.avg_hrs_cap {
            self.avg_hrs_cap
        } else {
            avg_day
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use joda_rs::LocalDate;

    fn d(day: i32) -> LocalDate {
        LocalDate::of(2024, 3, day)
    }
    fn hrs(day: i32, h: f64) -> HolidayEligibilityHours {
        HolidayEligibilityHours::new(d(day), h, h, 0.0, 0.0)
    }
    fn range(a: i32, b: i32) -> DateRange {
        DateRange::new(d(a), d(b))
    }

    #[test]
    fn no_window_is_zero() {
        assert_eq!(
            AvgDayCalculator::new(5, false, 12.0, false).calc_average_day(&[], None),
            0.0
        );
    }

    #[test]
    fn two_full_weeks_average_over_the_working_days() {
        // 40h and 20h over two weeks, 5 working days: (8 + 4) / 2 = 6.
        let list = [hrs(1, 40.0), hrs(8, 20.0)];
        let calc = AvgDayCalculator::new(5, false, 12.0, false);
        assert_eq!(calc.calc_average_day(&list, Some(&range(1, 14))), 6.0);
    }

    #[test]
    fn the_cap_wins() {
        let list = [hrs(1, 70.0)];
        let calc = AvgDayCalculator::new(5, false, 8.0, false);
        assert_eq!(calc.calc_average_day(&list, Some(&range(1, 7))), 8.0);
    }

    #[test]
    fn a_partial_last_week_is_scaled_to_a_full_week() {
        // 10 days: week 2 holds 3 days. 40h and 9h; 9/3*7/5 = 4.2; mean over 1 + 3/5 weeks.
        let list = [hrs(1, 40.0), hrs(8, 9.0)];
        let calc = AvgDayCalculator::new(5, false, 12.0, false);
        // averages [8.0, 4.2]; total 12.2; weeks = (2-1) + 0.6 = 1.6 -> 7.625 -> 7.63 (round half up)
        assert_eq!(calc.calc_average_day(&list, Some(&range(1, 10))), 7.63);
    }

    #[test]
    fn only_weeks_worked_drops_empty_weeks() {
        let list = [hrs(1, 40.0)];
        let all = AvgDayCalculator::new(5, false, 12.0, false);
        let worked = AvgDayCalculator::new(5, false, 12.0, true);
        assert_eq!(all.calc_average_day(&list, Some(&range(1, 14))), 4.0);
        assert_eq!(worked.calc_average_day(&list, Some(&range(1, 14))), 8.0);
    }

    #[test]
    fn overtime_is_counted_only_when_included() {
        let list = [HolidayEligibilityHours::new(d(1), 50.0, 40.0, 0.0, 0.0)];
        let reg = AvgDayCalculator::new(5, false, 12.0, false);
        let net = AvgDayCalculator::new(5, true, 12.0, false);
        assert_eq!(reg.calc_average_day(&list, Some(&range(1, 7))), 8.0);
        assert_eq!(net.calc_average_day(&list, Some(&range(1, 7))), 10.0);
    }
}
