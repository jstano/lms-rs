//! Port of `PostCalcRunner`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/calcshift/rules/PostCalcRunner.java`.
//!
//! Drives the `postcalc` family over a time card in four stages, in order:
//!
//! 1. **Shift** — every shift open for editing, with the `POST_CALC` rule set of
//!    the shift's *own* job on the shift's date.
//! 2. **Daily** — if the card has shifts or earnings, every date from the
//!    calculation start date to `maxActualDate` (**not** extended to the pay period's
//!    end, unlike the weekly stage), with the rule set of the employee's **last home
//!    job in the current pay period** — the same job for every date, resolved as of
//!    the date.
//! 3. **Weekly** — if the card has shifts or earnings, each work week (ending on the
//!    property's period end date's weekday) containing a date from the calculation
//!    start to `max(maxActualDate, current pay period end)`.
//! 4. **Pay period** — if the card has shifts or earnings, the current pay period.
//!
//! Weekly and pay-period stages resolve their rule set from the employee's **last
//! home job in that range**, as of the earlier of that job's end date and the range's
//! end date; no home job, no run.
//!
//! In each stage the rule set's items run **in rule-set order, unsorted** — unlike
//! the differential runners, there is no priority sort here — and a rule only does
//! anything in the stage it belongs to (Java's `instanceof` filter; here every
//! [`PostCalcRule`] stage method defaults to a no-op). Nothing is cleared first.
//!
//! Java resolves rule sets through `RuleUtils`; here the caller supplies
//! `rule_set_for(job_id, date)`, as for the other runners.

use ids::JobId;
use crate::entity::rule_set::RuleSet;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::postcalc::PostCalcRule;
use crate::rules::dispatch::RuleRegistry;
use crate::rules::ports::PropertyPort;
use date_range_rs::DateRange;
use date_range_rs::daterange::weekly_date_range::WeeklyDateRange;
use joda_rs::LocalDate;

/// Runs the post-calc family over a time card.
pub struct PostCalcRunner<'r, P: PropertyPort> {
    registry: &'r dyn RuleRegistry<dyn PostCalcRule>,
    property: P,
}

impl<'r, P: PropertyPort> PostCalcRunner<'r, P> {
    /// Build the runner over the family's dispatch and the property port.
    pub fn new(registry: &'r dyn RuleRegistry<dyn PostCalcRule>, property: P) -> Self {
        Self { registry, property }
    }

    /// `runRules(ActualsTimeCard)`: shift, daily, weekly, then pay-period rules.
    pub fn run_rules<'a>(
        &self,
        time_card: &mut dyn TimeCard,
        rule_set_for: impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) {
        self.run_shift_rules(time_card, &rule_set_for);
        self.run_daily_rules(time_card, &rule_set_for);
        self.run_weekly_rules(time_card, &rule_set_for);
        self.run_pay_period_rules(time_card, &rule_set_for);
    }

    fn run_shift_rules<'a>(
        &self,
        time_card: &mut dyn TimeCard,
        rule_set_for: &impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) {
        // Java streams the live list; the rules add earnings, never shifts.
        let count = time_card.shifts().len();
        for index in 0..count {
            if !time_card.is_open_for_editing_for_shift(&time_card.shifts()[index]) {
                continue;
            }
            let (job_id, date) = {
                let shift = &time_card.shifts()[index];
                (shift.job_id(), shift.shift_date())
            };
            let Some(rule_set) = rule_set_for(job_id, date) else {
                continue;
            };
            // Take the shift out, run the rules on it, put it back: rules mutate it
            // while also reading and writing the card (see `PostCalcRule::execute_shift`).
            let mut shift = time_card.shifts()[index].clone();
            for item in rule_set.rule_items() {
                if let Some(rule) = self.registry.rule_for(item.rule_class()) {
                    rule.execute_shift(&mut shift, time_card, item, rule_set.name());
                }
            }
            time_card.shifts_mut()[index] = shift;
        }
    }

    fn run_daily_rules<'a>(
        &self,
        time_card: &mut dyn TimeCard,
        rule_set_for: &impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) {
        if !time_card.has_shifts_or_earnings() {
            return;
        }
        let first = time_card.calculation_start_date();
        let last = time_card.max_actual_date();
        let mut date = first;
        // Java builds `ArbitraryDateRange.of(first, last)`; a start after the end
        // is treated as no dates (divergence 141).
        while date <= last {
            let current = *time_card.current_pay_period();
            let Some(home_job_id) = time_card
                .employee()
                .and_then(|e| e.last_home_employee_job_status_for_period(&current))
                .map(|home| home.job_id())
            else {
                date = date.plus_days(1);
                continue;
            };
            if let Some(rule_set) = rule_set_for(home_job_id, date) {
                for item in rule_set.rule_items() {
                    if let Some(rule) = self.registry.rule_for(item.rule_class()) {
                        rule.execute_daily(date, time_card, item, rule_set.name());
                    }
                }
            }
            date = date.plus_days(1);
        }
    }

    fn run_weekly_rules<'a>(
        &self,
        time_card: &mut dyn TimeCard,
        rule_set_for: &impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) {
        if !time_card.has_shifts_or_earnings() {
            return;
        }
        let Some(employee) = time_card.employee() else {
            return;
        };
        let weeks =
            WeeklyDateRange::with_end_date(self.property.period_end_date(employee.property_id()));
        let pay_period_end = time_card.current_pay_period().end_date();
        let max_actual = time_card.max_actual_date();
        let last = if pay_period_end > max_actual {
            pay_period_end
        } else {
            max_actual
        };
        for work_week in weeks.ranges_containing_span(time_card.calculation_start_date(), last) {
            let Some(rule_set) = Self::rule_set_for_range(time_card, &work_week, rule_set_for)
            else {
                continue;
            };
            for item in rule_set.rule_items() {
                if let Some(rule) = self.registry.rule_for(item.rule_class()) {
                    rule.execute_weekly(time_card, &work_week, item, rule_set.name());
                }
            }
        }
    }

    fn run_pay_period_rules<'a>(
        &self,
        time_card: &mut dyn TimeCard,
        rule_set_for: &impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) {
        if !time_card.has_shifts_or_earnings() {
            return;
        }
        let pay_period = *time_card.current_pay_period();
        let Some(rule_set) = Self::rule_set_for_range(time_card, &pay_period, rule_set_for) else {
            return;
        };
        for item in rule_set.rule_items() {
            if let Some(rule) = self.registry.rule_for(item.rule_class()) {
                rule.execute_pay_period(time_card, &pay_period, item, rule_set.name());
            }
        }
    }

    /// `getRuleSetForDateRange`: the last home job in the range, resolved as of the
    /// earlier of its end date and the range's end date.
    fn rule_set_for_range<'a>(
        time_card: &dyn TimeCard,
        period: &DateRange,
        rule_set_for: &impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) -> Option<&'a RuleSet> {
        let home = time_card
            .employee()?
            .last_home_employee_job_status_for_period(period)?;
        let adjusted = if home.end_date() < period.end_date() {
            home.end_date()
        } else {
            period.end_date()
        };
        rule_set_for(home.job_id(), adjusted)
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeEarningId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, PropertyId, RuleItemId, RuleSetId, UserId};
    use crate::entity::hours_distribution_type::HoursDistributionType;
    use super::*;
    use crate::common::enums::earning_source::EarningSource;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_earning::EmployeeEarning;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::hours_distribution::HoursDistribution;
    use crate::entity::rule_item::RuleItem;
    use crate::entity::time_card::TimeCardData;
    use crate::rules::rule_class::RuleClass;
    use crate::rules::rule_type::RuleType;
    use std::cell::RefCell;
    use std::rc::Rc;

    const HOME_JOB: JobId = JobId::from_u128(10);
    const OTHER_JOB: JobId = JobId::from_u128(11);
    type Log = Rc<RefCell<Vec<String>>>;

    fn d(day: i32) -> LocalDate {
        LocalDate::of(2014, 5, day)
    }

    /// Logs every call it receives, per stage.
    struct Spy(Log);
    impl PostCalcRule for Spy {
        fn execute_shift(
            &self,
            shift: &mut EmployeeShift,
            _c: &mut dyn TimeCard,
            item: &RuleItem,
            set: &str,
        ) {
            self.0
                .borrow_mut()
                .push(format!("shift {} item{} {set}", shift.id().uuid().as_u128(), item.id().uuid().as_u128()));
        }
        fn execute_daily(
            &self,
            date: LocalDate,
            _c: &mut dyn TimeCard,
            item: &RuleItem,
            set: &str,
        ) {
            self.0
                .borrow_mut()
                .push(format!("daily {date} item{} {set}", item.id().uuid().as_u128()));
        }
        fn execute_weekly(
            &self,
            _c: &mut dyn TimeCard,
            week: &DateRange,
            item: &RuleItem,
            set: &str,
        ) {
            self.0.borrow_mut().push(format!(
                "weekly {}..{} item{} {set}",
                week.start_date(),
                week.end_date(),
                item.id().uuid().as_u128()
            ));
        }
        fn execute_pay_period(
            &self,
            _c: &mut dyn TimeCard,
            p: &DateRange,
            item: &RuleItem,
            set: &str,
        ) {
            self.0.borrow_mut().push(format!(
                "period {}..{} item{} {set}",
                p.start_date(),
                p.end_date(),
                item.id().uuid().as_u128()
            ));
        }
    }
    /// A rule that approves shifts, to show the shift is written back.
    struct Marks;
    impl PostCalcRule for Marks {
        fn execute_shift(
            &self,
            shift: &mut EmployeeShift,
            _c: &mut dyn TimeCard,
            _i: &RuleItem,
            _s: &str,
        ) {
            shift.approve(UserId::from_u128(5), LocalDate::of(2014, 5, 7).at_start_of_day());
        }
    }
    struct Registry {
        spy: Spy,
        marks: Marks,
    }
    impl RuleRegistry<dyn PostCalcRule> for Registry {
        fn rule_type(&self) -> RuleType {
            RuleType::PostCalc
        }
        fn rule_for(&self, rule_class: RuleClass) -> Option<&(dyn PostCalcRule + 'static)> {
            match rule_class {
                RuleClass::TipMakeUpPcr => Some(&self.spy),
                RuleClass::ApproveBySchedPcr => Some(&self.marks),
                _ => None,
            }
        }
    }
    struct Property;
    impl PropertyPort for Property {
        fn period_end_date(&self, _p: PropertyId) -> LocalDate {
            d(10) // a Saturday: weeks run Sunday-Saturday
        }
    }

    fn registry() -> (Registry, Log) {
        let log: Log = Rc::default();
        (
            Registry {
                spy: Spy(log.clone()),
                marks: Marks,
            },
            log,
        )
    }
    fn item(id: RuleItemId, class: RuleClass) -> RuleItem {
        RuleItem::new(id, RuleSetId::from_u128(1), "item", class, Default::default())
    }
    fn set(name: &str, items: Vec<RuleItem>) -> RuleSet {
        RuleSet::new(RuleSetId::from_u128(1), PropertyId::from_u128(1), name, RuleType::PostCalc, 0, items)
    }
    fn employee() -> Employee {
        let status = |id, job, from, to, home| {
            EmployeeJobStatus::test(id, EmployeeId::from_u128(1), job, from, to, EmployeePayType::Hourly, 10.0, home)
        };
        Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![
                status(EmployeeJobStatusId::from_u128(1), HOME_JOB, d(1).minus_years(1), d(1).plus_years(1), true),
                status(EmployeeJobStatusId::from_u128(2), OTHER_JOB, d(1).minus_years(1), d(1).plus_years(1), false),
            ],
        )
    }
    fn shift(id: EmployeeShiftId, job: JobId, day: i32) -> EmployeeShift {
        EmployeeShift::test(id, EmployeeId::from_u128(1), job, d(day), ShiftType::Actual, vec![])
            .with_hours_distributions(vec![HoursDistribution::new(PropertyId::from_u128(1), d(day), Some(HoursDistributionType::REGULAR_ID), 8.0, 0.0)])
    }
    /// Pay period 4-17 May; calculation starts the 4th.
    fn card(shifts: Vec<EmployeeShift>) -> TimeCardData {
        TimeCardData::new()
            .with_employee(employee())
            .with_shifts(shifts)
            .with_current_pay_period(DateRange::new(d(4), d(17)))
            .with_calculation_start_date(d(4))
    }
    fn run(card: &mut TimeCardData, sets: &RuleSet) -> Log {
        let (reg, log) = registry();
        PostCalcRunner::new(&reg, Property).run_rules(card, |_, _| Some(sets));
        log
    }

    #[test]
    fn stages_run_in_order_shift_daily_weekly_pay_period() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr)]);
        let mut c = card(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)]);
        let log = run(&mut c, &rs);
        let calls = log.borrow().clone();
        let stages: Vec<&str> = calls.iter().map(|l| l.split(' ').next().unwrap()).collect();
        let mut seen = stages.clone();
        seen.dedup();
        assert_eq!(seen, vec!["shift", "daily", "weekly", "period"]);
        assert_eq!(calls[0], "shift 7 item1 RS");
    }

    #[test]
    fn the_daily_stage_stops_at_the_last_actual_date_not_the_pay_period_end() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr)]);
        let mut c = card(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)]);
        let dailies: Vec<String> = run(&mut c, &rs)
            .borrow()
            .iter()
            .filter(|l| l.starts_with("daily"))
            .cloned()
            .collect();
        // 4, 5, 6 May: from the calculation start to the shift's distribution date.
        assert_eq!(dailies.len(), 3);
        assert_eq!(dailies[0], "daily 2014-05-04 item1 RS");
        assert_eq!(dailies[2], "daily 2014-05-06 item1 RS");
    }

    #[test]
    fn the_weekly_stage_extends_to_the_pay_period_end() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr)]);
        let mut c = card(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)]);
        let weeks: Vec<String> = run(&mut c, &rs)
            .borrow()
            .iter()
            .filter(|l| l.starts_with("weekly"))
            .cloned()
            .collect();
        // Weeks end Saturday: 4-10 and 11-17 May cover the span 4..17.
        assert_eq!(
            weeks,
            vec![
                "weekly 2014-05-04..2014-05-10 item1 RS".to_string(),
                "weekly 2014-05-11..2014-05-17 item1 RS".to_string()
            ]
        );
    }

    #[test]
    fn the_pay_period_stage_gets_the_current_pay_period() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr)]);
        let mut c = card(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)]);
        let periods: Vec<String> = run(&mut c, &rs)
            .borrow()
            .iter()
            .filter(|l| l.starts_with("period"))
            .cloned()
            .collect();
        assert_eq!(
            periods,
            vec!["period 2014-05-04..2014-05-17 item1 RS".to_string()]
        );
    }

    #[test]
    fn an_empty_card_runs_nothing_but_shift_rules_have_no_shifts_to_run_on() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr)]);
        let mut c = card(vec![]);
        assert!(run(&mut c, &rs).borrow().is_empty());
    }

    #[test]
    fn earnings_alone_are_enough_for_the_later_stages() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr)]);
        let earning =
            EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(1), HOME_JOB, EarningTypeId::from_u128(1), d(6), 1.0, 1.0, EarningSource::Manual);
        let mut c = card(vec![]).with_earnings(vec![earning]);
        let log = run(&mut c, &rs);
        let calls = log.borrow();
        assert!(!calls.iter().any(|l| l.starts_with("shift")));
        assert!(calls.iter().any(|l| l.starts_with("period")));
    }

    #[test]
    fn items_run_in_rule_set_order_without_sorting_and_unported_classes_are_skipped() {
        let rs = set(
            "RS",
            vec![
                item(RuleItemId::from_u128(3), RuleClass::TipMakeUpPcr),
                item(RuleItemId::from_u128(2), RuleClass::MinWageCompliancePcr), // not in the test registry
                item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr),
            ],
        );
        let mut c = card(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)]);
        let log = run(&mut c, &rs);
        let shifts: Vec<String> = log
            .borrow()
            .iter()
            .filter(|l| l.starts_with("shift"))
            .cloned()
            .collect();
        assert_eq!(shifts, vec!["shift 7 item3 RS", "shift 7 item1 RS"]);
    }

    #[test]
    fn a_shift_changed_by_a_rule_is_written_back_and_closed_shifts_are_skipped() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::ApproveBySchedPcr)]);
        let mut c = card(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6), shift(EmployeeShiftId::from_u128(8), HOME_JOB, 6)])
            .with_calculation_start_date(d(4));
        run(&mut c, &rs);
        assert_eq!(c.shifts()[0].mgr_approved_by(), Some(UserId::from_u128(5)));
        // A card whose calculation starts after the shift's date has it closed.
        let mut closed = card(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)]).with_calculation_start_date(d(8));
        run(&mut closed, &rs);
        assert_eq!(closed.shifts()[0].mgr_approved_by(), None);
    }

    #[test]
    fn shift_rule_sets_are_resolved_for_the_shifts_own_job_daily_for_the_home_job() {
        let (reg, _) = registry();
        let asked = RefCell::new(Vec::new());
        let rs = set("RS", vec![]);
        let mut c = card(vec![shift(EmployeeShiftId::from_u128(7), OTHER_JOB, 6)]);
        PostCalcRunner::new(&reg, Property).run_rules(&mut c, |job, date| {
            asked.borrow_mut().push((job, date));
            Some(&rs)
        });
        let asked = asked.into_inner();
        assert_eq!(
            asked[0],
            (OTHER_JOB, d(6)),
            "shift stage: the shift's job on its date"
        );
        // Daily: the home job for every date 4, 5, 6.
        assert_eq!(
            &asked[1..4],
            &[(HOME_JOB, d(4)), (HOME_JOB, d(5)), (HOME_JOB, d(6))]
        );
    }

    #[test]
    fn a_range_with_no_home_job_runs_no_weekly_or_pay_period_rules() {
        let rs = set("RS", vec![item(RuleItemId::from_u128(1), RuleClass::TipMakeUpPcr)]);
        let mut c = TimeCardData::new()
            .with_employee(Employee::test(EmployeeId::from_u128(1), PropertyId::from_u128(1), "Pat", vec![]))
            .with_shifts(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)])
            .with_current_pay_period(DateRange::new(d(4), d(17)))
            .with_calculation_start_date(d(4));
        let log = run(&mut c, &rs);
        let calls = log.borrow();
        assert!(calls.iter().all(|l| l.starts_with("shift")), "{calls:?}");
    }

    #[test]
    fn weekly_and_pay_period_rule_sets_resolve_as_of_the_earlier_of_job_end_and_range_end() {
        let (reg, _) = registry();
        let asked = RefCell::new(Vec::new());
        let rs = set("RS", vec![]);
        // Home job ends the 12th: the 11-17 week resolves on the 12th, the period too.
        let emp = Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                HOME_JOB,
                d(1),
                d(12),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        );
        let mut c = TimeCardData::new()
            .with_employee(emp)
            .with_shifts(vec![shift(EmployeeShiftId::from_u128(7), HOME_JOB, 6)])
            .with_current_pay_period(DateRange::new(d(4), d(17)))
            .with_calculation_start_date(d(4));
        PostCalcRunner::new(&reg, Property).run_rules(&mut c, |job, date| {
            asked.borrow_mut().push((job, date));
            Some(&rs)
        });
        let asked = asked.into_inner();
        // shift(1) + daily(3: the 4th-6th, home job still active) + weekly(2) + period(1)
        assert_eq!(asked.len(), 7);
        assert_eq!(
            asked[4],
            (HOME_JOB, d(10)),
            "first week ends the 10th, before the job's end"
        );
        assert_eq!(
            asked[5],
            (HOME_JOB, d(12)),
            "second week ends the 17th, after the job's end"
        );
        assert_eq!(asked[6], (HOME_JOB, d(12)), "the pay period likewise");
    }
}
