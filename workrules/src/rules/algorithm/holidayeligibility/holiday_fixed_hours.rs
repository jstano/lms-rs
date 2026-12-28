//! `HolidayFixedHoursRuleImpl`: pays a fixed number of hours.

use ids::EmployeeId;
use super::before_and_after::has_worked;
use super::config::{FIXED_HOURS, HolidayFixedHoursRuleConfig, NOT_ELIGIBLE_IF_CALLIN_ABSENT};
use super::util::{self, EARNING};
use super::{
    HolidayEligibilityRule, HolidayEligibilityServices, employee_of, record_earning_and_flags,
    record_hours,
};
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `HolidayFixedHoursRuleImpl`.
pub struct HolidayFixedHoursRule;

impl HolidayEligibilityRule for HolidayFixedHoursRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&HolidayFixedHoursRuleConfig.default_values());
        let employee = employee_of(dataset);
        let earning_id = params.id_at(EARNING);
        record_earning_and_flags(eligibility, &params);
        record_hours(services, eligibility, dataset, employee, holiday, &params);

        // A missing earning type is a null dereference in Java (divergence 156).
        let pay_at_least_min_wage = earning_id
            .and_then(|id| services.earning_types.find_by_id(id))
            .is_some_and(|t| t.pay_at_least_min_wage());
        eligibility.rate = util::rate_given_factor(
            employee,
            holiday.holiday_date(),
            params.double_at(util::RATE_FACTOR),
            &params,
            pay_at_least_min_wage,
            services.min_wage,
        );

        let mut eligible_hours =
            if has_worked(holiday.holiday_date(), dataset, &params, services.clock)
                && util::valid_based_on_worked_eligibility_and_avg_hours(
                    eligibility.hours_worked,
                    eligibility.avg_day,
                    &params,
                )
            {
                params.double_at(FIXED_HOURS)
            } else {
                0.0
            };
        if has_approved_absent_call_in(&params, eligible_hours, employee.id(), holiday, services) {
            eligible_hours = 0.0;
        }
        eligibility.eligible_hours = eligible_hours;
    }
}

/// `hasApprovedAbsentCallIn`: with `notEligibleIfCallInAbsent`, an approved
/// absence call-in for a shift on the holiday cancels pay that was due.
fn has_approved_absent_call_in(
    params: &RuleParams,
    eligible_hours: f64,
    employee_id: EmployeeId,
    holiday: &Holiday,
    services: &HolidayEligibilityServices<'_>,
) -> bool {
    params.bool_at(NOT_ELIGIBLE_IF_CALLIN_ABSENT)
        && eligible_hours > 0.0
        && services
            .call_ins
            .has_approved_absence_call_in(employee_id, holiday.holiday_date())
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeShiftId, HolidayId, HolidayTypeId, JobId, PropertyId};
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
        ("fixedHours", "7.5"),
        ("rateFactor", "1"),
    ];

    #[test]
    fn pays_the_fixed_hours_when_eligible() {
        let fakes = Fakes::new();
        let mut out = EmployeeHolidayEligibility::default();
        HolidayFixedHoursRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(BASE),
        );
        assert_eq!(out.eligible_hours, 7.5);
        assert_eq!(out.earning_type_id, Some(EarningTypeId::from_u128(5)));
        // Not worked, but eligible only if worked.
        HolidayFixedHoursRule.execute(
            &fakes.services(),
            &mut out,
            &card(0.0),
            &holiday(),
            &params(BASE),
        );
        assert_eq!(out.eligible_hours, 0.0);
    }

    #[test]
    fn minimum_wage_applies_only_if_the_earning_type_says_so() {
        use crate::common::enums::earn_type::EarnType;
        use crate::common::enums::uom::UOM;
        use crate::entity::earning_type::EarningType;
        let mut fakes = Fakes::new();
        fakes.min_wage = 25.0;
        let run = |fakes: &Fakes| {
            let mut out = EmployeeHolidayEligibility::default();
            HolidayFixedHoursRule.execute(
                &fakes.services(),
                &mut out,
                &card(3.0),
                &holiday(),
                &params(BASE),
            );
            out.rate
        };
        fakes.earning_type = Some(
            EarningType::new(EarningTypeId::from_u128(5), PropertyId::from_u128(1), "Hol", EarnType::Regular, UOM::Hours)
                .with_flags(true, false, false, false),
        );
        assert_eq!(run(&fakes), 25.0);
        fakes.earning_type = Some(EarningType::new(EarningTypeId::from_u128(5), PropertyId::from_u128(1), "Hol", EarnType::Regular, UOM::Hours));
        assert_eq!(run(&fakes), 20.0);
        fakes.earning_type = None;
        assert_eq!(run(&fakes), 20.0);
    }

    #[test]
    fn an_approved_absence_call_in_cancels_the_pay_only_when_asked() {
        let mut fakes = Fakes::new();
        fakes.call_in = true;
        let mut out = EmployeeHolidayEligibility::default();
        HolidayFixedHoursRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(BASE),
        );
        assert_eq!(out.eligible_hours, 7.5);
        let mut p = params(BASE);
        p.set(NOT_ELIGIBLE_IF_CALLIN_ABSENT, "true");
        HolidayFixedHoursRule.execute(&fakes.services(), &mut out, &card(3.0), &holiday(), &p);
        assert_eq!(out.eligible_hours, 0.0);
        fakes.call_in = false;
        HolidayFixedHoursRule.execute(&fakes.services(), &mut out, &card(3.0), &holiday(), &p);
        assert_eq!(out.eligible_hours, 7.5);
    }
}
