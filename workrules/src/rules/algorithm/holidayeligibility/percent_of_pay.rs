//! `PercentOfPayRuleImpl`: pays a percentage of the employee's pay over a window,
//! as a dollar amount for a cost-based earning or as hours at an implied rate.

use super::before_and_after::has_worked;
use super::config::*;
use super::hours::{HolidayEligibilityHours, map_dates_to_total_costs, map_dates_to_total_hours};
use super::util;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of};
use crate::common::json_ids::ids_for_key;
use crate::common::numbers::{CURRENCY_ROUND_PRECISION, round_currency, safe_divide};
use joda_rs::LocalDate;
use std::collections::HashMap;

/// Sum a per-date map in date order, so the floating-point total does not depend
/// on hash order (Java's `HashMap` order is arbitrary, and so is Rust's).
fn sum_by_date(totals: &HashMap<LocalDate, f64>) -> f64 {
    let mut dates: Vec<_> = totals.iter().collect();
    dates.sort_by_key(|(date, _)| **date);
    dates.into_iter().fold(0.0, |sum, (_, value)| sum + value)
}
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `PercentOfPayRuleImpl`.
pub struct PercentOfPayRule;

impl HolidayEligibilityRule for PercentOfPayRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&PercentOfPayRuleConfig.default_values());
        let employee = employee_of(dataset);
        let other_earnings = ids_for_key(OTHER_PAY, &params);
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

        let avg_day = average_day(&params, &hours);
        let worked = util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), true);
        let other_hours = util::other_holiday_hours(
            dataset.earnings(),
            &other_earnings,
            holiday.holiday_date(),
            services.earning_types,
        );
        let fixed_costs = if has_worked(holiday.holiday_date(), dataset, &params, services.clock) {
            fixed_costs(worked, &params, &hours)
        } else {
            0.0
        };

        let earning_id = params.id_at(util::EARNING);
        // A missing earning type is a null dereference in Java (divergence 161).
        let cost_based = earning_id
            .and_then(|id| services.earning_types.find_by_id(id))
            .is_some_and(|t| t.uom().is_cost_based());
        if cost_based {
            eligibility.eligible_hours = 0.0;
            eligibility.rate = 0.0;
            eligibility.avg_day = avg_day;
            eligibility.fixed_costs = fixed_costs;
        } else {
            eligibility.eligible_hours = if fixed_costs > 0.0 { avg_day } else { 0.0 };
            // `safeDivide`'s precision is only the divisor threshold: the quotient is not rounded.
            eligibility.rate = safe_divide(fixed_costs, avg_day, CURRENCY_ROUND_PRECISION, 0.0);
            eligibility.fixed_costs = 0.0;
        }
        eligibility.earning_type_id = earning_id;
        eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
        eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);
        eligibility.hours_worked = worked;
        eligibility.other_hours = other_hours;
    }
}

/// The mean hours per distinct date, capped. Unlike every other rule this does not
/// bucket into weeks: it is simply total over dates with hours, and it does not
/// restrict the hours to the window's dates.
fn average_day(params: &RuleParams, hours: &[HolidayEligibilityHours]) -> f64 {
    let cap = params.double_at(util::AVG_HRS_CAP);
    let by_date = map_dates_to_total_hours(params.bool_at(util::INCLUDE_OT), hours);
    let total = sum_by_date(&by_date);
    let average = safe_divide(total, by_date.len() as f64, 2, 0.0);
    average.min(cap)
}

/// `getFixedCosts`: the average (or total) of daily pay times the factor, once the
/// employee has pay on enough days; zero unless the eligibility rules on worked hours pass.
fn fixed_costs(holiday_hours: f64, params: &RuleParams, hours: &[HolidayEligibilityHours]) -> f64 {
    if !util::valid_based_on_worked(holiday_hours, params) {
        return 0.0;
    }
    let by_date = map_dates_to_total_costs(params.bool_at(util::INCLUDE_OT), hours);
    if (by_date.len() as i32) < params.int_at(MIN_DAYS_PAID) {
        return 0.0;
    }
    let factor = params.double_at(util::RATE_FACTOR);
    let costs = sum_by_date(&by_date);
    if params.bool_at(USE_DAILY_AVERAGE) {
        round_currency((costs / by_date.len() as f64) * factor)
    } else {
        round_currency(costs * factor)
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

    use crate::common::enums::earn_type::EarnType;
    use crate::common::enums::uom::UOM;
    use crate::entity::earning_type::EarningType;

    fn base() -> Vec<(&'static str, &'static str)> {
        vec![
            ("earning", "00000000-0000-0000-0000-000000000005"),
            ("startCalculationFrom", "PD"),
            ("avgDayCalcPeriod", "LASTX"),
            ("lastXDaysValue", "14"),
            ("rateFactor", "0.5"),
            ("minDaysPaid", "2"),
            ("workPriorSchedule", "false"),
            ("workFollowingSchedule", "false"),
        ]
    }
    fn history() -> Vec<HolidayEligibilityHours> {
        vec![day(5, 6.0, 100.0), day(6, 8.0, 200.0)]
    }

    #[test]
    fn a_dollar_earning_records_the_fixed_costs_and_no_hours() {
        let mut fakes = Fakes::new();
        fakes.hours = history();
        fakes.earning_type = Some(EarningType::new(
            EarningTypeId::from_u128(5),
            PropertyId::from_u128(1),
            "Hol",
            EarnType::Regular,
            UOM::Dollars,
        ));
        let mut out = EmployeeHolidayEligibility {
            eligible_hours: 9.0,
            rate: 9.0,
            ..Default::default()
        };
        PercentOfPayRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.fixed_costs, 150.0, "(100 + 200) * 0.5");
        assert_eq!((out.eligible_hours, out.rate), (0.0, 0.0));
        assert_eq!(out.avg_day, 7.0);
        assert_eq!(out.hours_worked, 3.0);
        assert!(out.eligible_worked && out.eligible_not_worked);
    }

    #[test]
    fn an_hours_earning_turns_the_costs_into_a_rate() {
        let mut fakes = Fakes::new();
        fakes.hours = history();
        fakes.earning_type = Some(EarningType::new(EarningTypeId::from_u128(5), PropertyId::from_u128(1), "Hol", EarnType::Regular, UOM::Hours));
        let mut out = EmployeeHolidayEligibility {
            fixed_costs: 9.0,
            ..Default::default()
        };
        PercentOfPayRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&base()),
        );
        assert_eq!(out.fixed_costs, 0.0);
        assert_eq!(out.eligible_hours, 7.0);
        assert!((out.rate - 150.0 / 7.0).abs() < 1e-12, "150 / 7, unrounded");
    }

    #[test]
    fn the_daily_average_option_and_the_day_count_gate() {
        let mut fakes = Fakes::new();
        fakes.hours = history();
        fakes.earning_type = Some(EarningType::new(
            EarningTypeId::from_u128(5),
            PropertyId::from_u128(1),
            "Hol",
            EarnType::Regular,
            UOM::Dollars,
        ));
        let mut p = base();
        p.push(("useDailyAverage", "true"));
        let mut out = EmployeeHolidayEligibility::default();
        PercentOfPayRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.fixed_costs, 75.0, "150 per day * 0.5");
        p.push(("minDaysPaid", "3"));
        PercentOfPayRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.fixed_costs, 0.0);
        assert_eq!(out.avg_day, 7.0, "the average does not depend on the gate");
    }

    #[test]
    fn eligibility_follows_the_worked_flags_and_the_average_is_capped() {
        let mut fakes = Fakes::new();
        fakes.hours = vec![day(5, 30.0, 100.0), day(6, 30.0, 100.0)];
        fakes.earning_type = Some(EarningType::new(
            EarningTypeId::from_u128(5),
            PropertyId::from_u128(1),
            "Hol",
            EarnType::Regular,
            UOM::Dollars,
        ));
        let mut p = base();
        p.push(("eligibleWorked", "false"));
        p.push(("eligibleNotWorked", "false"));
        let mut out = EmployeeHolidayEligibility::default();
        PercentOfPayRule.execute(
            &fakes.services(),
            &mut out,
            &card(3.0),
            &holiday(),
            &params(&p),
        );
        assert_eq!(out.fixed_costs, 0.0);
        assert_eq!(out.avg_day, 12.0, "30h/day capped at avgHrsCap");
    }
}
