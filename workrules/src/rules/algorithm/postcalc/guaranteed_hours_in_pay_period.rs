//! Port of `GuaranteedHoursInPayPeriodRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/GuaranteedHoursInPayPeriodRuleImpl.java`.
//!
//! Pay-period stage. Tops an employee up to a guaranteed number of hours for the
//! pay period:
//!
//! 1. **Eligible** only if the card has a shift dated, or an earning dated, in the
//!    period (any shift, errors or not).
//! 2. **Guaranteed hours**: with `prorate`, `round_hours(active days × configured
//!    ÷ days in period)`, counting days the employee `is_active_on_date`;
//!    without it, the configured figure if the employee is active on **every**
//!    day, else zero.
//! 3. **Earned hours** = net hours of the period's shifts **without errors** plus
//!    the hours of the period's earnings whose type is
//!    `include_in_salary_distribution`.
//! 4. If guaranteed − earned is positive, one RULE earning of the shortfall in
//!    hours, at the home-job hourly rate, dated and paid on the employee's **last
//!    active-or-on-leave day** in the period.
//!
//! The note is `"Rule: " + ruleItem.toString()`, and `RuleItem.toString()` is
//! `"RuleItem: <name>"`, so the note reads `Rule: RuleItem: <name>` — unlike the
//! rest of the family, which uses `Rule: <rule set> - <config name>`.

use ids::EmployeeEarningId;
use super::PostCalcRule;
use super::config::{GTD_PAY_PERIOD_HOURS, GuaranteedHoursInPayPeriodRuleConfig, PRORATE};
use crate::common::enums::earning_source::EarningSource;
use crate::common::numbers::round_hours;
use crate::entity::employee_earning::EmployeeEarning;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::ports::{EarningTypePort, EmployeeEarningPort};
use crate::rules::rule_config::RuleConfig;
use date_range_rs::DateRange;
use std::cell::RefCell;

/// `GuaranteedHoursInPayPeriodRuleImpl`.
pub struct GuaranteedHoursInPayPeriodRule<T: EarningTypePort, E: EmployeeEarningPort> {
    earning_types: T,
    earnings: RefCell<E>,
}

impl<T: EarningTypePort, E: EmployeeEarningPort> GuaranteedHoursInPayPeriodRule<T, E> {
    /// Build the rule over the ports it reads and writes through.
    pub fn new(earning_types: T, earnings: E) -> Self {
        Self {
            earning_types,
            earnings: RefCell::new(earnings),
        }
    }

    fn earned_hours(&self, time_card: &dyn TimeCard, period: &DateRange) -> f64 {
        let shift_hours: f64 = time_card
            .shifts_for_period(period)
            .iter()
            .filter(|s| !s.has_errors())
            .map(|s| s.net_hours())
            .sum();
        let earning_hours: f64 = time_card
            .earnings_for_period(period)
            .iter()
            .filter(|e| {
                self.earning_types
                    .find_by_id(e.earning_type_id())
                    .is_some_and(|t| t.include_in_salary_distribution())
            })
            .map(|e| e.hours())
            .sum();
        shift_hours + earning_hours
    }
}

impl<T: EarningTypePort, E: EmployeeEarningPort> PostCalcRule
    for GuaranteedHoursInPayPeriodRule<T, E>
{
    fn execute_pay_period(
        &self,
        time_card: &mut dyn TimeCard,
        pay_period: &DateRange,
        rule_item: &RuleItem,
        _rule_set_name: &str,
    ) {
        let eligible = time_card
            .shifts()
            .iter()
            .any(|s| pay_period.contains_date(s.shift_date()))
            || time_card
                .earnings()
                .iter()
                .any(|e| pay_period.contains_date(e.earning_date()));
        if !eligible {
            return;
        }
        let params = rule_item
            .params()
            .fixed(&GuaranteedHoursInPayPeriodRuleConfig.default_values());
        let Some(employee) = time_card.employee() else {
            return;
        };
        let configured = params.double_at(GTD_PAY_PERIOD_HOURS);
        let dates = pay_period.dates();
        let active_days = dates
            .iter()
            .filter(|&&d| employee.is_active_on_date(d))
            .count();
        let guaranteed = if params.bool_at(PRORATE) {
            round_hours(active_days as f64 * configured / dates.len() as f64)
        } else if active_days == dates.len() {
            configured
        } else {
            0.0
        };
        let remaining = guaranteed - self.earned_hours(time_card, pay_period);
        if remaining <= 0.0 {
            return;
        }

        // Divergence 137: Java dereferences null for each of these.
        let Some(date) = employee.last_status_active_date(pay_period) else {
            return;
        };
        let Some(home) = employee.home_employee_job_status(date) else {
            return;
        };
        let Some(earning_type) = params.id_at(EARNING).and_then(|id| self.earning_types.find_by_id(id)) else {
            return;
        };
        let mut earning = EmployeeEarning::new(
            EmployeeEarningId::new(),
            employee.id(),
            home.job_id(),
            earning_type.id(),
            date,
            remaining,
            home.hourly_rate(),
            EarningSource::Rule,
        )
        .from_rule_item(rule_item, None);
        earning.set_pay_date(Some(date));
        earning.calc_and_set_total_dollars();
        earning.set_note(format!("Rule: RuleItem: {}", rule_item.name()));

        time_card.earnings_mut().push(earning.clone());
        self.earnings.borrow_mut().save(earning);
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, JobId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::earn_type::EarnType;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::employee_status_type::EmployeeStatusType;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::common::enums::uom::UOM;
    use crate::entity::earning_type::EarningType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::employee_status::EmployeeStatus;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::dailyearning::fixtures::{FixedEarningType, SavedEarnings};
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;

    fn d(y: i32, m: i32, day: i32) -> LocalDate {
        LocalDate::of(y, m, day)
    }
    fn start() -> LocalDate {
        d(2014, 5, 6)
    }
    fn period() -> DateRange {
        DateRange::new(start(), start().plus_days(7))
    }
    fn offset(n: i64) -> LocalDate {
        start().plus_days(n)
    }
    /// Active over `[from, to]`; terminated the day after the **period** (the spec fixes that in setup, before it moves the active status).
    fn employee(from: LocalDate, to: LocalDate) -> Employee {
        Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JobId::from_u128(19),
                start(),
                to,
                EmployeePayType::Hourly,
                17.5,
                true,
            )],
        )
        .with_statuses(vec![
            EmployeeStatus::new(from, to, EmployeeStatusType::Active),
            EmployeeStatus::new(
                period().end_date().plus_days(1),
                d(9999, 12, 31),
                EmployeeStatusType::Terminated,
            ),
        ])
    }
    fn shift(day: i64, errors: bool) -> EmployeeShift {
        let s = EmployeeShift::test(EmployeeShiftId::from_u128((day as i32) as u128), EmployeeId::from_u128(1), JobId::from_u128(19), offset(day), ShiftType::Actual, vec![])
            .with_net_hours(8.0);
        if errors {
            s.with_errors(vec![ShiftErrorType::MissingOut])
        } else {
            s
        }
    }
    fn item(prorate: &str) -> RuleItem {
        RuleItem::new(
            RuleItemId::from_u128(9),
            RuleSetId::from_u128(1),
            "GTD",
            RuleClass::GtdHoursInPayPeriod,
            rule_params! { EARNING => "00000000-0000-0000-0000-000000000001", PRORATE => prorate, GTD_PAY_PERIOD_HOURS => "40.0" },
        )
    }
    fn earning_type(include: bool) -> FixedEarningType {
        FixedEarningType(
            EarningType::new(EarningTypeId::from_u128(1), PropertyId::from_u128(1), "GTD", EarnType::Regular, UOM::Hours)
                .with_flags(false, false, include, false),
        )
    }
    fn prior_earning(day: i64) -> EmployeeEarning {
        EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(1), JobId::from_u128(19), EarningTypeId::from_u128(1), offset(day), 8.0, 0.0, EarningSource::Manual)
    }
    fn run(
        emp: Employee,
        shifts: Vec<EmployeeShift>,
        earnings: Vec<EmployeeEarning>,
        prorate: &str,
        include: bool,
    ) -> (TimeCardData, SavedEarnings) {
        let saved = SavedEarnings::default();
        let rule = GuaranteedHoursInPayPeriodRule::new(earning_type(include), saved.clone());
        let mut card = TimeCardData::new()
            .with_employee(emp)
            .with_shifts(shifts)
            .with_earnings(earnings);
        rule.execute_pay_period(&mut card, &period(), &item(prorate), "RS");
        (card, saved)
    }
    fn full() -> Employee {
        employee(start(), period().end_date())
    }
    fn rule_earnings(card: &TimeCardData) -> Vec<&EmployeeEarning> {
        card.earnings()
            .iter()
            .filter(|e| e.source() == EarningSource::Rule)
            .collect()
    }

    // ---- java_parity_tests: GuaranteedHoursInPayPeriodRuleImplTest.groovy ----

    #[test]
    fn no_earning_when_the_employee_is_not_active_during_the_pay_period() {
        let emp = employee(start().minus_days(7), start().minus_days(1));
        let (card, saved) = run(emp, vec![], vec![], "false", false);
        assert!(rule_earnings(&card).is_empty() && saved.0.borrow().is_empty());
    }

    #[test]
    fn no_earning_when_there_are_no_shifts_or_earnings_in_the_period() {
        let shifts = vec![shift(-1, false), shift(8, false)];
        let earnings = vec![prior_earning(-1), prior_earning(8)];
        let (card, _) = run(full(), shifts, earnings, "false", true);
        assert!(rule_earnings(&card).is_empty());
    }

    #[test]
    fn no_earning_when_more_than_the_guaranteed_hours_were_worked() {
        let shifts = (0..5).map(|i| shift(i, false)).collect();
        let (card, _) = run(full(), shifts, vec![], "false", false);
        assert!(rule_earnings(&card).is_empty());
    }

    #[test]
    fn an_earning_is_created_at_period_end_for_the_shortfall() {
        let shifts = (0..4).map(|i| shift(i, false)).collect();
        let (card, saved) = run(full(), shifts, vec![], "false", false);
        let earnings = rule_earnings(&card);
        assert_eq!(earnings.len(), 1);
        assert_eq!(saved.0.borrow().len(), 1);
        let e = earnings[0];
        assert_eq!(e.earning_date(), period().end_date());
        assert_eq!(
            (e.employee_id(), e.job_id(), e.earning_type_id()),
            (EmployeeId::from_u128(1), JobId::from_u128(19), EarningTypeId::from_u128(1))
        );
        assert_eq!(e.rule_item_id(), Some(RuleItemId::from_u128(9)));
        assert_eq!((e.hours(), e.rate()), (8.0, 17.5));
        assert_eq!(e.total_dollars(), 140.0);
        assert_eq!(e.note(), "Rule: RuleItem: GTD");
    }

    #[test]
    fn shifts_with_errors_are_not_counted() {
        let shifts = vec![
            shift(0, false),
            shift(1, false),
            shift(2, false),
            shift(3, true),
        ];
        let (card, _) = run(full(), shifts, vec![], "false", false);
        assert_eq!(rule_earnings(&card)[0].hours(), 16.0);
    }

    #[test]
    fn earnings_count_only_if_their_type_is_included_in_salary_distribution() {
        for include in [true, false] {
            let shifts = (0..4).map(|i| shift(i, false)).collect();
            let (card, _) = run(full(), shifts, vec![prior_earning(4)], "false", include);
            // With the type included the 8h earning fills the shortfall; the
            // generated earning (same type here) is the only RULE one.
            assert_eq!(rule_earnings(&card).is_empty(), include);
        }
    }

    #[test]
    fn prorated_hours_follow_the_active_days() {
        // Active from day 1: 7 of 8 days, 40 × 7 / 8 = 35, less 24 worked = 11.
        let emp = employee(offset(1), period().end_date());
        let shifts = (1..4).map(|i| shift(i, false)).collect();
        let (card, _) = run(emp, shifts, vec![], "true", false);
        assert_eq!(rule_earnings(&card)[0].hours(), 11.0);
    }

    #[test]
    fn not_prorated_and_not_active_all_period_means_no_earning() {
        let emp = employee(offset(1), period().end_date());
        let shifts = (1..4).map(|i| shift(i, false)).collect();
        let (card, _) = run(emp, shifts, vec![], "false", false);
        assert!(rule_earnings(&card).is_empty());
    }

    #[test]
    fn the_earning_is_dated_the_last_active_day() {
        let end = period().end_date();
        let emp = employee(offset(1), end.minus_days(1));
        let shifts = (1..4).map(|i| shift(i, false)).collect();
        let (card, _) = run(emp, shifts, vec![], "true", false);
        let earnings = rule_earnings(&card);
        assert_eq!(earnings.len(), 1);
        assert_eq!(earnings[0].earning_date(), end.minus_days(1));
        assert_eq!(earnings[0].pay_date(), Some(end.minus_days(1)));
        assert_eq!(earnings[0].hours(), 6.0);
    }
}
