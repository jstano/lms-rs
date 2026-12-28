//! `AvgWeeklyHoursRuleImpl`: pays according to a table keyed on the employee's
//! average weekly hours over the last N weeks.

use super::config::*;
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::common::json_range_array::value_from_json_range;
use crate::common::numbers::round_hours;
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `AvgWeeklyHoursRuleImpl`.
pub struct AvgWeeklyHoursRule;

impl HolidayEligibilityRule for AvgWeeklyHoursRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&AvgWeeklyHoursRuleConfig.default_values());
        let employee = employee_of(dataset);
        eligibility.fixed_costs = 0.0;
        eligibility.earning_type_id = params.id_at(HOLIDAY_EARNING_PROP);
        eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
        eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);

        let avg_weekly = average_weekly_hours(services, employee, holiday, &params);
        let days = params.int_at(util::DAYS_IN_WORKWEEK);
        eligibility.avg_day = round_hours(round_hours(avg_weekly / f64::from(days)));
        eligibility.hours_worked =
            util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), true);
        eligibility.other_hours = util::other_worked_hours(
            dataset.earnings(),
            holiday.holiday_date(),
            services.earning_types,
        );
        eligibility.rate = util::rate(employee, holiday.holiday_date(), &params, services.min_wage);
        eligibility.eligible_hours =
            if util::valid_based_on_worked(eligibility.hours_worked, &params) {
                value_from_json_range(params.get(PAYMENT_BASIS).unwrap_or(""), avg_weekly)
            } else {
                0.0
            };
    }
}

/// `calcAvgWeeklyHours`: hours in the last `weeksBack` weeks, per week.
fn average_weekly_hours(
    services: &HolidayEligibilityServices<'_>,
    employee: &crate::entity::employee::Employee,
    holiday: &Holiday,
    params: &RuleParams,
) -> f64 {
    let weeks_back = params.int_at(WEEKS_BACK);
    let include_ot = params.bool_at(util::INCLUDE_OT);
    let period = super::last_x_days_period(services, employee, params, holiday, weeks_back * 7);
    let total = match &period {
        Some(period) => {
            let hours = services.holiday_data.load_holiday_eligibility_hours(
                employee.id(),
                period,
                services.property_ids,
            );
            let inside: Vec<_> = hours
                .into_iter()
                .filter(|h| period.contains_date(h.hrs_date))
                .collect();
            super::total_hours(&inside, include_ot)
        }
        None => 0.0,
    };
    round_hours(round_hours(total / f64::from(weeks_back)))
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeId, EmployeeShiftId, HolidayId, HolidayTypeId, JobId, PropertyId};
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
    fn hrs(day: i32, h: f64) -> HolidayEligibilityHours {
        HolidayEligibilityHours::new(LocalDate::of(2024, 3, day), h, h, 0.0, 0.0)
    }
    /// A worker who put in `hours` on the holiday at the given regular rate.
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
        .with_reg_hours(hours)
        .with_reg_rate(30.0);
        TimeCardData::new()
            .with_employee(worker(20.0))
            .with_shifts(vec![shift])
    }

    fn base() -> Vec<(&'static str, &'static str)> {
        vec![
            (HOLIDAY_EARNING_PROP, "00000000-0000-0000-0000-000000000005"),
            ("weeksBack", "4"),
            ("startCalculationFrom", "PD"),
            ("paymentBasis", "[[0,20,4],[20.01,100,8]]"),
            ("rateFactor", "1"),
        ]
    }

    #[test]
    fn the_payment_basis_maps_average_weekly_hours_to_paid_hours() {
        let mut fakes = Fakes::new();
        // Last 28 days before 3/20 are 2/21-3/19; 3/5 and 3/12 are inside, 2/10 is not.
        fakes.hours = vec![
            hrs(5, 60.0),
            hrs(12, 60.0),
            HolidayEligibilityHours::new(LocalDate::of(2024, 2, 10), 99.0, 99.0, 0.0, 0.0),
        ];
        let mut out = EmployeeHolidayEligibility::default();
        AvgWeeklyHoursRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&base()),
        );
        // 120h / 4 weeks = 30 -> second band.
        assert_eq!(out.eligible_hours, 8.0);
        assert_eq!(out.avg_day, 6.0);
        assert_eq!(out.earning_type_id, Some(EarningTypeId::from_u128(5)));
        assert!(out.eligible_worked && out.eligible_not_worked);
        assert_eq!(out.rate, 20.0);
        assert_eq!(out.fixed_costs, 0.0);
    }

    #[test]
    fn a_light_history_falls_in_the_first_band() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(5, 40.0)];
        let mut out = EmployeeHolidayEligibility::default();
        AvgWeeklyHoursRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 4.0);
        assert_eq!(out.avg_day, 2.0);
    }

    #[test]
    fn eligibility_follows_the_worked_flags() {
        let fakes = Fakes::new();
        let mut out = EmployeeHolidayEligibility::default();
        let mut p = base();
        p.push(("eligibleWorked", "false"));
        AvgWeeklyHoursRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.eligible_hours, 0.0);
        // Not worked, eligible if not worked: an empty history is in the first band.
        AvgWeeklyHoursRule.execute(
            &fakes.services(),
            &mut out,
            &card(0.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 4.0);
    }
}
