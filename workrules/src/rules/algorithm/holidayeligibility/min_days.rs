//! `MinDaysRuleImpl`: pays the average day, but only to employees with pay on at
//! least N days in a look-back window.

use super::before_and_after::has_worked;
use super::config::*;
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `MinDaysRuleImpl`.
pub struct MinDaysRule;

impl HolidayEligibilityRule for MinDaysRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&MinDaysRuleConfig.default_values());
        let employee = employee_of(dataset);
        eligibility.earning_type_id = params.id_at(HOLIDAY_EARNING_PROP);
        eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
        eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);
        eligibility.fixed_costs = 0.0;
        eligibility.avg_day = super::average_day(services, employee, &params, holiday);
        let worked = util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), true);
        eligibility.hours_worked = worked;
        eligibility.other_hours = util::other_worked_hours(
            dataset.earnings(),
            holiday.holiday_date(),
            services.earning_types,
        );

        eligibility.eligible_hours =
            if has_worked(holiday.holiday_date(), dataset, &params, services.clock) {
                let mut hours = 0.0;
                if util::valid_based_on_worked(worked, &params) {
                    let range = super::last_x_days_period(
                        services,
                        employee,
                        &params,
                        holiday,
                        params.int_at(MIN_DAYS_PAID_DAY_RANGE),
                    );
                    // No window means no days (Java queries with a null range).
                    let days = range.map_or(0, |range| {
                        services
                            .holiday_data
                            .number_dates_of_holiday_eligibility(employee.id(), &range)
                    });
                    if days >= params.int_at(MIN_DAYS_PAID) {
                        hours = eligibility.avg_day;
                    }
                }
                // Clamped even when nothing was earned, so a minimum paid applies.
                util::hours_between_min_and_max_paid(hours, &params)
            } else {
                0.0
            };
        eligibility.rate = util::rate(employee, holiday.holiday_date(), &params, services.min_wage);
    }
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
    /// A day in March 2024 with `h` hours and `d` dollars.
    fn day(day: i32, h: f64, d: f64) -> HolidayEligibilityHours {
        HolidayEligibilityHours::new(LocalDate::of(2024, 3, day), h, h, d, d)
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
            ("holidayEarning", "00000000-0000-0000-0000-000000000005"),
            ("startCalculationFrom", "PD"),
            ("avgDayCalcPeriod", "LASTX"),
            ("lastXDaysValue", "14"),
            ("minDaysPaid", "10"),
            ("minDaysPaidRng", "30"),
            ("minHrsPaid", "0"),
            ("maxHrsPaid", "8"),
        ]
    }

    #[test]
    fn pays_the_average_day_with_enough_paid_days() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![day(12, 20.0, 0.0)];
        fakes.eligible_dates = 10;
        let mut out = EmployeeHolidayEligibility::default();
        MinDaysRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.avg_day, 2.0);
        assert_eq!(out.eligible_hours, 2.0);
        assert_eq!(out.rate, 20.0);
        fakes.eligible_dates = 9;
        MinDaysRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 0.0);
    }

    #[test]
    fn the_paid_hours_minimum_applies_even_to_an_ineligible_day() {
        let mut fakes = Fakes::new();
        fakes.eligible_dates = 0;
        let mut p = base();
        p.push(("minHrsPaid", "4"));
        let mut out = EmployeeHolidayEligibility::default();
        MinDaysRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.eligible_hours, 4.0);
        // Not worked and eligible only if worked: no clamp, since nothing is checked.
        p.push(("eligibleWorked", "false"));
        MinDaysRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.eligible_hours, 4.0);
    }
}
