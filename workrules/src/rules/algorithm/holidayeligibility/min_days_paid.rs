//! `MinDaysPaidRuleImpl`: pays the hours worked on the holiday (at least a minimum)
//! to employees with pay on enough days, at a two-tier blended rate.

use ids::EarningTypeId;
use super::config::*;
use super::hours::map_dates_to_total_costs;
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::common::json_ids::ids_for_key;
use crate::common::numbers::{round_currency, round_hours};
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `MinDaysPaidRuleImpl`.
pub struct MinDaysPaidRule;

impl HolidayEligibilityRule for MinDaysPaidRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&MinDaysPaidRuleConfig.default_values());
        let employee = employee_of(dataset);
        eligibility.earning_type_id = params.id_at(util::EARNING);
        eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);
        eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
        eligibility.fixed_costs = 0.0;

        eligibility.avg_day = super::average_day(services, employee, &params, holiday);
        let include_ot = params.bool_at(util::INCLUDE_OT);
        let worked =
            util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), include_ot);
        eligibility.hours_worked = worked;
        let other_earnings = ids_for_key(OTHER_PAY, &params);
        eligibility.other_hours = util::other_holiday_hours(
            dataset.earnings(),
            &other_earnings,
            holiday.holiday_date(),
            services.earning_types,
        );

        // Unless every test passes, hours and rate are left as they were.
        if util::valid_based_on_worked(worked, &params) {
            let paid_days = dates_with_pay(
                services,
                employee,
                holiday,
                &params,
                &other_earnings,
                include_ot,
            );
            if paid_days >= params.int_at(MIN_DAYS_PAID) as usize && worked > 0.0 {
                eligibility.eligible_hours = worked.max(params.double_at(util::MIN_HRS_PAID));
                eligibility.rate = blended_rate(
                    services,
                    employee,
                    holiday,
                    &params,
                    eligibility.eligible_hours,
                );
            }
        }
    }
}

/// `getDatesWithPayMap(...).size()`: distinct dates in the averaging window with pay.
fn dates_with_pay(
    services: &HolidayEligibilityServices<'_>,
    employee: &crate::entity::employee::Employee,
    holiday: &Holiday,
    params: &RuleParams,
    other_earnings: &[EarningTypeId],
    include_ot: bool,
) -> usize {
    match super::period_to_average(services, employee, params, holiday) {
        Some(period) => {
            let hours = services
                .holiday_data
                .load_holiday_eligibility_hours_with_other_earnings(
                    employee.id(),
                    &period,
                    other_earnings,
                    services.property_ids,
                );
            map_dates_to_total_costs(include_ot, &hours).len()
        }
        None => 0,
    }
}

/// `setBlendedRate`: hours up to the threshold at the primary factor, the rest at
/// the secondary factor, averaged over all the hours paid.
fn blended_rate(
    services: &HolidayEligibilityServices<'_>,
    employee: &crate::entity::employee::Employee,
    holiday: &Holiday,
    params: &RuleParams,
    eligible_hours: f64,
) -> f64 {
    let date = holiday.holiday_date();
    let primary = util::rate_given_factor(
        employee,
        date,
        params.double_at(PRIMARY_FACTOR),
        params,
        true,
        services.min_wage,
    );
    let threshold = params.double_at(SECONDARY_FACTOR_THRESHOLD);
    if eligible_hours <= threshold {
        return primary;
    }
    let primary_dollars = round_currency(threshold * primary);
    let secondary = util::rate_given_factor(
        employee,
        date,
        params.double_at(SECONDARY_FACTOR),
        params,
        true,
        services.min_wage,
    );
    let secondary_hours = round_hours(eligible_hours - threshold);
    let secondary_dollars = round_currency(secondary_hours * secondary);
    let total = round_currency(primary_dollars + secondary_dollars);
    // Rounded as hours (two places), where the rate above is rounded as currency.
    round_hours(total / eligible_hours)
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
            ("earning", "00000000-0000-0000-0000-000000000005"),
            ("startCalculationFrom", "PD"),
            ("avgDayCalcPeriod", "LASTX"),
            ("lastXDaysValue", "14"),
            ("minDaysPaid", "2"),
            ("minHrsPaid", "6"),
            ("primaryFactor", "1"),
            ("secondaryFactor", "2"),
            ("secondaryFactorThreshold", "8"),
        ]
    }

    #[test]
    fn pays_at_least_the_minimum_hours_at_the_primary_rate() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![day(5, 8.0, 100.0), day(6, 8.0, 100.0)];
        let mut out = EmployeeHolidayEligibility::default();
        MinDaysPaidRule.execute(
            &fakes.services(),
            &mut out,
            &card(4.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 6.0);
        assert_eq!(out.rate, 20.0);
    }

    #[test]
    fn hours_over_the_threshold_blend_in_the_secondary_factor() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![day(12, 8.0, 100.0), day(13, 8.0, 100.0)];
        let mut out = EmployeeHolidayEligibility::default();
        // 10h worked: 8h at 20 + 2h at 40 = 240 over 10h = 24.
        MinDaysPaidRule.execute(
            &fakes.services(),
            &mut out,
            &card(10.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.eligible_hours, 10.0);
        assert_eq!(out.rate, 24.0);
    }

    #[test]
    fn too_few_paid_days_or_no_hours_worked_leave_the_outputs_alone() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![day(12, 8.0, 100.0), day(12, 1.0, 10.0)];
        let mut out = EmployeeHolidayEligibility {
            eligible_hours: 99.0,
            rate: 99.0,
            ..Default::default()
        };
        MinDaysPaidRule.execute(
            &fakes.services(),
            &mut out,
            &card(4.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(
            (out.eligible_hours, out.rate),
            (99.0, 99.0),
            "one distinct date is under two"
        );
        fakes.hours = vec![day(12, 8.0, 100.0), day(13, 8.0, 100.0)];
        let mut p = base();
        p.push(("eligibleWorked", "false"));
        p.push(("eligibleNotWorked", "true"));
        MinDaysPaidRule.execute(
            &fakes.services(),
            &mut out,
            &card(0.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(
            (out.eligible_hours, out.rate),
            (99.0, 99.0),
            "no hours worked pays nothing"
        );
    }

    #[test]
    fn other_pay_earnings_count_toward_the_paid_days() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![day(12, 8.0, 100.0)];
        fakes.other_hours = vec![(EarningTypeId::from_u128(9), day(13, 0.0, 50.0))];
        let run = |others: &str, fakes: &Fakes| {
            let mut p = base();
            p.push(("otherPay", others));
            let mut out = EmployeeHolidayEligibility {
                eligible_hours: 99.0,
                ..Default::default()
            };
            MinDaysPaidRule.execute(
                &fakes.services(),
                &mut out,
                &card(4.0),
                &holiday(),
                &params(&p),
            );
            out.eligible_hours
        };
        assert_eq!(run("[]", &fakes), 99.0);
        assert_eq!(run("[\"00000000-0000-0000-0000-000000000009\"]", &fakes), 6.0);
    }
}
