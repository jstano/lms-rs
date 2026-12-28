//! `holidaycalculationperiod/`: the window a rule averages hours over, and the
//! day that window counts back from.
//!
//! Ground truth: `.../holidayeligibility/holidaycalculationperiod/` and its
//! `startfromcalculator/`.
//!
//! Java reaches the pay period through `employee.getPayGroup()` and the work week
//! through `employee.getProperty()`. Neither entity carries a calendar in Rust,
//! so [`HolidayCalendar`] stands for the two lookups: the pay group's current pay
//! period and the property's current week, from which any other is found by
//! walking (`getDateRangeContainingDate`).

use crate::common::dates::{safe_max_date, start_of_quarter};
use crate::common::enums::holiday_calculation_period_type::HolidayCalculationPeriodType;
use crate::common::enums::start_calculation_from_type::StartCalculationFromType;
use crate::entity::employee::Employee;
use crate::rules::ports::HolidayDataPort;
use date_range_rs::DateRange;
use joda_rs::LocalDate;

/// The pay group's and property's current periods. `PayGroup.currentPayPeriod()`
/// and `Property.getCurrentWeek()`.
#[derive(Debug, Clone, PartialEq)]
pub struct HolidayCalendar {
    current_pay_period: DateRange,
    current_week: DateRange,
}

impl HolidayCalendar {
    /// Build a calendar from the current pay period and current work week.
    pub fn new(current_pay_period: DateRange, current_week: DateRange) -> Self {
        Self {
            current_pay_period,
            current_week,
        }
    }

    /// `PayGroup.getPayPeriodContainingDate(date)`.
    pub fn pay_period_containing(&self, date: LocalDate) -> DateRange {
        self.current_pay_period.range_containing_date(date)
    }

    /// `Property.getWorkWeekForDate(date)`.
    pub fn work_week_for_date(&self, date: LocalDate) -> DateRange {
        self.current_week.range_containing_date(date)
    }
}

/// `HolidayEligibilityStartFromCalculator.calculate`, dispatched on the type as
/// `HolidayEligibilityStartFromCalculatorFactory` does.
pub fn start_from_date(
    start_from: StartCalculationFromType,
    calendar: &HolidayCalendar,
    holiday_date: LocalDate,
) -> LocalDate {
    match start_from {
        StartCalculationFromType::PriorPayPeriod => calendar
            .pay_period_containing(holiday_date)
            .prior()
            .end_date(),
        StartCalculationFromType::PriorDay => holiday_date.minus_days(1),
        StartCalculationFromType::PriorWeek => holiday_date.minus_weeks(1),
        StartCalculationFromType::PriorWorkWeek => {
            calendar.work_week_for_date(holiday_date).prior().end_date()
        }
    }
}

/// `HolidayEligibilityCalculationPeriodCalculator.calculate`: the window for the
/// chosen period type, clipped so it never starts before the hire date.
///
/// `None` is Java's empty `Optional`/null: the hire date falls after the window
/// ends, there is not enough worked history, or (divergence 155) the employee
/// has no hire date, where Java dereferences null.
pub fn calculation_period(
    period_type: HolidayCalculationPeriodType,
    start_from: StartCalculationFromType,
    last_x: i32,
    employee: &Employee,
    calendar: &HolidayCalendar,
    holiday_date: LocalDate,
    data: &dyn HolidayDataPort,
) -> Option<DateRange> {
    let hire_date = employee.hire_date()?;
    let raw = match period_type {
        HolidayCalculationPeriodType::AnniversaryYear => {
            anniversary_year(hire_date, calendar, holiday_date)
        }
        HolidayCalculationPeriodType::Prior2Quarters => {
            prior_two_quarters(hire_date, calendar, holiday_date)
        }
        HolidayCalculationPeriodType::PriorPayPeriod => {
            Some(calendar.pay_period_containing(holiday_date).prior())
        }
        HolidayCalculationPeriodType::LastXDays => {
            let end = start_from_date(start_from, calendar, holiday_date);
            Some(DateRange::new(end.minus_days(i64::from(last_x) - 1), end))
        }
        HolidayCalculationPeriodType::LastXWeeksWorked => {
            last_x_weeks_worked(start_from, last_x, employee, calendar, holiday_date, data)
        }
    }?;
    if hire_date.is_after(raw.end_date()) {
        return None;
    }
    let start = safe_max_date(Some(raw.start_date()), Some(hire_date))?;
    Some(DateRange::new(start, raw.end_date()))
}

fn anniversary_year(
    hire_date: LocalDate,
    calendar: &HolidayCalendar,
    holiday_date: LocalDate,
) -> Option<DateRange> {
    let prior = calendar.pay_period_containing(holiday_date).prior();
    let start = if hire_date.is_after(prior.end_date().minus_years(1)) {
        prior.end_date().minus_years(1)
    } else {
        let anniversary = hire_date.with_year(holiday_date.year());
        if anniversary.is_after(prior.end_date()) {
            anniversary.minus_years(2)
        } else {
            anniversary.minus_years(1)
        }
    };
    Some(DateRange::new(start, start.plus_years(1)))
}

fn prior_two_quarters(
    hire_date: LocalDate,
    calendar: &HolidayCalendar,
    holiday_date: LocalDate,
) -> Option<DateRange> {
    let pay_period = calendar.pay_period_containing(holiday_date);
    let quarter_start = start_of_quarter(pay_period.start_date());
    if hire_date.is_on_or_after(quarter_start) {
        Some(DateRange::new(hire_date, pay_period.prior().end_date()))
    } else {
        Some(DateRange::new(
            quarter_start.minus_months(6),
            quarter_start.minus_days(1),
        ))
    }
}

fn last_x_weeks_worked(
    start_from: StartCalculationFromType,
    last_x: i32,
    employee: &Employee,
    calendar: &HolidayCalendar,
    holiday_date: LocalDate,
    data: &dyn HolidayDataPort,
) -> Option<DateRange> {
    let from = start_from_date(start_from, calendar, holiday_date);
    let week = calendar.work_week_for_date(from);
    let end = if from.is_before(week.end_date()) {
        week.prior().end_date()
    } else {
        from
    };
    let start = data.week_start_of_nth_past_worked_week(employee.id(), last_x, end)?;
    Some(DateRange::new(start, end))
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeId, PropertyId};
    use super::*;
    use crate::rules::ports::EligibleHours;
    use date_range_rs::WeeklyDateRange;

    fn d(y: i32, m: i32, day: i32) -> LocalDate {
        LocalDate::of(y, m, day)
    }

    struct Weeks(Option<LocalDate>);
    impl HolidayDataPort for Weeks {
        fn week_start_of_nth_past_worked_week(
            &self,
            _: EmployeeId,
            _: i32,
            _: LocalDate,
        ) -> Option<LocalDate> {
            self.0
        }
        fn eligible_hours(&self, _: EmployeeId, _: &DateRange) -> Option<EligibleHours> {
            None
        }
        fn load_holiday_eligibility_hours(
            &self,
            _: EmployeeId,
            _: &DateRange,
            _: &[PropertyId],
        ) -> Vec<super::super::hours::HolidayEligibilityHours> {
            Vec::new()
        }
        fn number_dates_of_holiday_eligibility(&self, _: EmployeeId, _: &DateRange) -> i32 {
            0
        }
        fn load_holiday_eligibility_hours_with_other_earnings(
            &self,
            _: EmployeeId,
            _: &DateRange,
            _: &[EarningTypeId],
            _: &[PropertyId],
        ) -> Vec<super::super::hours::HolidayEligibilityHours> {
            Vec::new()
        }
    }

    /// Weeks Mon-Sun; pay periods are the biweekly pair ending 2024-03-17.
    fn calendar() -> HolidayCalendar {
        HolidayCalendar::new(
            DateRange::new(d(2024, 3, 4), d(2024, 3, 17)),
            WeeklyDateRange::with_end_date(d(2024, 3, 17)),
        )
    }

    fn employee(hire: LocalDate) -> Employee {
        Employee::new(EmployeeId::from_u128(7), PropertyId::from_u128(1), "e", Vec::new()).with_dates(Some(hire), None, None)
    }

    #[test]
    fn start_from_variants() {
        let cal = calendar();
        let h = d(2024, 3, 20);
        assert_eq!(
            start_from_date(StartCalculationFromType::PriorDay, &cal, h),
            d(2024, 3, 19)
        );
        assert_eq!(
            start_from_date(StartCalculationFromType::PriorWeek, &cal, h),
            d(2024, 3, 13)
        );
        // Holiday falls in the pay period 3/18-3/31; the prior one ends 3/17.
        assert_eq!(
            start_from_date(StartCalculationFromType::PriorPayPeriod, &cal, h),
            d(2024, 3, 17)
        );
        // Work week 3/18-3/24; prior ends 3/17.
        assert_eq!(
            start_from_date(StartCalculationFromType::PriorWorkWeek, &cal, h),
            d(2024, 3, 17)
        );
    }

    #[test]
    fn prior_pay_period_is_clipped_to_the_hire_date() {
        let cal = calendar();
        let h = d(2024, 3, 20);
        let e = employee(d(2023, 1, 1));
        let p = calculation_period(
            HolidayCalculationPeriodType::PriorPayPeriod,
            StartCalculationFromType::PriorDay,
            0,
            &e,
            &cal,
            h,
            &Weeks(None),
        );
        assert_eq!(p, Some(DateRange::new(d(2024, 3, 4), d(2024, 3, 17))));
        let hired = employee(d(2024, 3, 10));
        let p = calculation_period(
            HolidayCalculationPeriodType::PriorPayPeriod,
            StartCalculationFromType::PriorDay,
            0,
            &hired,
            &cal,
            h,
            &Weeks(None),
        );
        assert_eq!(p, Some(DateRange::new(d(2024, 3, 10), d(2024, 3, 17))));
        let late = employee(d(2024, 3, 18));
        assert_eq!(
            calculation_period(
                HolidayCalculationPeriodType::PriorPayPeriod,
                StartCalculationFromType::PriorDay,
                0,
                &late,
                &cal,
                h,
                &Weeks(None)
            ),
            None
        );
    }

    #[test]
    fn last_x_days_counts_back_from_the_start_day() {
        let p = calculation_period(
            HolidayCalculationPeriodType::LastXDays,
            StartCalculationFromType::PriorDay,
            14,
            &employee(d(2020, 1, 1)),
            &calendar(),
            d(2024, 3, 20),
            &Weeks(None),
        );
        assert_eq!(p, Some(DateRange::new(d(2024, 3, 6), d(2024, 3, 19))));
    }

    #[test]
    fn last_x_weeks_worked_ends_on_the_prior_week_when_the_start_day_is_mid_week() {
        // PriorDay of 3/20 is 3/19, mid-week (3/18-3/24): the window ends 3/17.
        let p = calculation_period(
            HolidayCalculationPeriodType::LastXWeeksWorked,
            StartCalculationFromType::PriorDay,
            4,
            &employee(d(2020, 1, 1)),
            &calendar(),
            d(2024, 3, 20),
            &Weeks(Some(d(2024, 2, 19))),
        );
        assert_eq!(p, Some(DateRange::new(d(2024, 2, 19), d(2024, 3, 17))));
        let none = calculation_period(
            HolidayCalculationPeriodType::LastXWeeksWorked,
            StartCalculationFromType::PriorDay,
            4,
            &employee(d(2020, 1, 1)),
            &calendar(),
            d(2024, 3, 20),
            &Weeks(None),
        );
        assert_eq!(none, None);
    }

    #[test]
    fn prior_two_quarters() {
        let cal = calendar();
        let p = calculation_period(
            HolidayCalculationPeriodType::Prior2Quarters,
            StartCalculationFromType::PriorDay,
            0,
            &employee(d(2020, 1, 1)),
            &cal,
            d(2024, 3, 20),
            &Weeks(None),
        );
        // Holiday pay period 3/18-3/31 starts in Q1 2024: the two quarters before.
        assert_eq!(p, Some(DateRange::new(d(2023, 7, 1), d(2023, 12, 31))));
        // Hired inside the quarter: hire date to the prior pay period's end.
        let p = calculation_period(
            HolidayCalculationPeriodType::Prior2Quarters,
            StartCalculationFromType::PriorDay,
            0,
            &employee(d(2024, 2, 1)),
            &cal,
            d(2024, 3, 20),
            &Weeks(None),
        );
        assert_eq!(p, Some(DateRange::new(d(2024, 2, 1), d(2024, 3, 17))));
    }

    #[test]
    fn anniversary_year() {
        let cal = calendar();
        // Hired long ago on Jun 15; the holiday year's anniversary (2024-06-15)
        // is after the prior pay period's end, so the year starts two years back.
        let p = calculation_period(
            HolidayCalculationPeriodType::AnniversaryYear,
            StartCalculationFromType::PriorDay,
            0,
            &employee(d(2015, 6, 15)),
            &cal,
            d(2024, 3, 20),
            &Weeks(None),
        );
        assert_eq!(p, Some(DateRange::new(d(2022, 6, 15), d(2023, 6, 15))));
        // Anniversary already passed this year: one year back.
        let p = calculation_period(
            HolidayCalculationPeriodType::AnniversaryYear,
            StartCalculationFromType::PriorDay,
            0,
            &employee(d(2015, 1, 10)),
            &cal,
            d(2024, 3, 20),
            &Weeks(None),
        );
        assert_eq!(p, Some(DateRange::new(d(2023, 1, 10), d(2024, 1, 10))));
    }
}
