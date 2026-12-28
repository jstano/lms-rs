//! Port of `PostPunchRuleRunner`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/runner/PostPunchRuleRunner.java`
//! (88 lines).
//!
//! Drives the `postpunch` family over a batch of punches the time clock has just accepted,
//! and collects the questions to ask. For each punch, in order:
//!
//! 1. **Find the job**: the punch's own job (looked up by id; the clock sends `0` for none),
//!    else the employee's **home** job on the punch's date. No job, no questions.
//! 2. **Resolve the `POST_PUNCH` rule set** for that job as of the punch's date; none, no questions.
//! 3. **Sort the rule set's items by priority**, lowest first, ties keeping rule-set order
//!    (`RuleItemPriorityComparator`) — this is one of the five runners that sort.
//! 4. **Run each rule's [`run_post_punch`](PostPunchRule::run_post_punch)** and concatenate the
//!    requests in that order.
//!
//! Only the *asking* half of the protocol is driven from here; the answer comes back later
//! through [`PostPunchRule::handle_response`], called by the time-clock service, not by this runner.
//!
//! Java resolves rule sets through `RuleUtils` and rule objects through `RuleImplFactory`; here the
//! caller supplies `rule_set_for(job_id, date)` and the registry, as for the other runners.
//! A rule class the registry cannot dispatch (none now: all nine dispatch) is skipped where
//! Java's factory would throw (divergence 152).

use ids::JobId;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_set::RuleSet;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::postpunch::config::{
    LaborStructureSelectionRuleConfig, CertificationExpirationRuleConfig,
    MissingBreakPostPunchRuleConfig, MissingMealBreakRuleConfig, NoOpPostPunchRuleConfig,
    PromptForFixedHoursEarningRuleConfig, ScheduleValidationAttestationPostPunchRuleConfig,
    ShortBreakPostPunchRuleConfig, UnderReportedTipsOnOutRuleConfig,
};
use crate::rules::algorithm::postpunch::{PostPunchRule, RequestForPostPunchResponse};
use crate::rules::dispatch::RuleRegistry;
use crate::rules::ports::LaborStructurePort;
use crate::rules::priority::sort_by_priority;
use crate::rules::rule_class::RuleClass;
use crate::rules::rule_config::RuleConfig;
use joda_rs::LocalDate;

/// Runs the post-punch family over a batch of punches.
pub struct PostPunchRuleRunner<'r, A: LaborStructurePort> {
    registry: &'r dyn RuleRegistry<dyn PostPunchRule>,
    labor_structures: A,
}

impl<'r, A: LaborStructurePort> PostPunchRuleRunner<'r, A> {
    /// Build the runner over the family's dispatch and the job lookup.
    pub fn new(registry: &'r dyn RuleRegistry<dyn PostPunchRule>, labor_structures: A) -> Self {
        Self {
            registry,
            labor_structures,
        }
    }

    /// `runRules(timeCard, punchLogs)`: every punch's requests, in punch order.
    pub fn run_rules<'a>(
        &self,
        time_card: &dyn TimeCard,
        punch_logs: &[PunchLog],
        rule_set_for: impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) -> Vec<RequestForPostPunchResponse> {
        punch_logs
            .iter()
            .flat_map(|punch_log| self.run_rules_for_punch(time_card, punch_log, &rule_set_for))
            .collect()
    }

    fn run_rules_for_punch<'a>(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_set_for: &impl Fn(JobId, LocalDate) -> Option<&'a RuleSet>,
    ) -> Vec<RequestForPostPunchResponse> {
        let date = punch_log.punch_date_time().to_local_date();
        let Some(job_id) = self.find_job_for_punch(time_card, punch_log) else {
            return Vec::new();
        };
        let Some(rule_set) = rule_set_for(job_id, date) else {
            return Vec::new();
        };
        let mut items: Vec<_> = rule_set.rule_items().iter().collect();
        sort_by_priority(&mut items, |item| config_for(item.rule_class()));
        items
            .into_iter()
            .filter_map(|item| {
                self.registry
                    .rule_for(item.rule_class())
                    .map(|rule| rule.run_post_punch(time_card, punch_log, item))
            })
            .flatten()
            .collect()
    }

    /// `findJobForPunch`: the punch's job if it names one that exists, else the home job that day.
    fn find_job_for_punch(&self, time_card: &dyn TimeCard, punch_log: &PunchLog) -> Option<JobId> {
        if let Some(job) = punch_log
            .labor_structure_id()
            .and_then(|id| self.labor_structures.find_by_id(id))
        {
            return Some(job.id().as_job_id());
        }
        time_card
            .employee()?
            .home_employee_job_status(punch_log.punch_date_time().to_local_date())
            .map(|home| home.job_id())
    }
}

/// Each post-punch rule's config, for the priority sort. `NoOp` and `ScheduleValidationAttestation`
/// are not priority configs, so they rank at the default.
fn config_for(rule_class: RuleClass) -> &'static dyn RuleConfig {
    match rule_class {
        RuleClass::PromptFixedHrsEarnPpr => &PromptForFixedHoursEarningRuleConfig,
        RuleClass::UnderReportedTipsOnOutPpr => &UnderReportedTipsOnOutRuleConfig,
        RuleClass::CertExpirationPpr => &CertificationExpirationRuleConfig,
        RuleClass::MissingMealBreakPpr => &MissingMealBreakRuleConfig,
        RuleClass::LaborStructureSelectionPpr => &LaborStructureSelectionRuleConfig,
        RuleClass::ShortBreakPpr => &ShortBreakPostPunchRuleConfig,
        RuleClass::MissingBreakPpr => &MissingBreakPostPunchRuleConfig,
        RuleClass::ScheduleValidationAttestationPpr => {
            &ScheduleValidationAttestationPostPunchRuleConfig
        }
        _ => &NoOpPostPunchRuleConfig,
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeJobStatusId, LaborStructureId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::uftc_punch_type::UFTCPunchType;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::employee::Employee;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::rule_item::RuleItem;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::postpunch::{
        OfflinePostPunchRuleItem, PostPunchError, TimekeepingEarning,
    };
    use crate::rules::rule_config::PRIORITY;
    use crate::rules::rule_type::RuleType;
    use joda_rs::LocalDateTime;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Calls = Rc<RefCell<Vec<String>>>;

    /// Records every call as `"<punch time> <rule item id>"` and returns one request per call
    /// if told to answer for that punch time.
    struct Spy {
        calls: Calls,
        answers_for: Vec<LocalDateTime>,
    }
    impl PostPunchRule for Spy {
        fn run_post_punch(
            &self,
            _t: &dyn TimeCard,
            punch: &PunchLog,
            item: &RuleItem,
        ) -> Vec<RequestForPostPunchResponse> {
            self.calls
                .borrow_mut()
                .push(format!("{} item{}", punch.punch_date_time(), item.id().uuid().as_u128()));
            if self.answers_for.contains(&punch.punch_date_time()) {
                vec![RequestForPostPunchResponse::new(
                    punch.clone(),
                    item.id(),
                    vec![],
                    "",
                )]
            } else {
                Vec::new()
            }
        }
        fn handle_response(
            &self,
            _: &dyn TimeCard,
            _: &RequestForPostPunchResponse,
            _: &RuleItem,
            _: &str,
        ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
            Ok(None)
        }
        fn offline_post_punch_rule_items(
            &self,
            _: &RuleItem,
            _: UFTCPunchType,
        ) -> Option<Vec<OfflinePostPunchRuleItem>> {
            None
        }
    }
    struct Registry(Spy);
    impl RuleRegistry<dyn PostPunchRule> for Registry {
        fn rule_type(&self) -> RuleType {
            RuleType::PostPunch
        }
        fn rule_for(&self, class: RuleClass) -> Option<&(dyn PostPunchRule + 'static)> {
            matches!(
                class,
                RuleClass::PromptFixedHrsEarnPpr
                    | RuleClass::ShortBreakPpr
                    | RuleClass::MissingMealBreakPpr
                    | RuleClass::CertExpirationPpr
            )
            .then_some(&self.0 as &dyn PostPunchRule)
        }
    }
    struct Jobs;
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            [1, 3, 10].map(LaborStructureId::from_u128).contains(&id).then(|| LaborStructure::new(id, PropertyId::from_u128(1), "job", "J", None))
        }
    }

    fn t(day: i32, hour: i32) -> LocalDateTime {
        LocalDateTime::of(2013, 1, day, hour, 0, 0)
    }
    fn item(id: RuleItemId, class: RuleClass, params: crate::rules::params::RuleParams) -> RuleItem {
        RuleItem::new(id, RuleSetId::from_u128(1), "item", class, params)
    }
    fn set(items: Vec<RuleItem>) -> RuleSet {
        RuleSet::new(RuleSetId::from_u128(1), PropertyId::from_u128(1), "RS", RuleType::PostPunch, 0, items)
    }
    fn home(job: JobId, from: LocalDate) -> EmployeeJobStatus {
        EmployeeJobStatus::test(
            EmployeeJobStatusId::from_u128(1),
            EmployeeId::from_u128(1),
            job,
            from,
            from.plus_years(1),
            EmployeePayType::Hourly,
            10.0,
            true,
        )
    }
    fn run(
        statuses: Vec<EmployeeJobStatus>,
        punches: &[PunchLog],
        answers_for: Vec<LocalDateTime>,
        rule_set: &RuleSet,
    ) -> (
        Vec<RequestForPostPunchResponse>,
        Vec<String>,
        Vec<(JobId, LocalDate)>,
    ) {
        let calls: Calls = Rc::default();
        let registry = Registry(Spy {
            calls: calls.clone(),
            answers_for,
        });
        let card = TimeCardData::new().with_employee(Employee::test(EmployeeId::from_u128(1), PropertyId::from_u128(1), "Pat", statuses));
        let asked = RefCell::new(Vec::new());
        let results =
            PostPunchRuleRunner::new(&registry, Jobs).run_rules(&card, punches, |job, date| {
                asked.borrow_mut().push((job, date));
                Some(rule_set)
            });
        let calls = calls.borrow().clone();
        (results, calls, asked.into_inner())
    }

    // ---- java_parity_tests: PostPunchRuleRunnerTest.groovy ----

    #[test]
    fn for_each_punch_rules_are_run_and_results_accumulated() {
        let one = item(
            RuleItemId::from_u128(1),
            RuleClass::PromptFixedHrsEarnPpr,
            rule_params! { PRIORITY => "1" },
        );
        let two = item(
            RuleItemId::from_u128(2),
            RuleClass::PromptFixedHrsEarnPpr,
            rule_params! { PRIORITY => "2" },
        );
        let rule_set = set(vec![one, two]);
        let p = |day, job| PunchLog::new(t(day, 8), UFTCPunchType::In).with_labor_structure_id(job);
        // 1: job 1; 2: no job, home job 2; 3: job 3; 4: no job and no home job that day.
        let punches = [p(1, LaborStructureId::from_u128(1)), p(2, LaborStructureId::from_u128(0)), p(3, LaborStructureId::from_u128(3)), p(3, LaborStructureId::from_u128(0))];
        // Home job 2 only on 2 January: the 3rd (punch 4) has none.
        let statuses = vec![EmployeeJobStatus::test(
            EmployeeJobStatusId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(2),
            LocalDate::of(2013, 1, 2),
            LocalDate::of(2013, 1, 2),
            EmployeePayType::Hourly,
            10.0,
            true,
        )];
        let (results, calls, asked) = run(statuses, &punches, vec![t(1, 8), t(3, 8)], &rule_set);

        // Rule sets are asked for per punch, with the right job; none for the job-less punch 4.
        assert_eq!(
            asked,
            vec![
                (JobId::from_u128(1), LocalDate::of(2013, 1, 1)),
                (JobId::from_u128(2), LocalDate::of(2013, 1, 2)),
                (JobId::from_u128(3), LocalDate::of(2013, 1, 3))
            ]
        );
        // Both items run for each of the first three punches, lowest priority first.
        assert_eq!(calls.len(), 6);
        assert_eq!(calls[0], format!("{} item1", t(1, 8)));
        assert_eq!(calls[1], format!("{} item2", t(1, 8)));
        // The Groovy stubs each item separately; one spy answers for punches 1 and 3 on both items.
        assert_eq!(results.len(), 4);
        assert_eq!(
            results
                .iter()
                .filter(|r| r.punch_log().punch_date_time() == t(1, 8))
                .count(),
            2
        );
        assert_eq!(
            results
                .iter()
                .filter(|r| r.punch_log().punch_date_time() == t(2, 8))
                .count(),
            0
        );
        assert_eq!(
            results
                .iter()
                .filter(|r| r.punch_log().punch_date_time() == t(3, 8))
                .count(),
            2
        );
    }

    #[test]
    fn rule_items_are_executed_in_the_correct_order_by_priority() {
        let p1 = item(
            RuleItemId::from_u128(1),
            RuleClass::ShortBreakPpr,
            rule_params! { PRIORITY => "1" },
        );
        let p2 = item(
            RuleItemId::from_u128(2),
            RuleClass::MissingMealBreakPpr,
            rule_params! { PRIORITY => "2" },
        );
        let none = item(RuleItemId::from_u128(3), RuleClass::CertExpirationPpr, Default::default());
        let rule_set = set(vec![p2, none, p1]);
        let punch = PunchLog::new(t(1, 8), UFTCPunchType::In).with_labor_structure_id(LaborStructureId::from_u128(10));
        let (_, calls, _) = run(vec![], &[punch], vec![], &rule_set);
        assert_eq!(
            calls,
            vec![
                format!("{} item1", t(1, 8)),
                format!("{} item2", t(1, 8)),
                format!("{} item3", t(1, 8))
            ],
            "priority 1, priority 2, then the unconfigured one at the default (5)"
        );
    }

    // ---- behaviour from the Java ----

    #[test]
    fn ties_keep_rule_set_order() {
        let a = item(RuleItemId::from_u128(1), RuleClass::ShortBreakPpr, Default::default());
        let b = item(RuleItemId::from_u128(2), RuleClass::MissingMealBreakPpr, Default::default());
        let c = item(RuleItemId::from_u128(3), RuleClass::CertExpirationPpr, Default::default());
        let punch = PunchLog::new(t(1, 8), UFTCPunchType::In).with_labor_structure_id(LaborStructureId::from_u128(10));
        let (_, calls, _) = run(vec![], &[punch], vec![], &set(vec![c, a, b]));
        let ids: Vec<&str> = calls
            .iter()
            .map(|l| l.rsplit(' ').next().unwrap())
            .collect();
        assert_eq!(ids, vec!["item3", "item1", "item2"]);
    }

    #[test]
    fn a_priority_parameter_on_a_non_priority_rule_is_ignored() {
        // `ScheduleValidationAttestation` and `NoOp` are not priority configs: priority 1 does not lift them.
        let sva = item(
            RuleItemId::from_u128(1),
            RuleClass::ScheduleValidationAttestationPpr,
            rule_params! { PRIORITY => "1" },
        );
        let short = item(
            RuleItemId::from_u128(2),
            RuleClass::ShortBreakPpr,
            rule_params! { PRIORITY => "3" },
        );
        // Neither is dispatched by the spy registry for SVA, so only the short break's call shows.
        let punch = PunchLog::new(t(1, 8), UFTCPunchType::In).with_labor_structure_id(LaborStructureId::from_u128(10));
        let (_, calls, _) = run(vec![], &[punch], vec![], &set(vec![sva, short]));
        assert_eq!(calls, vec![format!("{} item2", t(1, 8))]);
    }

    #[test]
    fn a_rule_class_the_registry_cannot_dispatch_is_skipped() {
        let skipped = item(
            RuleItemId::from_u128(1),
            RuleClass::LaborStructureSelectionPpr,
            rule_params! { PRIORITY => "1" },
        );
        let run_item = item(
            RuleItemId::from_u128(2),
            RuleClass::ShortBreakPpr,
            rule_params! { PRIORITY => "2" },
        );
        let punch = PunchLog::new(t(1, 8), UFTCPunchType::In).with_labor_structure_id(LaborStructureId::from_u128(10));
        let (_, calls, _) = run(vec![], &[punch], vec![], &set(vec![skipped, run_item]));
        assert_eq!(calls, vec![format!("{} item2", t(1, 8))]);
    }

    #[test]
    fn no_rule_set_means_no_questions_and_an_empty_batch_gives_nothing() {
        let registry = Registry(Spy {
            calls: Rc::default(),
            answers_for: vec![],
        });
        let card = TimeCardData::new().with_employee(Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![home(JobId::from_u128(10), LocalDate::of(2013, 1, 1))],
        ));
        let runner = PostPunchRuleRunner::new(&registry, Jobs);
        let punch = PunchLog::new(t(1, 8), UFTCPunchType::In).with_labor_structure_id(LaborStructureId::from_u128(10));
        assert!(runner.run_rules(&card, &[punch], |_, _| None).is_empty());
        assert!(runner.run_rules(&card, &[], |_, _| None).is_empty());
    }

    #[test]
    fn a_punch_naming_an_unknown_job_falls_back_to_the_home_job() {
        // Job 99 does not exist; the employee's home job that day is 10.
        let rule_set = set(vec![item(RuleItemId::from_u128(1), RuleClass::ShortBreakPpr, Default::default())]);
        let punch = PunchLog::new(t(1, 8), UFTCPunchType::In).with_labor_structure_id(LaborStructureId::from_u128(99));
        let (_, calls, asked) = run(
            vec![home(JobId::from_u128(10), LocalDate::of(2013, 1, 1))],
            &[punch],
            vec![],
            &rule_set,
        );
        assert_eq!(asked, vec![(JobId::from_u128(10), LocalDate::of(2013, 1, 1))]);
        assert_eq!(calls.len(), 1);
    }
}
