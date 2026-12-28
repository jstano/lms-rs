//! `HolidayNetMinMaxHrsWorkedRuleImpl`: pays the hours worked on the holiday, but
//! only to employees whose hours over a look-back window fall inside a band.

use super::before_and_after::has_worked;
use super::config::*;
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::common::numbers::{round_currency, round_hours};
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `HolidayNetMinMaxHrsWorkedRuleImpl`.
pub struct HolidayNetMinMaxHrsWorkedRule;

impl HolidayEligibilityRule for HolidayNetMinMaxHrsWorkedRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let mut params = params.fixed(&HolidayNetMinMaxHrsWorkedRuleConfig.default_values());
        let employee = employee_of(dataset);
        eligibility.earning_type_id = params.id_at(util::EARNING);
        // The rule pays only for hours worked, whatever the item says.
        params.set(util::ELIGIBLE_WORKED, "true");
        eligibility.eligible_worked = true;
        params.set(util::ELIGIBLE_NOT_WORKED, "false");
        eligibility.eligible_not_worked = false;
        eligibility.fixed_costs = 0.0;

        let (avg_day, window_hours) =
            super::average_day_with_hours(services, employee, &params, holiday);
        eligibility.avg_day = avg_day;
        let include_ot = params.bool_at(util::INCLUDE_OT);
        let worked =
            util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), include_ot);
        eligibility.hours_worked = worked;
        eligibility.other_hours = util::other_worked_hours(
            dataset.earnings(),
            holiday.holiday_date(),
            services.earning_types,
        );

        // Unless every test passes, hours and rate are left as they were.
        let in_window = super::total_hours(&window_hours, include_ot);
        if util::valid_based_on_worked(worked, &params)
            && has_worked(holiday.holiday_date(), dataset, &params, services.clock)
            && in_window >= params.double_at(MIN_HRS_WORKED)
            && in_window <= params.double_at(MAX_HRS_WORKED)
        {
            eligibility.eligible_hours = worked
                .max(params.double_at(util::MIN_HRS_PAID))
                .min(params.double_at(util::MAX_HRS_PAID));
            eligibility.rate = blended_or_home_rate(services, dataset, holiday, &params);
        }
    }
}

/// `setBlendedRate`: with `payAtRateWorked`, the day's own average regular rate
/// (floored at the home job's minimum wage); otherwise the home-job rate.
fn blended_or_home_rate(
    services: &HolidayEligibilityServices<'_>,
    dataset: &dyn TimeCard,
    holiday: &Holiday,
    params: &RuleParams,
) -> f64 {
    let employee = employee_of(dataset);
    let factor = params.double_at(PRIMARY_FACTOR);
    if !params.bool_at(PAY_AT_RATE_WORKED) {
        return util::rate_given_factor(
            employee,
            holiday.holiday_date(),
            factor,
            params,
            true,
            services.min_wage,
        );
    }
    let (mut dollars, mut net_hours) = (0.0, 0.0);
    for shift in dataset.shifts_for_day(holiday.holiday_date()) {
        let shift_dollars = round_currency(shift.reg_rate() * shift.net_hours());
        dollars = round_currency(dollars + shift_dollars);
        net_hours = round_hours(net_hours + shift.net_hours());
    }
    let blended = if net_hours == 0.0 {
        0.0
    } else {
        round_currency(dollars / net_hours)
    };
    let min_wage = employee
        .home_employee_job_status(holiday.holiday_date())
        .map_or(0.0, |status| {
            services.min_wage.min_wage(
                employee.property_id(),
                Some(status.job_id()),
                holiday.holiday_date(),
            )
        });
    // Rounded as *hours* (two places) in Java, not as currency.
    round_hours(blended.max(min_wage) * factor)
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
    fn hrs(day: i32, h: f64) -> HolidayEligibilityHours {
        HolidayEligibilityHours::new(LocalDate::of(2024, 3, day), h, h, 0.0, 0.0)
    }
    /// A worker who put in `hours` on the holiday at a regular rate of 30.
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
            ("startCalculationFrom", "PD"),
            ("avgDayCalcPeriod", "LASTX"),
            ("lastXDaysValue", "14"),
            ("minHrsPaid", "4"),
            ("maxHrsPaid", "8"),
            ("minHrsWorked", "10"),
            ("maxHrsWorked", "100"),
            ("workPriorSchedule", "false"),
            ("workFollowingSchedule", "false"),
            ("primaryFactor", "1.5"),
        ]
    }

    #[test]
    fn pays_the_hours_worked_when_the_window_hours_are_in_the_band() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(5, 20.0), hrs(12, 20.0)];
        let mut out = EmployeeHolidayEligibility::default();
        HolidayNetMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(6.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 6.0);
        assert_eq!(out.rate, 30.0);
        assert!(out.eligible_worked && !out.eligible_not_worked);
        // Under the minimum: hours raised, over the maximum: capped.
        HolidayNetMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(2.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 4.0);
        HolidayNetMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(11.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 8.0);
    }

    #[test]
    fn a_failed_test_leaves_hours_and_rate_untouched() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(5, 3.0)];
        let mut out = EmployeeHolidayEligibility {
            eligible_hours: 99.0,
            rate: 99.0,
            ..Default::default()
        };
        HolidayNetMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(6.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!((out.eligible_hours, out.rate), (99.0, 99.0));
        assert_eq!(out.hours_worked, 6.0, "figures are still recorded");
    }

    #[test]
    fn nothing_is_paid_when_the_holiday_was_not_worked() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(5, 20.0)];
        let mut out = EmployeeHolidayEligibility::default();
        // Even if the item says eligibleNotWorked, the rule overrides it.
        let mut p = base();
        p.push(("eligibleNotWorked", "true"));
        HolidayNetMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(0.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.eligible_hours, 0.0);
        assert!(!out.eligible_not_worked);
    }

    #[test]
    fn pay_at_rate_worked_blends_the_days_regular_rates() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(5, 20.0)];
        let mut p = base();
        p.push(("payAtRateWorked", "true"));
        let mut out = EmployeeHolidayEligibility::default();
        HolidayNetMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(6.0),
            &holiday(),
            &params(&p),
        );
        // Shift regular rate 30 beats the home job's 20: 30 * 1.5.
        assert_eq!(out.rate, 45.0);
        fakes.min_wage = 40.0;
        HolidayNetMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(6.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(
            out.rate, 60.0,
            "floored at the minimum wage before the factor"
        );
    }
}
