//! `AvgHrsWithBeforeAndAfterRuleImpl`: the average day, if the employee worked the
//! shifts around the holiday, clamped to the paid-hours bounds.

use super::before_and_after::has_worked;
use super::config::*;
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::common::json_ids::ids_for_key;
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `AvgHrsWithBeforeAndAfterRuleImpl`.
pub struct AvgHrsWithBeforeAndAfterRule;

impl HolidayEligibilityRule for AvgHrsWithBeforeAndAfterRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&AvgHrsWithBeforeAndAfterRuleConfig.default_values());
        let employee = employee_of(dataset);
        eligibility.earning_type_id = params.id_at(util::EARNING);
        eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);
        eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
        eligibility.fixed_costs = 0.0;

        // The window is the usual one; the hours come from the overload that also
        // counts the listed earning types.
        let other_earnings = ids_for_key(OTHER_EARNINGS, &params);
        let period = super::period_to_average(services, employee, &params, holiday);
        let hours = match &period {
            Some(period) => services
                .holiday_data
                .load_holiday_eligibility_hours_with_other_earnings(
                    employee.id(),
                    period,
                    &other_earnings,
                    services.property_ids,
                ),
            None => Vec::new(),
        };
        eligibility.avg_day =
            util::average_day_calc(&params).calc_average_day(&hours, period.as_ref());
        eligibility.hours_worked =
            util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), true);
        eligibility.other_hours = util::other_worked_hours(
            dataset.earnings(),
            holiday.holiday_date(),
            services.earning_types,
        );

        eligibility.eligible_hours =
            if util::valid_based_on_worked(eligibility.hours_worked, &params)
                && has_worked(holiday.holiday_date(), dataset, &params, services.clock)
            {
                util::hours_between_min_and_max_paid(eligibility.avg_day, &params)
            } else {
                0.0
            };
        eligibility.rate = util::rate_given_factor(
            employee,
            holiday.holiday_date(),
            params.double_at(FACTOR),
            &params,
            true,
            services.min_wage,
        );
    }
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
            ("earning", "00000000-0000-0000-0000-000000000005"),
            ("factor", "1.5"),
            ("minHrsPaid", "2"),
            ("maxHrsPaid", "8"),
            ("workPriorSchedule", "false"),
            ("workFollowingSchedule", "false"),
        ]
    }

    #[test]
    fn other_earnings_hours_count_toward_the_average() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(5, 20.0)];
        fakes.other_hours = vec![(EarningTypeId::from_u128(9), hrs(6, 20.0))];
        let run = |others: &str, fakes: &Fakes| {
            let mut p = base();
            p.push(("otherEarnings", others));
            let mut out = EmployeeHolidayEligibility::default();
            AvgHrsWithBeforeAndAfterRule.execute(
                &fakes.services(),
                &mut out,
                &card(3.0),
                &holiday(),
                &params(&p),
            );
            out
        };
        // 14-day window = 2 weeks; 5-day weeks.
        assert_eq!(run("[]", &fakes).avg_day, 2.0);
        assert_eq!(run("[\"00000000-0000-0000-0000-000000000009\"]", &fakes).avg_day, 4.0);
        assert_eq!(run("[\"00000000-0000-0000-0000-000000000009\"]", &fakes).eligible_hours, 4.0);
        assert_eq!(run("[\"00000000-0000-0000-0000-000000000009\"]", &fakes).rate, 30.0);
    }

    #[test]
    fn the_average_is_clamped_and_gated_by_the_worked_flags() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(5, 5.0)];
        let mut out = EmployeeHolidayEligibility::default();
        AvgHrsWithBeforeAndAfterRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(
            out.eligible_hours, 2.0,
            "average 0.5 is raised to the minimum paid"
        );
        let mut p = base();
        p.push(("eligibleWorked", "false"));
        AvgHrsWithBeforeAndAfterRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.eligible_hours, 0.0);
    }

    #[test]
    fn a_missed_scheduled_shift_before_the_holiday_zeroes_the_pay() {
        let fakes = Fakes::new();
        let missed = EmployeeShift::test(
            EmployeeShiftId::from_u128(2),
            EmployeeId::from_u128(7),
            JobId::from_u128(3),
            LocalDate::of(2024, 3, 19),
            ShiftType::Schedule,
            Vec::new(),
        );
        let tc = card(3.0).with_schedules(vec![missed]);
        let mut p = base();
        p.push(("workPriorSchedule", "true"));
        let mut out = EmployeeHolidayEligibility::default();
        AvgHrsWithBeforeAndAfterRule.execute(
            &fakes.services(),
            &mut out,
            &tc,
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.eligible_hours, 0.0);
    }
}
