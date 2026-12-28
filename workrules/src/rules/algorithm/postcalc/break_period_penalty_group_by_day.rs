//! Port of `BreakPeriodPenaltyGroupByDayPostCalcRuleImpl` ("Break Period Penalty (Group by Day)").
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/BreakPeriodPenaltyGroupByDayPostCalcRuleImpl.java`.
//!
//! Daily stage. Unlike the per-shift rule this does not look at breaks at all: it
//! adds up the net hours of **all the day's shifts** and, if they reach
//! `maxHoursWorked`, writes one penalty for the day.
//!
//! **Runs only when** the day has shifts, none has errors, all have both times, the
//! date is open, the cap (`maxDailyPenalty`, counting this rule item's RULE earnings
//! dated `date`) is not reached, and the day's hours are **more than**
//! `minHoursWorked`. Then, if the hours are **at or over** `maxHoursWorked`, one
//! earning of `hoursPerPenalty` hours is written.
//!
//! The earning goes on **one** shift: the first that is on the employee's home job
//! that day, else the shift with the most net hours (the first of equals). It is
//! priced by [`earning_rate`](super::break_penalty_common::earning_rate), dated and
//! paid on that shift's date, on its job, attached to it, with note
//! `"Rule: <rule set> - Break Period Penalty (Group by Day)- max hours worked"` —
//! no space before the dash, as in Java.
//!
//! **`checkForOnlyOneEarning` is broken in Java.** It looks for an earning of this
//! rule item among the card's earnings dated **today** (`LocalDate.now()`), not the
//! day being processed, so it only ever suppresses a penalty when the rule has
//! already written one today. Ported as is, through [`CurrentDateTimePort`]. A
//! suppressed penalty still counts toward the cap.

use super::PostCalcRule;
use super::break_penalty_common::earning_rate;
use super::config::{
    BREAK_PERIOD_PENALTY_GROUP_BY_DAY_NAME, BreakPeriodPenaltyGroupByDayPostCalcRuleConfig,
    CHECK_FOR_ONLY_ONE_EARNING, FLSA_RATE, MAX_HOURS_WORKED, MIN_HOURS_WORKED, OTHER_EARNINGS,
};
use crate::common::enums::earning_source::EarningSource;
use crate::common::json_ids::ids_for_key;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::shiftearning::config::{
    ACTUAL_PUNCH_PROP, EARNING, HOURS_PER_PENALTY, MAX_DAILY_PENALTY,
};
use crate::rules::algorithm::shiftearning::new_shift_earning;
use crate::rules::ports::{
    CurrentDateTimePort, EarningTypePort, EmployeeEarningPort, MinWagePort, PropertyPort,
};
use crate::rules::rule_config::RuleConfig;
use joda_rs::LocalDate;
use std::cell::RefCell;

/// `BreakPeriodPenaltyGroupByDayPostCalcRuleImpl`.
pub struct BreakPeriodPenaltyGroupByDayPostCalcRule<
    T: EarningTypePort,
    E: EmployeeEarningPort,
    M: MinWagePort,
    P: PropertyPort,
    C: CurrentDateTimePort,
> {
    earning_types: T,
    earnings: RefCell<E>,
    min_wage: M,
    property: P,
    clock: C,
}

impl<
    T: EarningTypePort,
    E: EmployeeEarningPort,
    M: MinWagePort,
    P: PropertyPort,
    C: CurrentDateTimePort,
> BreakPeriodPenaltyGroupByDayPostCalcRule<T, E, M, P, C>
{
    /// Build the rule over the ports it reads and writes through.
    pub fn new(earning_types: T, earnings: E, min_wage: M, property: P, clock: C) -> Self {
        Self {
            earning_types,
            earnings: RefCell::new(earnings),
            min_wage,
            property,
            clock,
        }
    }
}

impl<
    T: EarningTypePort,
    E: EmployeeEarningPort,
    M: MinWagePort,
    P: PropertyPort,
    C: CurrentDateTimePort,
> PostCalcRule for BreakPeriodPenaltyGroupByDayPostCalcRule<T, E, M, P, C>
{
    fn execute_daily(
        &self,
        date: LocalDate,
        time_card: &mut dyn TimeCard,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) {
        let params = rule_item
            .params()
            .fixed(&BreakPeriodPenaltyGroupByDayPostCalcRuleConfig.default_values());
        let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
        let max_daily = params.int_at(MAX_DAILY_PENALTY);
        let max_hours = params.double_at(MAX_HOURS_WORKED);
        let min_hours = params.double_at(MIN_HOURS_WORKED);

        // Own the day's shifts so the card can be written to below.
        let day_shifts: Vec<EmployeeShift> = time_card
            .shifts_for_day(date)
            .into_iter()
            .cloned()
            .collect();
        let day_hours: f64 = day_shifts
            .iter()
            .map(|s| s.net_hours_using(use_actual))
            .sum();
        let penalty_count = time_card
            .earnings()
            .iter()
            .filter(|e| {
                e.earning_date() == date
                    && e.source() == EarningSource::Rule
                    && e.rule_item_id() == Some(rule_item.id())
            })
            .count() as i32;

        let should_run = !day_shifts.is_empty()
            && day_shifts.iter().all(|s| !s.has_errors())
            && day_shifts.iter().all(|s| s.has_both_times())
            && time_card.is_open_for_editing_on(date)
            && penalty_count < max_daily
            && day_hours > min_hours;
        if !should_run || day_hours < max_hours {
            return;
        }

        // Divergence 139: no employee or home job is a null dereference in Java.
        let Some(employee) = time_card.employee() else {
            return;
        };
        let home_job = employee.home_employee_job_status(date).map(|h| h.job_id());
        let chosen = day_shifts
            .iter()
            .find(|s| Some(s.job_id()) == home_job)
            .or_else(|| {
                // `Stream.max` keeps the first of equal maxima.
                day_shifts.iter().reduce(|best, s| {
                    if s.net_hours_using(use_actual) > best.net_hours_using(use_actual) {
                        s
                    } else {
                        best
                    }
                })
            });
        let Some(shift) = chosen else {
            return;
        };

        // The broken once-per-day check: "today", not `date`.
        let today = self
            .clock
            .current_date_time_for_current_property()
            .to_local_date();
        if params.bool_at(CHECK_FOR_ONLY_ONE_EARNING)
            && time_card
                .earnings()
                .iter()
                .any(|e| e.earning_date() == today && e.rule_item_id() == Some(rule_item.id()))
        {
            return;
        }

        let Some(earning_type) = params.id_at(EARNING).and_then(|id| self.earning_types.find_by_id(id)) else {
            return;
        };
        let Some(rate) = earning_rate(
            time_card,
            shift,
            &earning_type,
            params.bool_at(FLSA_RATE),
            &ids_for_key(OTHER_EARNINGS, &params),
            &self.min_wage,
            &self.property,
        ) else {
            return;
        };
        let mut earning = new_shift_earning(shift, earning_type.id(), rule_item, true);
        earning.set_hours(params.double_at(HOURS_PER_PENALTY));
        earning.set_rate(rate);
        earning.calc_and_set_total_dollars();
        earning.set_note(format!(
            "Rule: {rule_set_name} - {BREAK_PERIOD_PENALTY_GROUP_BY_DAY_NAME}- max hours worked"
        ));
        time_card.earnings_mut().push(earning.clone());
        self.earnings.borrow_mut().save(earning);
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeEarningId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, EmployeeShiftPunchId, JobId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::punch_type::PunchType;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::common::enums::uom::UOM;
    use crate::entity::earning_type::EarningType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_earning::EmployeeEarning;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::dailyearning::fixtures::{
        FixedEarningType, FixedMinWage, SavedEarnings,
    };
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDateTime;

    const HOME: JobId = JobId::from_u128(9);
    const OTHER: JobId = JobId::from_u128(10);
    const NOTE: &str = "Rule: RS - Break Period Penalty (Group by Day)- max hours worked";

    fn day() -> LocalDate {
        LocalDate::of(2014, 5, 6)
    }
    struct Property;
    impl PropertyPort for Property {
        fn period_end_date(&self, _p: PropertyId) -> LocalDate {
            LocalDate::of(2014, 5, 10)
        }
    }
    struct Clock(LocalDate);
    impl CurrentDateTimePort for Clock {
        fn current_date_time_for_current_property(&self) -> LocalDateTime {
            self.0.at_start_of_day()
        }
    }
    fn shift(id: EmployeeShiftId, job: JobId, net: f64) -> EmployeeShift {
        let start = day().at_start_of_day().plus_hours(6);
        let end = start.plus_hours(net as i64);
        let punches = vec![
            EmployeeShiftPunch::new(EmployeeShiftPunchId::new(), PunchType::In, PunchSource::Clock, start),
            EmployeeShiftPunch::new(EmployeeShiftPunchId::new(), PunchType::Out, PunchSource::Clock, end),
        ];
        EmployeeShift::test(id, EmployeeId::from_u128(1), job, day(), ShiftType::Actual, punches)
            .with_times(Some(start), Some(end))
            .with_net_hours(net)
    }
    fn employee() -> Employee {
        let status = |id, job, rate, home| {
            EmployeeJobStatus::test(
                id,
                EmployeeId::from_u128(1),
                job,
                LocalDate::of(2014, 1, 1),
                LocalDate::of(2015, 1, 1),
                EmployeePayType::Hourly,
                rate,
                home,
            )
        };
        Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![status(EmployeeJobStatusId::from_u128(1), HOME, 10.0, true), status(EmployeeJobStatusId::from_u128(2), OTHER, 12.0, false)],
        )
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p = rule_params! {
            EARNING => "00000000-0000-0000-0000-000000000003", MAX_DAILY_PENALTY => "1", HOURS_PER_PENALTY => "1",
            ACTUAL_PUNCH_PROP => "false", MAX_HOURS_WORKED => "8", MIN_HOURS_WORKED => "1"
        };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(2), RuleSetId::from_u128(1), "item", RuleClass::BreakPeriodPenaltyGroupByDayPcr, p)
    }
    fn run_on(
        shifts: Vec<EmployeeShift>,
        extra: &[(&str, &str)],
        prior: Vec<EmployeeEarning>,
        today: LocalDate,
    ) -> (TimeCardData, SavedEarnings) {
        let saved = SavedEarnings::default();
        let mut card = TimeCardData::new()
            .with_employee(employee())
            .with_shifts(shifts)
            .with_earnings(prior);
        BreakPeriodPenaltyGroupByDayPostCalcRule::new(
            FixedEarningType(EarningType::new(
                EarningTypeId::from_u128(3),
                PropertyId::from_u128(1),
                "Penalty",
                crate::common::enums::earn_type::EarnType::Regular,
                UOM::Hours,
            )),
            saved.clone(),
            FixedMinWage(0.0),
            Property,
            Clock(today),
        )
        .execute_daily(day(), &mut card, &item(extra), "RS");
        (card, saved)
    }
    fn run(shifts: Vec<EmployeeShift>, extra: &[(&str, &str)]) -> TimeCardData {
        run_on(shifts, extra, vec![], LocalDate::of(2030, 1, 1)).0
    }
    fn written(c: &TimeCardData) -> Vec<&EmployeeEarning> {
        c.earnings()
            .iter()
            .filter(|e| e.rule_item_id() == Some(RuleItemId::from_u128(2)))
            .collect()
    }

    #[test]
    fn a_day_at_the_maximum_earns_one_penalty() {
        let c = run(vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)], &[]);
        let e = &written(&c)[0].clone();
        assert_eq!((e.hours(), e.rate(), e.total_dollars()), (1.0, 10.0, 10.0));
        assert_eq!(
            (e.shift_id(), e.job_id(), e.earning_date(), e.pay_date()),
            (Some(EmployeeShiftId::from_u128(1)), HOME, day(), Some(day()))
        );
        assert_eq!(e.note(), NOTE);
    }

    #[test]
    fn hours_are_summed_across_the_days_shifts() {
        let c = run(vec![shift(EmployeeShiftId::from_u128(1), HOME, 4.0), shift(EmployeeShiftId::from_u128(2), HOME, 4.0)], &[]);
        assert_eq!(written(&c).len(), 1);
    }

    #[test]
    fn below_the_maximum_or_not_above_the_minimum_earns_nothing() {
        assert!(run(vec![shift(EmployeeShiftId::from_u128(1), HOME, 7.5)], &[]).earnings().is_empty());
        // Minimum is strict: exactly the minimum does not run (and the max would not be reached anyway).
        assert!(
            run(vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)], &[(MIN_HOURS_WORKED, "8")])
                .earnings()
                .is_empty()
        );
        assert_eq!(
            written(&run(
                vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)],
                &[(MAX_HOURS_WORKED, "8"), (MIN_HOURS_WORKED, "7.99")]
            ))
            .len(),
            1
        );
    }

    #[test]
    fn the_penalty_goes_on_the_home_job_shift_else_the_longest() {
        let both = run(vec![shift(EmployeeShiftId::from_u128(1), OTHER, 6.0), shift(EmployeeShiftId::from_u128(2), HOME, 3.0)], &[]);
        assert_eq!(written(&both)[0].shift_id(), Some(EmployeeShiftId::from_u128(2)));
        assert_eq!(written(&both)[0].rate(), 10.0);
        let neither_home = run(vec![shift(EmployeeShiftId::from_u128(1), OTHER, 4.0), shift(EmployeeShiftId::from_u128(2), OTHER, 5.0)], &[]);
        assert_eq!(written(&neither_home)[0].shift_id(), Some(EmployeeShiftId::from_u128(2)));
        assert_eq!(written(&neither_home)[0].rate(), 12.0);
        // Ties keep the first.
        let tie = run(vec![shift(EmployeeShiftId::from_u128(1), OTHER, 4.0), shift(EmployeeShiftId::from_u128(2), OTHER, 4.0)], &[]);
        assert_eq!(written(&tie)[0].shift_id(), Some(EmployeeShiftId::from_u128(1)));
    }

    #[test]
    fn any_errored_or_unfinished_shift_or_a_closed_day_blocks_the_rule() {
        let bad = shift(EmployeeShiftId::from_u128(2), HOME, 4.0).with_errors(vec![ShiftErrorType::MissingOut]);
        assert!(
            run(vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0), bad], &[])
                .earnings()
                .is_empty()
        );
        let unfinished = shift(EmployeeShiftId::from_u128(2), HOME, 4.0).with_times(Some(day().at_start_of_day()), None);
        assert!(
            run(vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0), unfinished], &[])
                .earnings()
                .is_empty()
        );
        assert!(run(vec![], &[]).earnings().is_empty());
        let saved = SavedEarnings::default();
        let mut closed = TimeCardData::new()
            .with_employee(employee())
            .with_shifts(vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)])
            .with_calculation_start_date(LocalDate::of(2014, 6, 1));
        BreakPeriodPenaltyGroupByDayPostCalcRule::new(
            FixedEarningType(EarningType::new(
                EarningTypeId::from_u128(3),
                PropertyId::from_u128(1),
                "P",
                crate::common::enums::earn_type::EarnType::Regular,
                UOM::Hours,
            )),
            saved.clone(),
            FixedMinWage(0.0),
            Property,
            Clock(day()),
        )
        .execute_daily(day(), &mut closed, &item(&[]), "RS");
        assert!(closed.earnings().is_empty() && saved.0.borrow().is_empty());
    }

    #[test]
    fn the_daily_cap_counts_this_rule_items_earnings_for_the_date() {
        let mut prior = EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(1), HOME, EarningTypeId::from_u128(3), day(), 1.0, 10.0, EarningSource::Rule)
            .from_rule(RuleItemId::from_u128(2), Some(EmployeeShiftId::from_u128(1)));
        prior.calc_and_set_total_dollars();
        let (c, saved) = run_on(
            vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)],
            &[],
            vec![prior],
            LocalDate::of(2030, 1, 1),
        );
        assert!(saved.0.borrow().is_empty());
        assert_eq!(c.earnings().len(), 1);
    }

    /// The Java checks for an earning dated *today*, not the day being processed.
    #[test]
    fn only_one_earning_is_checked_against_today_not_the_processed_date() {
        let once = [
            (CHECK_FOR_ONLY_ONE_EARNING, "true"),
            (MAX_DAILY_PENALTY, "2"),
        ];
        // An earning of this rule item on another day than `day()`: blocks only when that day is "today".
        let other_day = LocalDate::of(2014, 5, 20);
        let mk = || {
            let mut e =
                EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(1), HOME, EarningTypeId::from_u128(3), other_day, 1.0, 10.0, EarningSource::Rule)
                    .from_rule(RuleItemId::from_u128(2), None);
            e.calc_and_set_total_dollars();
            e
        };
        let (c, _) = run_on(vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)], &once, vec![mk()], other_day);
        assert_eq!(
            c.earnings().len(),
            1,
            "today has this item's earning, so no penalty is written"
        );
        let (c, _) = run_on(
            vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)],
            &once,
            vec![mk()],
            LocalDate::of(2030, 1, 1),
        );
        assert_eq!(
            c.earnings().len(),
            2,
            "today has none, so the date being processed is not consulted"
        );
    }

    #[test]
    fn the_flsa_rate_and_other_earnings_price_the_penalty_as_in_the_shift_rule() {
        let mut extra = EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(1), HOME, EarningTypeId::from_u128(8), day(), 0.0, 2.5, EarningSource::Rule)
            .from_rule(RuleItemId::from_u128(77), Some(EmployeeShiftId::from_u128(1)));
        extra.calc_and_set_total_dollars();
        let (c, _) = run_on(
            vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)],
            &[(OTHER_EARNINGS, "[\"00000000-0000-0000-0000-000000000008\"]")],
            vec![extra],
            LocalDate::of(2030, 1, 1),
        );
        assert_eq!(written(&c)[0].rate(), 12.5);
        // FLSA with no data for the week writes nothing.
        let c = run(vec![shift(EmployeeShiftId::from_u128(1), HOME, 8.0)], &[(FLSA_RATE, "true")]);
        assert!(c.earnings().is_empty());
    }
}
