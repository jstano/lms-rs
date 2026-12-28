//! Port of `BreakPeriodPenaltyPostCalcRuleImpl` ("Break Period Penalty (Group by Shift)").
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/BreakPeriodPenaltyPostCalcRuleImpl.java`.
//!
//! Shift stage. The post-calc sibling of `shiftearning::break_period_penalty`, with
//! far more switches. Up to two penalties of `hoursPerPenalty` hours per shift (the
//! cap `maxDailyPenalty` counts this rule item's RULE earnings **on the shift's
//! date**, across shifts):
//!
//! **Runs only when** the shift has no errors and both times, its date is open, the
//! cap is not reached, and its net hours are **below** `maxHoursWorked`.
//!
//! **Breaks considered** (`getValidBreaks`): all of them when `checkMissingBreaks`
//! is off *or* the property's `bypassShiftLengthCheck` is on; otherwise only those at
//! least `minBreakLength` hours long. A break is "in range" of a limit if it starts
//! less than that many hours after the first IN. Breaks found are *used up*
//! (removed) so one break cannot satisfy two tests.
//!
//! **First break** (long enough = net hours ≥ `firstMinShiftLength`):
//! - long enough, `checkMissingBreaks`: the break in range of `firstBreakLimit`
//!   missing, or present but under `minBreakLength` → penalty; a good one is used up.
//! - long enough, otherwise: a break in range that is too short → penalty (used up
//!   either way); none in range but some other break exists → penalty, and the first
//!   remaining break is used up. **No break at all earns nothing** here.
//! - not long enough but `bypassShiftLengthCheck`: the same two checks, but only if
//!   at least one break exists (a missing break is excused on a short shift).
//!
//! **Second break**, only if the cap is still open, same shape with
//! `secMinShiftLength`/`secBreakLimit` and `" - second break"` appended to the note.
//! Two Java oddities carried over: with `bypassShiftLengthCheck` on a shift too short
//! for the second break, the **first**-break checks run again (not the second's); and
//! in `checkMissingBreaks` mode the second test does not use the break up.
//!
//! **`checkForOnlyOneEarning`**: before writing, if the card has *any* RULE earning
//! of the **same earning type** dated the shift's date (from any rule item), no
//! earning is written but the penalty still counts toward the cap.
//!
//! The earning is priced by [`earning_rate`](super::break_penalty_common::earning_rate),
//! dated and paid on the shift's date on the shift's job, attached to the shift,
//! with note `"Rule: <rule set> - Break Period Penalty (Group by Shift)"` plus the
//! suffix.

use ids::EarningTypeId;
use super::PostCalcRule;
use super::break_penalty_common::earning_rate;
use super::config::{
    BREAK_PERIOD_PENALTY_NAME, BreakPeriodPenaltyPostCalcRuleConfig, CHECK_FOR_ONLY_ONE_EARNING,
    CHECK_MISSING_BREAKS, FLSA_RATE, MAX_HOURS_WORKED, OTHER_EARNINGS,
};
use crate::common::dates::duration_in_fractional_hours;
use crate::common::enums::earning_source::EarningSource;
use crate::common::enums::punch_type::PunchType;
use crate::common::json_ids::ids_for_key;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::shiftearning::config::{
    ACTUAL_PUNCH_PROP, EARNING, FIRST_BREAK_LIMIT, FIRST_MIN_SHIFT_LENGTH, HOURS_PER_PENALTY,
    MAX_DAILY_PENALTY, MIN_BREAK_LENGTH, SEC_BREAK_LIMIT, SEC_MIN_SHIFT_LENGTH,
};
use crate::rules::algorithm::shiftearning::new_shift_earning;
use crate::rules::ports::{
    EarningTypePort, EmployeeEarningPort, MinWagePort, PropertyDataKey, PropertyDataPort,
    PropertyPort,
};
use crate::rules::rule_config::RuleConfig;
use date_range_rs::datetimerange::date_time_range::DateTimeRange;
use joda_rs::LocalDateTime;
use std::cell::RefCell;

/// `BreakPeriodPenaltyPostCalcRuleImpl`.
pub struct BreakPeriodPenaltyPostCalcRule<
    T: EarningTypePort,
    E: EmployeeEarningPort,
    M: MinWagePort,
    P: PropertyPort,
    D: PropertyDataPort,
> {
    earning_types: T,
    earnings: RefCell<E>,
    min_wage: M,
    property: P,
    property_data: D,
}

/// The rule's per-execution fields (Java keeps them on the instance).
struct Run<'a> {
    shift: &'a EmployeeShift,
    rule_item: &'a RuleItem,
    description: String,
    earning_id: Option<EarningTypeId>,
    max_daily: i32,
    hours_penalty: f64,
    min_break: f64,
    first_min_shift: f64,
    second_min_shift: f64,
    first_limit: f64,
    second_limit: f64,
    use_flsa: bool,
    other_earnings: Vec<EarningTypeId>,
    check_missing: bool,
    max_hours: f64,
    allow_one_per_day: bool,
    bypass: bool,
    shift_hours: f64,
    in_start: Option<LocalDateTime>,
    breaks: Vec<DateTimeRange>,
    penalty_count: i32,
}

impl Run<'_> {
    fn max_reached(&self) -> bool {
        self.penalty_count >= self.max_daily
    }
    fn long_enough_first(&self) -> bool {
        self.shift_hours >= self.first_min_shift
    }
    fn long_enough_second(&self) -> bool {
        self.shift_hours >= self.second_min_shift
    }
    /// `findBreakWithinRangeOf`: index of the first break starting before `hours`.
    fn find_break_within(&self, hours: f64) -> Option<usize> {
        let in_start = self.in_start?;
        self.breaks
            .iter()
            .position(|b| duration_in_fractional_hours(in_start, b.start()) < hours)
    }
    fn too_short(&self, index: usize) -> bool {
        self.breaks[index].duration().fractional_hours() < self.min_break
    }
}

impl<
    T: EarningTypePort,
    E: EmployeeEarningPort,
    M: MinWagePort,
    P: PropertyPort,
    D: PropertyDataPort,
> BreakPeriodPenaltyPostCalcRule<T, E, M, P, D>
{
    /// Build the rule over the ports it reads and writes through.
    pub fn new(earning_types: T, earnings: E, min_wage: M, property: P, property_data: D) -> Self {
        Self {
            earning_types,
            earnings: RefCell::new(earnings),
            min_wage,
            property,
            property_data,
        }
    }

    // ---- first break ----

    fn first_break(&self, run: &mut Run, card: &mut dyn TimeCard) {
        if run.bypass && !run.long_enough_first() {
            self.when_a_break_exists(run, card, run.first_limit, "");
        } else if run.long_enough_first() {
            if run.check_missing {
                self.first_break_period_too_short(run, card);
            } else {
                self.break_short_or_late(run, card, run.first_limit, "");
            }
        }
    }

    /// `addPenaltyIfFirstBreakNotMissingButPeriodTooShort` /
    /// `addPenaltyIfBreakNotMissingButShortOrLate`: only if a break exists, and
    /// which of the two checks runs depends on `checkMissingBreaks`.
    fn when_a_break_exists(
        &self,
        run: &mut Run,
        card: &mut dyn TimeCard,
        limit: f64,
        suffix: &str,
    ) {
        if run.check_missing {
            if !run.breaks.is_empty() {
                self.first_break_period_too_short(run, card);
            }
        } else if !run.breaks.is_empty() {
            self.break_short_or_late(run, card, limit, suffix);
        }
    }

    /// `addPenaltyIfFirstBreakPeriodTooShort`.
    fn first_break_period_too_short(&self, run: &mut Run, card: &mut dyn TimeCard) {
        match run.find_break_within(run.first_limit) {
            Some(index) => {
                let short = run.too_short(index);
                run.breaks.remove(index);
                if short {
                    self.add_penalty(run, card, "");
                }
            }
            None => self.add_penalty(run, card, ""),
        }
    }

    /// `addPenaltyIfBreakShortOrLate`.
    fn break_short_or_late(
        &self,
        run: &mut Run,
        card: &mut dyn TimeCard,
        limit: f64,
        suffix: &str,
    ) {
        match run.find_break_within(limit) {
            Some(index) => {
                if run.too_short(index) {
                    self.add_penalty(run, card, suffix);
                }
                run.breaks.remove(index);
            }
            None if !run.breaks.is_empty() => {
                self.add_penalty(run, card, suffix);
                run.breaks.remove(0);
            }
            None => {}
        }
    }

    // ---- second break ----

    fn second_break(&self, run: &mut Run, card: &mut dyn TimeCard) {
        if run.bypass && !run.long_enough_second() {
            // Sic: the *first* break's limit and checks, as in Java.
            self.when_a_break_exists(run, card, run.first_limit, "");
        } else if run.long_enough_second() {
            if run.check_missing {
                let missing_or_short = match run.find_break_within(run.second_limit) {
                    None => true,
                    Some(index) => run.too_short(index),
                };
                if missing_or_short {
                    self.add_penalty(run, card, " - second break");
                }
            } else {
                self.break_short_or_late(run, card, run.second_limit, " - second break");
            }
        }
    }

    /// `addPenaltyForInsufficientBreak`.
    fn add_penalty(&self, run: &mut Run, card: &mut dyn TimeCard, suffix: &str) {
        let date = run.shift.shift_date();
        if run.allow_one_per_day
            && card.earnings().iter().any(|e| {
                e.earning_date() == date
                    && e.source() == EarningSource::Rule
                    && Some(e.earning_type_id()) == run.earning_id
            })
        {
            run.penalty_count += 1;
            return;
        }
        // Divergence 139: Java dereferences null for each of these.
        let Some(earning_type) = run
            .earning_id
            .and_then(|id| self.earning_types.find_by_id(id))
        else {
            return;
        };
        let Some(rate) = earning_rate(
            card,
            run.shift,
            &earning_type,
            run.use_flsa,
            &run.other_earnings,
            &self.min_wage,
            &self.property,
        ) else {
            return;
        };
        let mut earning = new_shift_earning(run.shift, earning_type.id(), run.rule_item, true);
        earning.set_hours(run.hours_penalty);
        earning.set_rate(rate);
        earning.calc_and_set_total_dollars();
        earning.set_note(format!("{}{suffix}", run.description));

        card.earnings_mut().push(earning.clone());
        self.earnings.borrow_mut().save(earning);
        run.penalty_count += 1;
    }
}

impl<
    T: EarningTypePort,
    E: EmployeeEarningPort,
    M: MinWagePort,
    P: PropertyPort,
    D: PropertyDataPort,
> PostCalcRule for BreakPeriodPenaltyPostCalcRule<T, E, M, P, D>
{
    fn execute_shift(
        &self,
        shift: &mut EmployeeShift,
        time_card: &mut dyn TimeCard,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) {
        let shift: &EmployeeShift = shift;
        let params = rule_item
            .params()
            .fixed(&BreakPeriodPenaltyPostCalcRuleConfig.default_values());
        let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
        let min_break = params.double_at(MIN_BREAK_LENGTH);
        let check_missing = params.bool_at(CHECK_MISSING_BREAKS);
        let Some(property_id) = time_card.employee().map(|e| e.property_id()) else {
            return;
        };
        let bypass = self
            .property_data
            .value_as_boolean(property_id, PropertyDataKey::BypassShiftLengthCheck)
            .unwrap_or(false);

        let all_breaks = shift.breaks_using(use_actual);
        let breaks = if !check_missing || bypass {
            all_breaks
        } else {
            all_breaks
                .into_iter()
                .filter(|b| b.duration().fractional_hours() >= min_break)
                .collect()
        };
        let penalty_count = time_card
            .earnings()
            .iter()
            .filter(|e| {
                e.earning_date() == shift.shift_date()
                    && e.source() == EarningSource::Rule
                    && e.rule_item_id() == Some(rule_item.id())
            })
            .count() as i32;

        let mut run = Run {
            shift,
            rule_item,
            description: format!("Rule: {rule_set_name} - {BREAK_PERIOD_PENALTY_NAME}"),
            earning_id: params.id_at(EARNING),
            max_daily: params.int_at(MAX_DAILY_PENALTY),
            hours_penalty: params.double_at(HOURS_PER_PENALTY),
            min_break,
            first_min_shift: params.double_at(FIRST_MIN_SHIFT_LENGTH),
            second_min_shift: params.double_at(SEC_MIN_SHIFT_LENGTH),
            first_limit: params.double_at(FIRST_BREAK_LIMIT),
            second_limit: params.double_at(SEC_BREAK_LIMIT),
            use_flsa: params.bool_at(FLSA_RATE),
            other_earnings: ids_for_key(OTHER_EARNINGS, &params),
            check_missing,
            max_hours: params.double_at(MAX_HOURS_WORKED),
            allow_one_per_day: params.bool_at(CHECK_FOR_ONLY_ONE_EARNING),
            bypass,
            shift_hours: shift.net_hours_using(use_actual),
            in_start: shift.punch_time_of_type(PunchType::In, use_actual),
            breaks,
            penalty_count,
        };

        let should_run = !shift.has_errors()
            && shift.has_both_times()
            && time_card.is_open_for_editing_for_shift(shift)
            && !run.max_reached()
            && run.shift_hours < run.max_hours;
        if !should_run {
            return;
        }
        self.first_break(&mut run, time_card);
        if !run.max_reached() {
            self.second_break(&mut run, time_card);
        }
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeEarningId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, EmployeeShiftPunchId, JobId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::common::enums::uom::UOM;
    use crate::entity::earning_type::EarningType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_earning::EmployeeEarning;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::flsa_data::FlsaData;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::dailyearning::fixtures::{
        FixedEarningType, FixedMinWage, SavedEarnings,
    };
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;
    use std::collections::HashMap;

    const JOB: JobId = JobId::from_u128(9);
    pub const NOTE: &str = "Rule: RS - Break Period Penalty (Group by Shift)";

    pub struct Property;
    impl PropertyPort for Property {
        fn period_end_date(&self, _p: PropertyId) -> LocalDate {
            LocalDate::of(2014, 5, 10) // a Saturday: weeks run Sunday-Saturday
        }
    }
    pub struct Bypass(pub bool);
    impl PropertyDataPort for Bypass {
        fn value(&self, _p: PropertyId, _k: PropertyDataKey) -> Option<String> {
            None
        }
        fn value_as_double(&self, _p: PropertyId, _k: PropertyDataKey) -> Option<f64> {
            None
        }
        fn value_as_boolean(&self, _p: PropertyId, _k: PropertyDataKey) -> Option<bool> {
            Some(self.0)
        }
    }

    fn at(h: i32, m: i32) -> LocalDateTime {
        LocalDateTime::of(2014, 5, 6, h, m, 0)
    }
    fn p(id: EmployeeShiftPunchId, t: PunchType, when: LocalDateTime) -> EmployeeShiftPunch {
        EmployeeShiftPunch::new(id, t, PunchSource::Clock, when)
    }
    /// IN 06:00, OUT at `out_hour`; breaks `(hours after the IN, minutes long)`.
    pub fn shift(out_hour: i32, breaks: &[(i64, i64)], net: f64) -> EmployeeShift {
        let start = at(6, 0);
        let mut punches = vec![p(EmployeeShiftPunchId::from_u128(1), PunchType::In, start)];
        let mut id = 2;
        for (after_in, len) in breaks {
            let b = start.plus_hours(*after_in);
            punches.push(p(EmployeeShiftPunchId::from_u128(id), PunchType::Break, b));
            punches.push(p(EmployeeShiftPunchId::from_u128(id + 1), PunchType::Back, b.plus_minutes(*len)));
            id += 2;
        }
        punches.push(p(EmployeeShiftPunchId::from_u128(id), PunchType::Out, at(out_hour, 0)));
        EmployeeShift::test(
            EmployeeShiftId::from_u128(7),
            EmployeeId::from_u128(1),
            JOB,
            LocalDate::of(2014, 5, 6),
            ShiftType::Actual,
            punches,
        )
        .with_times(Some(start), Some(at(out_hour, 0)))
        .with_net_hours(net)
    }
    pub fn employee() -> Employee {
        Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JOB,
                LocalDate::of(2014, 1, 1),
                LocalDate::of(2015, 1, 1),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p = rule_params! {
            EARNING => "00000000-0000-0000-0000-000000000003", FIRST_BREAK_LIMIT => "5", FIRST_MIN_SHIFT_LENGTH => "5", MIN_BREAK_LENGTH => "0.5",
            SEC_BREAK_LIMIT => "10", SEC_MIN_SHIFT_LENGTH => "10", MAX_DAILY_PENALTY => "1",
            HOURS_PER_PENALTY => "1", ACTUAL_PUNCH_PROP => "false"
        };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(2), RuleSetId::from_u128(1), "item", RuleClass::BreakPeriodPenaltyPcr, p)
    }
    fn type_with(min_wage: bool) -> FixedEarningType {
        FixedEarningType(
            EarningType::new(
                EarningTypeId::from_u128(3),
                PropertyId::from_u128(1),
                "Penalty",
                crate::common::enums::earn_type::EarnType::Regular,
                UOM::Hours,
            )
            .with_flags(min_wage, false, false, false),
        )
    }
    fn run_with(
        s: &EmployeeShift,
        extra: &[(&str, &str)],
        prior: Vec<EmployeeEarning>,
        bypass: bool,
        card: TimeCardData,
    ) -> (TimeCardData, SavedEarnings) {
        let saved = SavedEarnings::default();
        let mut c = card
            .with_employee(employee())
            .with_shifts(vec![s.clone()])
            .with_earnings(prior);
        let mut s = s.clone();
        BreakPeriodPenaltyPostCalcRule::new(
            type_with(false),
            saved.clone(),
            FixedMinWage(0.0),
            Property,
            Bypass(bypass),
        )
        .execute_shift(&mut s, &mut c, &item(extra), "RS");
        (c, saved)
    }
    fn run(s: &EmployeeShift, extra: &[(&str, &str)]) -> TimeCardData {
        run_with(s, extra, vec![], false, TimeCardData::new()).0
    }
    fn penalties(c: &TimeCardData) -> Vec<(f64, String)> {
        c.earnings()
            .iter()
            .filter(|e| e.rule_item_id() == Some(RuleItemId::from_u128(2)))
            .map(|e| (e.hours(), e.note().to_string()))
            .collect()
    }

    #[test]
    fn a_long_shift_with_no_break_is_penalised_in_check_missing_mode() {
        let c = run(&shift(13, &[], 7.0), &[]);
        let e = &c.earnings()[0];
        assert_eq!((e.hours(), e.rate(), e.total_dollars()), (1.0, 10.0, 10.0));
        assert_eq!(e.note(), NOTE);
        assert_eq!(
            (e.shift_id(), e.job_id(), e.earning_date()),
            (Some(EmployeeShiftId::from_u128(7)), JOB, LocalDate::of(2014, 5, 6))
        );
        assert_eq!(e.source(), EarningSource::Rule);
    }

    #[test]
    fn a_short_shift_and_a_good_break_earn_nothing() {
        assert!(run(&shift(10, &[], 4.0), &[]).earnings().is_empty());
        assert!(run(&shift(13, &[(3, 30)], 6.5), &[]).earnings().is_empty());
    }

    #[test]
    fn a_too_short_break_is_filtered_so_the_shift_counts_as_missing() {
        // 10-minute break at hour 3, minimum 30: filtered out in check-missing mode.
        let c = run(&shift(13, &[(3, 10)], 6.8), &[]);
        assert_eq!(penalties(&c).len(), 1);
    }

    #[test]
    fn a_break_starting_too_late_does_not_satisfy_the_first_test() {
        let c = run(&shift(13, &[(6, 30)], 6.5), &[]);
        assert_eq!(penalties(&c).len(), 1);
    }

    #[test]
    fn the_second_penalty_needs_the_cap_open_and_a_missing_second_break() {
        // 12-hour shift, one early break only; cap 2.
        let s = shift(18, &[(3, 30)], 11.5);
        let c = run(&s, &[(MAX_DAILY_PENALTY, "2")]);
        assert_eq!(penalties(&c), vec![(1.0, format!("{NOTE} - second break"))]);
        // The early break is used up by the first test, so the second is missing
        // whatever the cap: the default cap of 1 is still open (nothing paid yet).
        assert_eq!(penalties(&run(&s, &[])).len(), 1);
        // No breaks at all: both penalties with a cap of 2, only the first with 1.
        let none = shift(18, &[], 12.0);
        assert_eq!(penalties(&run(&none, &[(MAX_DAILY_PENALTY, "2")])).len(), 2);
        assert_eq!(penalties(&run(&none, &[])), vec![(1.0, NOTE.to_string())]);
    }

    #[test]
    fn hours_at_or_over_the_maximum_run_nothing() {
        let s = shift(13, &[], 7.0);
        assert!(run(&s, &[(MAX_HOURS_WORKED, "7")]).earnings().is_empty());
        assert_eq!(penalties(&run(&s, &[(MAX_HOURS_WORKED, "7.5")])).len(), 1);
    }

    #[test]
    fn without_check_missing_a_missing_break_earns_nothing_but_a_late_one_does() {
        let off = [(CHECK_MISSING_BREAKS, "false")];
        assert!(run(&shift(13, &[], 7.0), &off).earnings().is_empty());
        // A break exists but starts after the 5-hour limit: penalty, and it is used up.
        let late = run(&shift(14, &[(6, 30)], 7.5), &off);
        assert_eq!(penalties(&late).len(), 1);
        // A break in range that is too short: penalty.
        let short = run(&shift(14, &[(3, 10)], 7.8), &off);
        assert_eq!(penalties(&short).len(), 1);
        // A good break: none.
        assert!(run(&shift(14, &[(3, 30)], 7.5), &off).earnings().is_empty());
    }

    #[test]
    fn bypassing_the_shift_length_check_excuses_a_missing_break_on_a_short_shift_only() {
        let s = shift(10, &[], 4.0);
        let (c, _) = run_with(&s, &[], vec![], true, TimeCardData::new());
        assert!(c.earnings().is_empty(), "short shift, no break: excused");
        // With a break that is late: the short-shift path checks it.
        let short_late = shift(10, &[(3, 10)], 3.8);
        let (c, _) = run_with(&short_late, &[], vec![], true, TimeCardData::new());
        assert_eq!(
            penalties(&c).len(),
            1,
            "too-short break, kept because bypass skips the filter"
        );
        // A long shift is checked as usual.
        let (c, _) = run_with(&shift(13, &[], 7.0), &[], vec![], true, TimeCardData::new());
        assert_eq!(penalties(&c).len(), 1);
    }

    #[test]
    fn the_cap_counts_this_rule_items_penalties_that_day() {
        let mut prior = EmployeeEarning::new(
            EmployeeEarningId::from_u128(0),
            EmployeeId::from_u128(1),
            JOB,
            EarningTypeId::from_u128(3),
            LocalDate::of(2014, 5, 6),
            1.0,
            10.0,
            EarningSource::Rule,
        )
        .from_rule(RuleItemId::from_u128(2), Some(EmployeeShiftId::from_u128(99)));
        prior.calc_and_set_total_dollars();
        let (c, saved) = run_with(
            &shift(13, &[], 7.0),
            &[],
            vec![prior],
            false,
            TimeCardData::new(),
        );
        assert!(saved.0.borrow().is_empty());
        assert_eq!(c.earnings().len(), 1);
        let mut other = EmployeeEarning::new(
            EmployeeEarningId::from_u128(0),
            EmployeeId::from_u128(1),
            JOB,
            EarningTypeId::from_u128(3),
            LocalDate::of(2014, 5, 6),
            1.0,
            10.0,
            EarningSource::Rule,
        )
        .from_rule(RuleItemId::from_u128(5), Some(EmployeeShiftId::from_u128(99)));
        other.calc_and_set_total_dollars();
        let (c, _) = run_with(
            &shift(13, &[], 7.0),
            &[],
            vec![other],
            false,
            TimeCardData::new(),
        );
        assert_eq!(
            c.earnings().len(),
            2,
            "another rule item's penalty does not count"
        );
    }

    #[test]
    fn only_one_earning_per_day_suppresses_the_write_but_still_counts_the_penalty() {
        // Any RULE earning of the same type that day blocks it - even another rule item's.
        let mut other = EmployeeEarning::new(
            EmployeeEarningId::from_u128(0),
            EmployeeId::from_u128(1),
            JOB,
            EarningTypeId::from_u128(3),
            LocalDate::of(2014, 5, 6),
            1.0,
            10.0,
            EarningSource::Rule,
        )
        .from_rule(RuleItemId::from_u128(5), None);
        other.calc_and_set_total_dollars();
        let one = [
            (CHECK_FOR_ONLY_ONE_EARNING, "true"),
            (MAX_DAILY_PENALTY, "2"),
        ];
        let (c, saved) = run_with(
            &shift(18, &[], 12.0),
            &one,
            vec![other],
            false,
            TimeCardData::new(),
        );
        assert!(saved.0.borrow().is_empty());
        assert_eq!(c.earnings().len(), 1, "only the pre-existing earning");
    }

    #[test]
    fn errored_unfinished_or_closed_shifts_are_skipped() {
        let errored = shift(13, &[], 7.0).with_errors(vec![ShiftErrorType::MissingOut]);
        assert!(run(&errored, &[]).earnings().is_empty());
        let unfinished = shift(13, &[], 7.0).with_times(Some(at(6, 0)), None);
        assert!(run(&unfinished, &[]).earnings().is_empty());
        let closed = TimeCardData::new().with_calculation_start_date(LocalDate::of(2014, 6, 1));
        let (c, _) = run_with(&shift(13, &[], 7.0), &[], vec![], false, closed);
        assert!(c.earnings().is_empty());
    }

    #[test]
    fn the_rate_adds_other_earnings_on_the_shift_and_honours_minimum_wage() {
        let mut shift_earning = EmployeeEarning::new(
            EmployeeEarningId::from_u128(0),
            EmployeeId::from_u128(1),
            JOB,
            EarningTypeId::from_u128(8),
            LocalDate::of(2014, 5, 6),
            0.0,
            2.5,
            EarningSource::Rule,
        )
        .from_rule(RuleItemId::from_u128(77), Some(EmployeeShiftId::from_u128(7)));
        shift_earning.calc_and_set_total_dollars();
        let mut unrelated = EmployeeEarning::new(
            EmployeeEarningId::from_u128(0),
            EmployeeId::from_u128(1),
            JOB,
            EarningTypeId::from_u128(9),
            LocalDate::of(2014, 5, 6),
            0.0,
            100.0,
            EarningSource::Rule,
        )
        .from_rule(RuleItemId::from_u128(77), Some(EmployeeShiftId::from_u128(7)));
        unrelated.calc_and_set_total_dollars();
        let (c, _) = run_with(
            &shift(13, &[], 7.0),
            &[(OTHER_EARNINGS, "[\"00000000-0000-0000-0000-000000000008\"]")],
            vec![shift_earning, unrelated],
            false,
            TimeCardData::new(),
        );
        let written = c
            .earnings()
            .iter()
            .find(|e| e.rule_item_id() == Some(RuleItemId::from_u128(2)))
            .unwrap();
        assert_eq!(written.rate(), 12.5);

        // Minimum wage lifts the rate when the type asks for it.
        let saved = SavedEarnings::default();
        let s = shift(13, &[], 7.0);
        let mut card = TimeCardData::new()
            .with_employee(employee())
            .with_shifts(vec![s.clone()]);
        let mut s2 = s.clone();
        BreakPeriodPenaltyPostCalcRule::new(
            type_with(true),
            saved,
            FixedMinWage(15.0),
            Property,
            Bypass(false),
        )
        .execute_shift(&mut s2, &mut card, &item(&[]), "RS");
        assert_eq!(card.earnings()[0].rate(), 15.0);
    }

    #[test]
    fn the_flsa_rate_replaces_the_job_rate_for_the_shifts_work_week() {
        let week_end = LocalDate::of(2014, 5, 10);
        let flsa = HashMap::from([(
            week_end,
            FlsaData::new(week_end, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 11.0, 13.0),
        )]);
        let (c, _) = run_with(
            &shift(13, &[], 7.0),
            &[(FLSA_RATE, "true")],
            vec![],
            false,
            TimeCardData::new().with_flsa_data(flsa),
        );
        assert_eq!(c.earnings()[0].rate(), 13.0, "the at-minimum-wage figure");
        // No FLSA data for the week: nothing is written (Java would NPE).
        let (c, _) = run_with(
            &shift(13, &[], 7.0),
            &[(FLSA_RATE, "true")],
            vec![],
            false,
            TimeCardData::new(),
        );
        assert!(c.earnings().is_empty());
    }
}
