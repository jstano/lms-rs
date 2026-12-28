//! `HolidayAvgHrsMinMaxHrsWorkedRuleImpl`: pays the average day, but only to
//! employees whose hours over a look-back window fall inside a band.

use super::before_and_after::has_worked;
use super::config::*;
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `HolidayAvgHrsMinMaxHrsWorkedRuleImpl`.
pub struct HolidayAvgHrsMinMaxHrsWorkedRule;

impl HolidayEligibilityRule for HolidayAvgHrsMinMaxHrsWorkedRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&HolidayAvgHrsMinMaxHrsWorkedRuleConfig.default_values());
        let employee = employee_of(dataset);
        eligibility.earning_type_id = params.id_at(util::EARNING);
        eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
        eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);
        eligibility.fixed_costs = 0.0;

        eligibility.avg_day = super::average_day(services, employee, &params, holiday);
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
        if util::valid_based_on_worked(worked, &params)
            && has_worked(holiday.holiday_date(), dataset, &params, services.clock)
            && hours_in_range_ok(services, employee, holiday, &params)
        {
            eligibility.eligible_hours = eligibility
                .avg_day
                .max(params.double_at(util::MIN_HRS_PAID))
                .min(params.double_at(util::MAX_HRS_PAID));
            eligibility.rate = util::rate_given_factor(
                employee,
                holiday.holiday_date(),
                params.double_at(PRIMARY_FACTOR),
                &params,
                true,
                services.min_wage,
            );
        }
    }
}

/// `hasRequiredHoursInTheHoursWorkedRange`: the hours over the last
/// `minHrsWorkedRange` days sit inside `[minHrsWorked, maxHrsWorked]`. The
/// window is queried afresh and **not** filtered to its dates.
fn hours_in_range_ok(
    services: &HolidayEligibilityServices<'_>,
    employee: &crate::entity::employee::Employee,
    holiday: &Holiday,
    params: &RuleParams,
) -> bool {
    let period = super::last_x_days_period(
        services,
        employee,
        params,
        holiday,
        params.int_at(MIN_HRS_WORKED_RANGE),
    );
    let total = match &period {
        Some(period) => super::total_hours(
            &services.holiday_data.load_holiday_eligibility_hours(
                employee.id(),
                period,
                services.property_ids,
            ),
            params.bool_at(util::INCLUDE_OT),
        ),
        None => 0.0,
    };
    total >= params.double_at(MIN_HRS_WORKED) && total <= params.double_at(MAX_HRS_WORKED)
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
            ("minHrsWorkedRange", "30"),
            ("minHrsPaid", "2"),
            ("maxHrsPaid", "8"),
            ("minHrsWorked", "10"),
            ("maxHrsWorked", "100"),
            ("workPriorSchedule", "false"),
            ("workFollowingSchedule", "false"),
            ("primaryFactor", "1.5"),
        ]
    }

    #[test]
    fn pays_the_average_day_when_the_range_hours_are_in_the_band() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(7, 20.0), hrs(12, 20.0)];
        let mut out = EmployeeHolidayEligibility::default();
        HolidayAvgHrsMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(1.0),
            &holiday(),
            &params(&base()),
        );
        // 40h over 14 days (2 weeks, 5-day weeks) = 4/day.
        assert_eq!(out.avg_day, 4.0);
        assert_eq!(out.eligible_hours, 4.0);
        assert_eq!(out.rate, 30.0);
        assert!(out.eligible_worked && out.eligible_not_worked);
    }

    #[test]
    fn the_range_hours_gate_the_pay() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(12, 6.0)];
        let mut out = EmployeeHolidayEligibility {
            eligible_hours: 99.0,
            rate: 99.0,
            ..Default::default()
        };
        HolidayAvgHrsMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(1.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!((out.eligible_hours, out.rate), (99.0, 99.0));
        assert_eq!(out.avg_day, 0.6);
    }

    #[test]
    fn the_average_is_clamped_to_the_paid_bounds() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![hrs(12, 10.0)];
        let mut out = EmployeeHolidayEligibility::default();
        HolidayAvgHrsMinMaxHrsWorkedRule.execute(
            &fakes.services(),
            &mut out,
            &card(1.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.avg_day, 1.0);
        assert_eq!(out.eligible_hours, 2.0);
    }
}
