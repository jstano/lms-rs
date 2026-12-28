//! `HolidayEligibilityUtil` and `OtherHolidayHoursCalculator`: the helpers every
//! holiday-eligibility rule shares — the parameter-driven predicates, the hours
//! a time card holds on the holiday, and the holiday's pay rate.

use ids::EarningTypeId;
use super::avg_day_calculator::AvgDayCalculator;
use crate::common::enums::holiday_calculation_period_type::HolidayCalculationPeriodType;
use crate::common::numbers::{round_currency, round_hours};
use crate::entity::employee::Employee;
use crate::entity::employee_earning::EmployeeEarning;
use crate::entity::employee_shift::EmployeeShift;
use crate::rules::params::RuleParams;
use crate::rules::ports::{EarningTypePort, MinWagePort};
use joda_rs::LocalDate;

/// `HolidayEligibilityRuleConfig.AVG_HRS_CAP`.
pub const AVG_HRS_CAP: &str = "avgHrsCap";
/// `HolidayEligibilityRuleConfig.AVG_DAY_CALC_PERIOD`.
pub const AVG_DAY_CALC_PERIOD: &str = "avgDayCalcPeriod";
/// `HolidayEligibilityRuleConfig.LAST_X_VALUE`.
pub const LAST_X_VALUE: &str = "lastXDaysValue";
/// `HolidayEligibilityRuleConfig.INCLUDE_OT`.
pub const INCLUDE_OT: &str = "includeOvertimeHrs";
/// `HolidayEligibilityRuleConfig.DAYS_IN_WORKWEEK`.
pub const DAYS_IN_WORKWEEK: &str = "daysInWorkWeek";
/// `HolidayEligibilityRuleConfig.START_CALCULATION_FROM`.
pub const START_CALCULATION_FROM: &str = "startCalculationFrom";

/// `DefaultPropertyFactory.ELIGIBLE_WORKED`.
pub const ELIGIBLE_WORKED: &str = "eligibleWorked";
/// `DefaultPropertyFactory.ELIGIBLE_NOT_WORKED`.
pub const ELIGIBLE_NOT_WORKED: &str = "eligibleNotWorked";
/// `DefaultPropertyFactory.MIN_AVG_HRS`.
pub const MIN_AVG_HRS: &str = "minAvgHrs";
/// `DefaultPropertyFactory.MAX_AVG_HRS`.
pub const MAX_AVG_HRS: &str = "maxAvgHrs";
/// `DefaultPropertyFactory.MIN_HRS_PAID`.
pub const MIN_HRS_PAID: &str = "minHrsPaid";
/// `DefaultPropertyFactory.MAX_HRS_PAID`.
pub const MAX_HRS_PAID: &str = "maxHrsPaid";

/// `DefaultPropertyFactory.RATE_FACTOR`.
pub const RATE_FACTOR: &str = "rateFactor";
/// `DefaultPropertyFactory.MIN_RATE`.
pub const MIN_RATE: &str = "minRate";
/// `DefaultPropertyFactory.EARNING`.
pub const EARNING: &str = "earning";

/// `validBasedOnWorked`: eligible when worked and hours were worked, or when
/// eligible-if-not-worked and none were.
pub fn valid_based_on_worked(holiday_hours: f64, params: &RuleParams) -> bool {
    let worked = params.bool_at(ELIGIBLE_WORKED);
    let not_worked = params.bool_at(ELIGIBLE_NOT_WORKED);
    (worked && holiday_hours > 0.0) || (not_worked && holiday_hours == 0.0)
}

/// `betweenMinAndMaxAvgHours`: inclusive on both ends.
pub fn between_min_and_max_avg_hours(avg_day: f64, params: &RuleParams) -> bool {
    avg_day >= params.double_at(MIN_AVG_HRS) && avg_day <= params.double_at(MAX_AVG_HRS)
}

/// `validBasedOnWorkedEligibilityAndAvgHours`.
pub fn valid_based_on_worked_eligibility_and_avg_hours(
    hours_worked: f64,
    avg_day: f64,
    params: &RuleParams,
) -> bool {
    valid_based_on_worked(hours_worked, params) && between_min_and_max_avg_hours(avg_day, params)
}

/// `getHoursBetweenMinAndMaxPaid`: `hours` clamped to `[minHrsPaid, maxHrsPaid]`,
/// the minimum winning if the two are crossed (Java tests the minimum first).
pub fn hours_between_min_and_max_paid(hours: f64, params: &RuleParams) -> f64 {
    let min = params.double_at(MIN_HRS_PAID);
    let max = params.double_at(MAX_HRS_PAID);
    if hours < min {
        min
    } else if hours > max {
        max
    } else {
        hours
    }
}

/// `getAverageDayCalc`: the calculator the rule's own parameters describe.
/// Zero-average weeks are dropped only for the `LAST_X_WEEKS_WORKED` window.
pub fn average_day_calc(params: &RuleParams) -> AvgDayCalculator {
    let only_weeks_worked =
        HolidayCalculationPeriodType::from_code(params.get(AVG_DAY_CALC_PERIOD).unwrap_or(""))
            == Some(HolidayCalculationPeriodType::LastXWeeksWorked);
    AvgDayCalculator::new(
        params.int_at(DAYS_IN_WORKWEEK),
        params.bool_at(INCLUDE_OT),
        params.double_at(AVG_HRS_CAP),
        only_weeks_worked,
    )
}

/// `getHolidayWorkedHours(dataSet, holiday, includeOT)`: the shifts dated the
/// holiday, net hours (or regular hours without overtime), re-rounded as each is
/// added.
pub fn holiday_worked_hours(
    shifts: &[EmployeeShift],
    holiday_date: LocalDate,
    include_ot: bool,
) -> f64 {
    shifts
        .iter()
        .filter(|shift| shift.shift_date() == holiday_date)
        .fold(0.0, |total, shift| {
            let hours = if include_ot {
                shift.net_hours()
            } else {
                shift.reg_hours()
            };
            round_hours(total + hours)
        })
}

/// The earnings dated the holiday whose type is included in benefit
/// calculations. An earning whose type cannot be found counts as excluded
/// (divergence 155; Java dereferences null).
fn counts_toward_holiday(
    earning: &EmployeeEarning,
    holiday_date: LocalDate,
    extra_types: &[EarningTypeId],
    earning_types: &dyn EarningTypePort,
) -> bool {
    earning.earning_date() == holiday_date
        && earning_types
            .find_by_id(earning.earning_type_id())
            .is_some_and(|t| t.include_in_benefit_calcs() || extra_types.contains(&t.id()))
}

/// `getOtherWorkedHours`: hours from benefit-eligible earnings on the holiday.
pub fn other_worked_hours(
    earnings: &[EmployeeEarning],
    holiday_date: LocalDate,
    earning_types: &dyn EarningTypePort,
) -> f64 {
    earnings
        .iter()
        .filter(|e| counts_toward_holiday(e, holiday_date, &[], earning_types))
        .fold(0.0, |total, e| round_hours(total + e.hours()))
}

/// `OtherHolidayHoursCalculator.calculateOtherHolidayHours`: as
/// [`other_worked_hours`], and also counting earnings of the listed types.
pub fn other_holiday_hours(
    earnings: &[EmployeeEarning],
    other_earnings: &[EarningTypeId],
    holiday_date: LocalDate,
    earning_types: &dyn EarningTypePort,
) -> f64 {
    earnings
        .iter()
        .filter(|e| counts_toward_holiday(e, holiday_date, other_earnings, earning_types))
        .fold(0.0, |total, e| round_hours(total + e.hours()))
}

/// `getRate(employee, holiday, params)`: the rate-factor flavour of
/// [`rate_given_factor`], paying at least the minimum wage.
pub fn rate(
    employee: &Employee,
    holiday_date: LocalDate,
    params: &RuleParams,
    min_wage: &dyn MinWagePort,
) -> f64 {
    rate_given_factor(
        employee,
        holiday_date,
        params.double_at(RATE_FACTOR),
        params,
        true,
        min_wage,
    )
}

/// `getRateGivenFactor`: the home job's hourly rate on the holiday, raised to the
/// rule's `minRate` and (optionally) the minimum wage, times the factor, as
/// currency. No home job that day answers zero.
pub fn rate_given_factor(
    employee: &Employee,
    holiday_date: LocalDate,
    rate_factor: f64,
    params: &RuleParams,
    pay_at_least_min_wage: bool,
    min_wage: &dyn MinWagePort,
) -> f64 {
    let min_rate = if params.contains(MIN_RATE) {
        params.double_at(MIN_RATE)
    } else {
        0.0
    };
    let mut rate = 0.0;
    if let Some(status) = employee.home_employee_job_status(holiday_date) {
        let wage = min_wage.min_wage(employee.property_id(), Some(status.job_id()), holiday_date);
        rate = status.hourly_rate().max(min_rate);
        if pay_at_least_min_wage && rate < wage {
            rate = wage;
        }
    }
    round_currency(rate * rate_factor)
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeEarningId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, JobId, PropertyId};
    use super::*;

    fn params(pairs: &[(&str, &str)]) -> RuleParams {
        let mut p = RuleParams::new();
        for (k, v) in pairs {
            p.set(*k, *v);
        }
        p
    }

    #[test]
    fn worked_and_not_worked_flags() {
        let worked = params(&[(ELIGIBLE_WORKED, "true"), (ELIGIBLE_NOT_WORKED, "false")]);
        assert!(valid_based_on_worked(4.0, &worked));
        assert!(!valid_based_on_worked(0.0, &worked));
        let idle = params(&[(ELIGIBLE_WORKED, "false"), (ELIGIBLE_NOT_WORKED, "true")]);
        assert!(valid_based_on_worked(0.0, &idle));
        assert!(!valid_based_on_worked(0.5, &idle));
    }

    #[test]
    fn avg_hours_band_is_inclusive() {
        let p = params(&[(MIN_AVG_HRS, "2"), (MAX_AVG_HRS, "10")]);
        assert!(between_min_and_max_avg_hours(2.0, &p));
        assert!(between_min_and_max_avg_hours(10.0, &p));
        assert!(!between_min_and_max_avg_hours(10.01, &p));
    }

    #[test]
    fn paid_hours_clamp_with_minimum_first() {
        let p = params(&[(MIN_HRS_PAID, "4"), (MAX_HRS_PAID, "8")]);
        assert_eq!(hours_between_min_and_max_paid(2.0, &p), 4.0);
        assert_eq!(hours_between_min_and_max_paid(6.0, &p), 6.0);
        assert_eq!(hours_between_min_and_max_paid(9.0, &p), 8.0);
        let crossed = params(&[(MIN_HRS_PAID, "8"), (MAX_HRS_PAID, "4")]);
        assert_eq!(hours_between_min_and_max_paid(6.0, &crossed), 8.0);
    }

    #[test]
    fn only_last_x_weeks_worked_skips_empty_weeks() {
        let p = params(&[
            (DAYS_IN_WORKWEEK, "5"),
            (INCLUDE_OT, "false"),
            (AVG_HRS_CAP, "12"),
            (AVG_DAY_CALC_PERIOD, "LXWW"),
        ]);
        assert_eq!(
            average_day_calc(&p),
            AvgDayCalculator::new(5, false, 12.0, true)
        );
        let q = params(&[
            (DAYS_IN_WORKWEEK, "5"),
            (INCLUDE_OT, "true"),
            (AVG_HRS_CAP, "12"),
            (AVG_DAY_CALC_PERIOD, "PPP"),
        ]);
        assert_eq!(
            average_day_calc(&q),
            AvgDayCalculator::new(5, true, 12.0, false)
        );
    }

    // ---- time-card and rate helpers ----

    use crate::common::enums::earn_type::EarnType;
    use crate::common::enums::earning_source::EarningSource;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::common::enums::uom::UOM;
    use crate::entity::earning_type::EarningType;
    use crate::entity::employee_job_status::EmployeeJobStatus;

    fn day(n: i32) -> LocalDate {
        LocalDate::of(2024, 5, n)
    }

    fn shift(date: LocalDate, net: f64, reg: f64) -> EmployeeShift {
        EmployeeShift::test(EmployeeShiftId::from_u128(1), EmployeeId::from_u128(7), JobId::from_u128(1), date, ShiftType::Actual, Vec::new())
            .with_net_hours(net)
            .with_reg_hours(reg)
    }

    struct Types;
    impl EarningTypePort for Types {
        fn find_by_id(&self, id: EarningTypeId) -> Option<EarningType> {
            // 1: counted; 2: not counted; 3: not counted but listed by the caller.
            (id <= EarningTypeId::from_u128(3)).then(|| {
                EarningType::new(id, PropertyId::from_u128(1), "t", EarnType::Regular, UOM::Hours).with_flags(
                    false,
                    id == EarningTypeId::from_u128(1),
                    false,
                    false,
                )
            })
        }
    }

    fn earning(type_id: EarningTypeId, date: LocalDate, hours: f64) -> EmployeeEarning {
        EmployeeEarning::new(EmployeeEarningId::from_u128(1), EmployeeId::from_u128(7), JobId::from_u128(1), type_id, date, hours, 0.0, EarningSource::Rule)
    }

    #[test]
    fn worked_hours_use_net_with_overtime_and_regular_without() {
        let shifts = [
            shift(day(1), 10.0, 8.0),
            shift(day(1), 2.5, 2.5),
            shift(day(2), 9.0, 9.0),
        ];
        assert_eq!(holiday_worked_hours(&shifts, day(1), true), 12.5);
        assert_eq!(holiday_worked_hours(&shifts, day(1), false), 10.5);
        assert_eq!(holiday_worked_hours(&shifts, day(3), true), 0.0);
    }

    #[test]
    fn other_hours_count_benefit_earnings_on_the_holiday_only() {
        let earnings = [
            earning(EarningTypeId::from_u128(1), day(1), 4.0),
            earning(EarningTypeId::from_u128(1), day(1), 1.25),
            earning(EarningTypeId::from_u128(2), day(1), 3.0),
            earning(EarningTypeId::from_u128(1), day(2), 8.0),
            earning(EarningTypeId::from_u128(99), day(1), 5.0),
        ];
        assert_eq!(other_worked_hours(&earnings, day(1), &Types), 5.25);
        assert_eq!(other_holiday_hours(&earnings, &[EarningTypeId::from_u128(3)], day(1), &Types), 5.25);
        assert_eq!(
            other_holiday_hours(&[earning(EarningTypeId::from_u128(3), day(1), 2.0)], &[EarningTypeId::from_u128(3)], day(1), &Types),
            2.0
        );
        assert_eq!(other_holiday_hours(&earnings, &[EarningTypeId::from_u128(2)], day(1), &Types), 8.25);
    }

    struct Wage(f64);
    impl MinWagePort for Wage {
        fn min_wage(&self, _: PropertyId, _: Option<JobId>, _: LocalDate) -> f64 {
            self.0
        }
    }

    fn worker(rate: f64) -> Employee {
        let status = EmployeeJobStatus::test(
            EmployeeJobStatusId::from_u128(1),
            EmployeeId::from_u128(7),
            JobId::from_u128(3),
            LocalDate::of(2000, 1, 1),
            LocalDate::of(3000, 1, 1),
            EmployeePayType::Hourly,
            rate,
            true,
        );
        Employee::test(EmployeeId::from_u128(7), PropertyId::from_u128(1), "e", vec![status])
    }

    #[test]
    fn rate_is_floored_by_min_rate_and_min_wage_then_scaled() {
        let p = params(&[(RATE_FACTOR, "1.5"), (MIN_RATE, "12")]);
        assert_eq!(rate(&worker(10.0), day(1), &p, &Wage(0.0)), 18.0);
        assert_eq!(rate(&worker(20.0), day(1), &p, &Wage(0.0)), 30.0);
        assert_eq!(rate(&worker(20.0), day(1), &p, &Wage(25.0)), 37.5);
        assert_eq!(
            rate_given_factor(&worker(20.0), day(1), 1.0, &p, false, &Wage(25.0)),
            20.0
        );
    }

    #[test]
    fn rate_is_zero_without_a_home_job() {
        let p = params(&[(RATE_FACTOR, "1")]);
        let nobody = Employee::test(EmployeeId::from_u128(7), PropertyId::from_u128(1), "e", Vec::new());
        assert_eq!(rate(&nobody, day(1), &p, &Wage(10.0)), 0.0);
    }
}
