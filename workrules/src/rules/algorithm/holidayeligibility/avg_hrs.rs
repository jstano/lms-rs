//! `AvgHrsRuleImpl`: pays the employee's average day, clamped to the paid-hours bounds.

use super::config::AvgHrsRuleConfig;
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

/// `AvgHrsRuleImpl`.
pub struct AvgHrsRule;

impl HolidayEligibilityRule for AvgHrsRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&AvgHrsRuleConfig.default_values());
        let employee = employee_of(dataset);
        record_earning_and_flags(eligibility, &params);
        record_hours(services, eligibility, dataset, employee, holiday, &params);
        eligibility.eligible_hours = if util::valid_based_on_worked_eligibility_and_avg_hours(
            eligibility.hours_worked,
            eligibility.avg_day,
            &params,
        ) {
            util::hours_between_min_and_max_paid(eligibility.avg_day, &params)
        } else {
            0.0
        };
        eligibility.rate = util::rate(employee, holiday.holiday_date(), &params, services.min_wage);
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeId, EmployeeShiftId, HolidayId, HolidayTypeId, JobId, PropertyId};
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

    const WORKED: &[(&str, &str)] = &[
        (EARNING, "00000000-0000-0000-0000-000000000005"),
        ("eligibleWorked", "true"),
        ("minHrsPaid", "4"),
        ("maxHrsPaid", "8"),
        ("rateFactor", "1"),
    ];

    #[test]
    fn average_day_is_paid_when_the_employee_worked() {
        let mut fakes = Fakes::new();
        // Prior pay period 3/4-3/17 = 14 days: 56h in two weeks, 5-day weeks -> 5.6.
        fakes.hours = vec![
            super::super::hours::HolidayEligibilityHours::new(
                LocalDate::of(2024, 3, 5),
                28.0,
                28.0,
                0.0,
                0.0,
            ),
            super::super::hours::HolidayEligibilityHours::new(
                LocalDate::of(2024, 3, 12),
                28.0,
                28.0,
                0.0,
                0.0,
            ),
        ];
        let mut out = EmployeeHolidayEligibility::default();
        AvgHrsRule.execute(
            &fakes.services(),
            &mut out,
            &card(6.0),
            &holiday(),
            &params(WORKED),
        );
        assert_eq!(out.earning_type_id, Some(EarningTypeId::from_u128(5)));
        assert!(out.eligible_worked && !out.eligible_not_worked);
        assert_eq!(out.avg_day, 5.6);
        assert_eq!(out.hours_worked, 6.0);
        assert_eq!(out.eligible_hours, 5.6);
        assert_eq!(out.rate, 20.0);
    }

    #[test]
    fn the_average_is_clamped_up_to_the_minimum_paid() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![super::super::hours::HolidayEligibilityHours::new(
            LocalDate::of(2024, 3, 5),
            10.0,
            10.0,
            0.0,
            0.0,
        )];
        let mut out = EmployeeHolidayEligibility::default();
        AvgHrsRule.execute(
            &fakes.services(),
            &mut out,
            &card(6.0),
            &holiday(),
            &params(WORKED),
        );
        assert_eq!(out.avg_day, 1.0);
        assert_eq!(out.eligible_hours, 4.0);
    }

    #[test]
    fn not_eligible_when_the_worked_flag_does_not_match() {
        let fakes = Fakes::new();
        let mut out = EmployeeHolidayEligibility::default();
        // Eligible only if not worked, but the employee worked.
        let p = params(&[(EARNING, "00000000-0000-0000-0000-000000000005"), ("eligibleNotWorked", "true")]);
        AvgHrsRule.execute(&fakes.services(), &mut out, &card(6.0), &holiday(), &p);
        assert_eq!(out.eligible_hours, 0.0);
        // Did not work: an empty history averages 0, in the 0-12 band, minimum paid 0.
        AvgHrsRule.execute(&fakes.services(), &mut out, &card(0.0), &holiday(), &p);
        assert!(out.eligible_not_worked);
        assert_eq!(out.eligible_hours, 0.0);
    }
}
