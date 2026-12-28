//! `MinMonthlyHrsRuleImpl`: pays the average day to employees who worked at least
//! a minimum number of hours in each of the last N full months.

use super::config::*;
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::common::dates::months_between;
use crate::common::numbers::round_hours;
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;
use date_range_rs::DateRange;
use joda_rs::LocalDate;
use std::collections::HashSet;

/// `MinMonthlyHrsRuleImpl`.
pub struct MinMonthlyHrsRule;

impl HolidayEligibilityRule for MinMonthlyHrsRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&MinMonthlyHrsRuleConfig.default_values());
        let employee = employee_of(dataset);
        let last_x = params.int_at(LAST_X_MONTHS);
        let period = months_period(holiday.holiday_date(), last_x);
        let include_ot = params.bool_at(util::INCLUDE_OT);

        let hours = services.holiday_data.load_holiday_eligibility_hours(
            employee.id(),
            &period,
            services.property_ids,
        );
        let mut monthly = vec![0.0; last_x.max(0) as usize];
        let mut dates_worked: HashSet<LocalDate> = HashSet::new();
        for h in hours.iter().filter(|h| period.contains_date(h.hrs_date)) {
            let month = months_between(period.start_date(), h.hrs_date) as usize;
            let add = if include_ot { h.net_hours } else { h.reg_hours }.unwrap_or(0.0);
            monthly[month] = round_hours(monthly[month] + add);
            dates_worked.insert(h.hrs_date);
        }

        eligibility.earning_type_id = params.id_at(util::EARNING);
        eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);
        eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
        eligibility.avg_day = average_day(&params, &monthly, dates_worked.len());
        let worked = util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), true);
        eligibility.hours_worked = worked;
        eligibility.other_hours = util::other_worked_hours(
            dataset.earnings(),
            holiday.holiday_date(),
            services.earning_types,
        );
        let min_monthly = params.double_at(MIN_MONTHLY_HRS);
        eligibility.eligible_hours = if util::valid_based_on_worked_eligibility_and_avg_hours(
            worked,
            eligibility.avg_day,
            &params,
        ) && monthly.iter().all(|hours| *hours >= min_monthly)
        {
            util::hours_between_min_and_max_paid(eligibility.avg_day, &params)
        } else {
            0.0
        };
        eligibility.rate = util::rate(employee, holiday.holiday_date(), &params, services.min_wage);
    }
}

/// `getPeriodToAverage(holidayDate, params)`: the `last_x` whole months before the
/// holiday's month — from the first of the month `last_x` back to the last day of
/// the month before.
fn months_period(holiday_date: LocalDate, last_x: i32) -> DateRange {
    let first = holiday_date.minus_months(last_x);
    let start = first.with_day_of_month(1);
    let prior = holiday_date.minus_months(1);
    let end = prior.with_day_of_month(prior.length_of_month());
    DateRange::new(start, end)
}

/// `calcAvgDay`: total hours over distinct days worked, capped.
fn average_day(params: &RuleParams, monthly: &[f64], dates_worked: usize) -> f64 {
    let total = monthly
        .iter()
        .fold(0.0, |total, hours| round_hours(total + hours));
    let average = if dates_worked > 0 {
        round_hours(total / dates_worked as f64)
    } else {
        0.0
    };
    let cap = params.double_at(util::AVG_HRS_CAP);
    if average > cap { cap } else { average }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeShiftId, HolidayId, HolidayTypeId, JobId, PropertyId};
    use super::super::hours::HolidayEligibilityHours;
    use super::super::no_holiday::test_support::{Fakes, worker};
    use super::*;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::time_card::TimeCardData;
    use joda_rs::LocalDate;

    fn holiday() -> Holiday {
        Holiday::new(HolidayId::from_u128(1), PropertyId::from_u128(1), LocalDate::of(2024, 3, 20), "h", HolidayTypeId::from_u128(1))
    }
    fn params(pairs: &[(&str, &str)]) -> RuleParams {
        let mut p = RuleParams::new();
        for (k, v) in pairs {
            p.set(*k, *v);
        }
        p
    }
    /// A worker (hourly rate 20) who put in `hours` on the holiday.
    fn card(hours: f64) -> TimeCardData {
        let shift = EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(7),
            JobId::from_u128(3),
            LocalDate::of(2024, 3, 20),
            ShiftType::Actual,
            Vec::new(),
        )
        .with_net_hours(hours)
        .with_reg_hours(hours);
        TimeCardData::new()
            .with_employee(worker(20.0))
            .with_shifts(vec![shift])
    }

    fn base() -> Vec<(&'static str, &'static str)> {
        vec![
            ("earning", "00000000-0000-0000-0000-000000000005"),
            ("eligibleWorked", "true"),
            ("lastXMonths", "3"),
            ("minMonthlyHrs", "10"),
            ("maxHrsPaid", "8"),
            ("rateFactor", "1"),
        ]
    }
    fn dh(m: i32, d: i32, h: f64) -> HolidayEligibilityHours {
        // December belongs to the window's first year, 2023.
        let year = if m == 12 || m == 11 { 2023 } else { 2024 };
        HolidayEligibilityHours::new(LocalDate::of(year, m, d), h, h, 0.0, 0.0)
    }

    #[test]
    fn the_window_is_the_whole_months_before_the_holidays_month() {
        let p = months_period(LocalDate::of(2024, 3, 20), 3);
        assert_eq!(
            (p.start_date(), p.end_date()),
            (LocalDate::of(2023, 12, 1), LocalDate::of(2024, 2, 29))
        );
        let p = months_period(LocalDate::of(2024, 3, 31), 1);
        assert_eq!(
            (p.start_date(), p.end_date()),
            (LocalDate::of(2024, 2, 1), LocalDate::of(2024, 2, 29))
        );
    }

    #[test]
    fn pays_the_average_day_when_every_month_meets_the_minimum() {
        let mut fakes = Fakes::new();
        // Three months, two worked days each: 12h, 12h, 12h over 6 dates = 6/day.
        fakes.hours = vec![
            dh(12, 4, 6.0),
            dh(12, 5, 6.0),
            dh(1, 8, 6.0),
            dh(1, 9, 6.0),
            dh(2, 6, 6.0),
            dh(2, 7, 6.0),
        ];
        let mut out = EmployeeHolidayEligibility::default();
        MinMonthlyHrsRule.execute(
            &fakes.services(),
            &mut out,
            &card(5.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.avg_day, 6.0);
        assert_eq!(out.eligible_hours, 6.0);
        assert_eq!(out.rate, 20.0);
    }

    #[test]
    fn one_short_month_disqualifies() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![dh(12, 4, 12.0), dh(1, 8, 12.0), dh(2, 6, 9.0)];
        let mut out = EmployeeHolidayEligibility::default();
        MinMonthlyHrsRule.execute(
            &fakes.services(),
            &mut out,
            &card(5.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 0.0);
        assert_eq!(out.avg_day, 11.0, "the average is still recorded");
    }

    #[test]
    fn hours_outside_the_window_are_ignored_and_the_average_is_capped() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![
            dh(11, 30, 50.0),
            dh(12, 4, 40.0),
            dh(1, 8, 40.0),
            dh(2, 6, 40.0),
            dh(3, 1, 50.0),
        ];
        let mut out = EmployeeHolidayEligibility::default();
        let mut p = base();
        p.push(("maxAvgHrs", "20"));
        MinMonthlyHrsRule.execute(
            &fakes.services(),
            &mut out,
            &card(5.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.avg_day, 12.0, "40h/day capped at avgHrsCap");
    }
}
