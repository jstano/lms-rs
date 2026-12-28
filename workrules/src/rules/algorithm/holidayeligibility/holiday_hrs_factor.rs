//! `HolidayHrsFactorHolidayRuleImpl`: pays the hours worked on the holiday, clamped to the paid-hours bounds.

use super::before_and_after::has_worked;
use super::config::HolidayHrsFactorHolidayRuleConfig;
use super::util;
use super::{
    HolidayEligibilityRule, HolidayEligibilityServices, employee_of, record_earning_and_flags,
    record_hours,
};
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `HolidayHrsFactorHolidayRuleImpl`.
pub struct HolidayHrsFactorHolidayRule;

impl HolidayEligibilityRule for HolidayHrsFactorHolidayRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&HolidayHrsFactorHolidayRuleConfig.default_values());
        let employee = employee_of(dataset);
        record_earning_and_flags(eligibility, &params);
        record_hours(services, eligibility, dataset, employee, holiday, &params);
        eligibility.rate = util::rate(employee, holiday.holiday_date(), &params, services.min_wage);
        eligibility.eligible_hours =
            if has_worked(holiday.holiday_date(), dataset, &params, services.clock)
                && util::valid_based_on_worked_eligibility_and_avg_hours(
                    eligibility.hours_worked,
                    eligibility.avg_day,
                    &params,
                )
            {
                // The *hours worked* are clamped, not the average day.
                util::hours_between_min_and_max_paid(eligibility.hours_worked, &params)
            } else {
                0.0
            };
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeShiftId, HolidayId, HolidayTypeId, JobId, PropertyId};
    use super::super::no_holiday::test_support::{Fakes, worker};
    use super::util::EARNING;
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
    /// A worker who put in `hours` on the holiday.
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

    const BASE: &[(&str, &str)] = &[
        (EARNING, "00000000-0000-0000-0000-000000000005"),
        ("eligibleWorked", "true"),
        ("minHrsPaid", "4"),
        ("maxHrsPaid", "8"),
        ("rateFactor", "0.5"),
    ];

    #[test]
    fn hours_worked_are_clamped_not_the_average() {
        let fakes = Fakes::new();
        let run = |hours: f64| {
            let mut out = EmployeeHolidayEligibility::default();
            HolidayHrsFactorHolidayRule.execute(
                &fakes.services(),
                &mut out,
                &card(hours),
                &holiday(),
                &params(BASE),
            );
            out
        };
        assert_eq!(run(2.0).eligible_hours, 4.0);
        assert_eq!(run(6.0).eligible_hours, 6.0);
        assert_eq!(run(11.0).eligible_hours, 8.0);
        assert_eq!(run(6.0).rate, 10.0);
    }

    #[test]
    fn the_before_and_after_check_can_zero_the_hours() {
        let fakes = Fakes::new();
        // A schedule before the holiday that was never worked.
        let missed = EmployeeShift::test(
            EmployeeShiftId::from_u128(2),
            EmployeeId::from_u128(7),
            JobId::from_u128(3),
            LocalDate::of(2024, 3, 19),
            ShiftType::Schedule,
            Vec::new(),
        );
        let tc = card(6.0).with_schedules(vec![missed]);
        let mut p = params(BASE);
        p.set("workPriorSchedule", "true");
        let mut out = EmployeeHolidayEligibility::default();
        HolidayHrsFactorHolidayRule.execute(&fakes.services(), &mut out, &tc, &holiday(), &p);
        assert_eq!(out.eligible_hours, 0.0);
        assert_eq!(out.hours_worked, 6.0);
    }
}
