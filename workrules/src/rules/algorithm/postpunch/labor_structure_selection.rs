//! Port of `AssignmentSelectionRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/AssignmentSelectionRuleImpl.java`.
//!
//! On an **IN** or **BACK** punch into a job that has sub-assignments the employee may work,
//! asks the employee *which labor structure* they are working: "Please choose the labor structure to log
//! with your punch", the answers being each labor structure they may work under the job (shown as its
//! name path from the job, `job\assignment\sub`) plus **None**, which stands for the job itself.
//! The chosen labor structure is logged as the one they actually worked, effective at the punch time;
//! nothing is generated (`handleResponse` returns no earning).
//!
//! The answers are the job's labor structures **at any depth** that the employee holds an *active*
//! `EmployeeAssignment` for, in the order [`LaborStructure::labor_structures_and_sub_labor_structures`] gives
//! them. No such labor structure, or any other punch type, asks nothing. The rule has no settings
//! (its config is only a priority).

use ids::LaborStructureId;
use super::{
    OfflinePostPunchRuleItem, PostPunchError, PostPunchResponseDto, PostPunchRule,
    RequestForPostPunchResponse, TimekeepingEarning,
};
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::ports::{ActualLaborStructureLogPort, LaborStructurePort, CurrentUserPort};

/// `res_pleaseChooseAssignment`.
pub const PLEASE_CHOOSE_LABOR_STRUCTURE: &str = "Please choose the job to log with your punch";
/// `res_none`.
pub const NONE_LABEL: &str = "None";

/// `AssignmentSelectionRuleImpl`.
pub struct LaborStructureSelectionRule<
    A: LaborStructurePort,
    X: ActualLaborStructureLogPort,
    U: CurrentUserPort,
> {
    labor_structures: A,
    labor_structure_log: X,
    user: U,
}

impl<A: LaborStructurePort, X: ActualLaborStructureLogPort, U: CurrentUserPort>
    LaborStructureSelectionRule<A, X, U>
{
    /// Build the rule over the ports it reads and writes through.
    pub fn new(labor_structures: A, labor_structure_log: X, user: U) -> Self {
        Self {
            labor_structures,
            labor_structure_log,
            user,
        }
    }
}

impl<A: LaborStructurePort, X: ActualLaborStructureLogPort, U: CurrentUserPort> PostPunchRule
    for LaborStructureSelectionRule<A, X, U>
{
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        // Java looks the job up before checking the punch type, and dereferences it; a punch
        // with no known job asks nothing here (divergence 153).
        let Some(job) = punch_log
            .labor_structure_id()
            .and_then(|id| self.labor_structures.find_by_id(id))
        else {
            return Vec::new();
        };
        if !matches!(
            punch_log.punch_type(),
            UFTCPunchType::In | UFTCPunchType::Back
        ) {
            return Vec::new();
        }
        let Some(employee) = time_card.employee() else {
            return Vec::new();
        };
        let accessible = employee.labor_structures_employee_has_access_to(&job, &self.labor_structures);
        if accessible.is_empty() {
            return Vec::new();
        }
        let mut responses: Vec<PostPunchResponseDto> = accessible
            .iter()
            .map(|a| {
                PostPunchResponseDto::new(
                    a.full_name_from_job(&self.labor_structures),
                    a.id().to_string(),
                )
            })
            .collect();
        responses.push(PostPunchResponseDto::new(NONE_LABEL, job.id().to_string()));
        vec![RequestForPostPunchResponse::new(
            punch_log.clone(),
            rule_item.id(),
            responses,
            PLEASE_CHOOSE_LABOR_STRUCTURE,
        )]
    }

    /// Logs the chosen labor structure; generates no earning.
    fn handle_response(
        &self,
        _time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        let selected = request
            .selected_response()
            .ok_or(PostPunchError::NoResponseSelected)?;
        let labor_structure_id: LaborStructureId = selected
            .code()
            .parse()
            .map_err(|_| PostPunchError::InvalidLaborStructureSelection(selected.code().to_string()))?;
        let punch = request.punch_log();
        let job = punch
            .labor_structure_id()
            .and_then(|id| self.labor_structures.find_by_id(id))
            .ok_or(PostPunchError::UnknownLaborStructure(punch.labor_structure_id()))?;
        self.labor_structure_log.log_actual_labor_structure(
            punch.emp_id(),
            labor_structure_id,
            self.user.watson_user_id(),
            punch.punch_date_time(),
            job.property_id(),
        );
        Ok(None)
    }

    /// Java returns `null`: this rule does not run offline.
    fn offline_post_punch_rule_items(
        &self,
        _rule_item: &RuleItem,
        _punch_type: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, PropertyId, RuleItemId, RuleSetId, UserId};
    use super::*;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::employee::Employee;
    use crate::entity::employee_labor_structure::EmployeeLaborStructure;
    use crate::entity::time_card::TimeCardData;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDateTime;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    /// The Groovy's tree: dep(3) > job(4) > labor structure 5, labor structure 6 > sub 7, sub 8.
    #[derive(Clone)]
    struct Tree(HashMap<LaborStructureId, LaborStructure>);
    impl Tree {
        fn new() -> Self {
            let mk = |id, name: &str, parent: Option<LaborStructureId>, kids: Vec<LaborStructureId>, job: bool| {
                (
                    id,
                    LaborStructure::new(id, PropertyId::from_u128(2), name, "", parent)
                        .with_child_ids(kids)
                        .with_is_job(job),
                )
            };
            Tree(HashMap::from([
                mk(LaborStructureId::from_u128(3), "dep", None, vec![LaborStructureId::from_u128((4) as u128)], false),
                mk(LaborStructureId::from_u128(4), "job", Some(LaborStructureId::from_u128((3) as u128)), vec![LaborStructureId::from_u128((5) as u128), LaborStructureId::from_u128(6)], true),
                mk(LaborStructureId::from_u128(5), "ass5", Some(LaborStructureId::from_u128((4) as u128)), vec![], false),
                mk(LaborStructureId::from_u128(6), "ass6", Some(LaborStructureId::from_u128((4) as u128)), vec![LaborStructureId::from_u128((7) as u128), LaborStructureId::from_u128(8)], false),
                mk(LaborStructureId::from_u128(7), "sub", Some(LaborStructureId::from_u128((6) as u128)), vec![], false),
                mk(LaborStructureId::from_u128(8), "sub8", Some(LaborStructureId::from_u128((6) as u128)), vec![], false),
                mk(LaborStructureId::from_u128(12), "plain", None, vec![], true),
            ]))
        }
    }
    impl LaborStructurePort for Tree {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            self.0.get(&id).cloned()
        }
    }
    type Logged = Rc<RefCell<Vec<(String, LaborStructureId, UserId, LocalDateTime, PropertyId)>>>;
    struct Log(Logged);
    impl ActualLaborStructureLogPort for Log {
        fn log_actual_labor_structure(
            &self,
            emp: &str,
            labor_structure: LaborStructureId,
            user: UserId,
            at: LocalDateTime,
            property: PropertyId,
        ) {
            self.0
                .borrow_mut()
                .push((emp.to_string(), labor_structure, user, at, property));
        }
    }
    struct User;
    impl CurrentUserPort for User {
        fn watson_user_id(&self) -> UserId {
            UserId::from_u128(3)
        }
        fn client_local_date_time(&self) -> LocalDateTime {
            LocalDateTime::of(2014, 5, 6, 0, 0, 0)
        }
    }
    fn rule() -> (LaborStructureSelectionRule<Tree, Log, User>, Logged) {
        let logged: Logged = Rc::default();
        (
            LaborStructureSelectionRule::new(Tree::new(), Log(logged.clone()), User),
            logged,
        )
    }
    fn employee(labor_structures: &[(LaborStructureId, bool)]) -> Employee {
        Employee::test(EmployeeId::from_u128(1), PropertyId::from_u128(2), "emp", vec![]).with_labor_structures(
            labor_structures
                .iter()
                .map(|(id, active)| EmployeeLaborStructure::new(*id, *active))
                .collect(),
        )
    }
    fn item() -> RuleItem {
        RuleItem::new(
            RuleItemId::from_u128(7),
            RuleSetId::from_u128(1),
            "as",
            RuleClass::LaborStructureSelectionPpr,
            Default::default(),
        )
    }
    fn log(kind: UFTCPunchType, job: LaborStructureId) -> PunchLog {
        PunchLog::new(LocalDateTime::of(2014, 5, 6, 9, 0, 0), kind).with_labor_structure_id(job)
    }
    fn run(emp: Employee, punch: &PunchLog) -> Vec<RequestForPostPunchResponse> {
        rule()
            .0
            .run_post_punch(&TimeCardData::new().with_employee(emp), punch, &item())
    }

    // ---- java_parity_tests: AssignmentSelectionRuleImplTest.groovy ----

    #[test]
    fn does_nothing_if_there_are_no_labor_structures_for_the_current_job() {
        // The employee holds a labor structure, but under a different job; job 12 has no children.
        assert!(run(employee(&[(LaborStructureId::from_u128((5) as u128), true)]), &log(UFTCPunchType::In, LaborStructureId::from_u128(12))).is_empty());
    }

    #[test]
    fn does_nothing_if_the_employee_does_not_have_any_labor_structures_on_the_current_job() {
        assert!(run(employee(&[]), &log(UFTCPunchType::In, LaborStructureId::from_u128(4))).is_empty());
    }

    #[test]
    fn does_nothing_if_the_punch_is_not_in_or_back() {
        for kind in UFTCPunchType::VALUES
            .iter()
            .filter(|k| !matches!(k, UFTCPunchType::In | UFTCPunchType::Back))
        {
            assert!(
                run(employee(&[(LaborStructureId::from_u128((5) as u128), true)]), &log(*kind, LaborStructureId::from_u128(4))).is_empty(),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn prompts_the_user_to_select_from_the_available_labor_structures_when_punching_in_or_back() {
        // The employee holds 5, 6 and 7 (not 8).
        for kind in [UFTCPunchType::In, UFTCPunchType::Back] {
            let r = run(employee(&[(LaborStructureId::from_u128((5) as u128), true), (LaborStructureId::from_u128((6) as u128), true), (LaborStructureId::from_u128((7) as u128), true)]), &log(kind, LaborStructureId::from_u128(4)));
            assert_eq!(r.len(), 1, "{kind:?}");
            assert_eq!(
                r[0].message(),
                "Please choose the job to log with your punch"
            );
            let answers: Vec<(&str, &str)> = r[0]
                .responses()
                .iter()
                .map(|d| (d.response(), d.code()))
                .collect();
            assert_eq!(
                answers,
                vec![
                    ("job\\ass5", "00000000-0000-0000-0000-000000000005"),
                    ("job\\ass6", "00000000-0000-0000-0000-000000000006"),
                    ("job\\ass6\\sub", "00000000-0000-0000-0000-000000000007"),
                    ("None", "00000000-0000-0000-0000-000000000004")
                ]
            );
            assert_eq!(r[0].rule_item_id(), RuleItemId::from_u128(7));
        }
    }

    #[test]
    fn a_response_triggers_a_call_to_the_actual_labor_structure_logger() {
        let (rule, logged) = rule();
        let punch = PunchLog::new(LocalDateTime::of(2014, 5, 6, 9, 0, 0), UFTCPunchType::In)
            .with_emp_id("123")
            .with_labor_structure_id(LaborStructureId::from_u128(4));
        let request = RequestForPostPunchResponse::new(punch.clone(), RuleItemId::from_u128(0), vec![], "")
            .with_selected_response(PostPunchResponseDto::new("", "00000000-0000-0000-0000-000000000005"));
        let r = rule.handle_response(&TimeCardData::new(), &request, &item(), "RS");
        assert_eq!(r, Ok(None));
        assert_eq!(
            *logged.borrow(),
            vec![(
                "123".to_string(),
                LaborStructureId::from_u128(5),
                UserId::from_u128(3),
                punch.punch_date_time(),
                PropertyId::from_u128(2)
            )]
        );
    }

    // ---- behaviour from the Java ----

    #[test]
    fn inactive_employee_labor_structures_do_not_count() {
        let r = run(
            employee(&[(LaborStructureId::from_u128(5), false), (LaborStructureId::from_u128(6), true)]),
            &log(UFTCPunchType::In, LaborStructureId::from_u128(4)),
        );
        let codes: Vec<&str> = r[0].responses().iter().map(|d| d.code()).collect();
        assert_eq!(codes, vec!["00000000-0000-0000-0000-000000000006", "00000000-0000-0000-0000-000000000004"]);
    }

    #[test]
    fn names_use_the_abbreviation_and_stop_at_the_job_level() {
        let tree = Tree::new();
        let mut with_abbrev = tree.0[&LaborStructureId::from_u128(6)].clone();
        with_abbrev = with_abbrev.with_abbrev("A6");
        let mut map = tree.0.clone();
        map.insert(LaborStructureId::from_u128(6), with_abbrev);
        let tree = Tree(map);
        assert_eq!(
            tree.find_by_id(LaborStructureId::from_u128(7)).unwrap().full_name_from_job(&tree),
            "job\\A6\\sub"
        );
        // The job itself shows just its own name; the department above it never appears.
        assert_eq!(tree.find_by_id(LaborStructureId::from_u128(4)).unwrap().full_name_from_job(&tree), "job");
        assert_eq!(tree.find_by_id(LaborStructureId::from_u128(3)).unwrap().full_name_from_job(&tree), "dep");
    }

    #[test]
    fn the_job_s_labor_structures_come_children_first_then_each_childs_descendants() {
        let tree = Tree::new();
        let ids: Vec<LaborStructureId> = tree
            .find_by_id(LaborStructureId::from_u128(4))
            .unwrap()
            .labor_structures_and_sub_labor_structures(&tree)
            .iter()
            .map(|a| a.id())
            .collect();
        assert_eq!(ids, vec![LaborStructureId::from_u128(5), LaborStructureId::from_u128(6), LaborStructureId::from_u128(7), LaborStructureId::from_u128(8)]);
        let from_dep: Vec<LaborStructureId> = tree
            .find_by_id(LaborStructureId::from_u128(3))
            .unwrap()
            .labor_structures_and_sub_labor_structures(&tree)
            .iter()
            .map(|a| a.id())
            .collect();
        assert_eq!(from_dep, vec![LaborStructureId::from_u128(4), LaborStructureId::from_u128(5), LaborStructureId::from_u128(6), LaborStructureId::from_u128(7), LaborStructureId::from_u128(8)]);
    }

    #[test]
    fn an_unknown_job_asks_nothing_and_a_non_numeric_answer_is_an_error() {
        assert!(run(employee(&[(LaborStructureId::from_u128(5), true)]), &log(UFTCPunchType::In, LaborStructureId::from_u128(99))).is_empty());
        let (rule, _) = rule();
        let request = RequestForPostPunchResponse::new(log(UFTCPunchType::In, LaborStructureId::from_u128(4)), RuleItemId::from_u128(0), vec![], "")
            .with_selected_response(PostPunchResponseDto::new("x", "five"));
        assert_eq!(
            rule.handle_response(&TimeCardData::new(), &request, &item(), "RS"),
            Err(PostPunchError::InvalidLaborStructureSelection("five".into()))
        );
        let unanswered = RequestForPostPunchResponse::new(log(UFTCPunchType::In, LaborStructureId::from_u128(4)), RuleItemId::from_u128(0), vec![], "");
        assert_eq!(
            rule.handle_response(&TimeCardData::new(), &unanswered, &item(), "RS"),
            Err(PostPunchError::NoResponseSelected)
        );
        assert_eq!(
            rule.offline_post_punch_rule_items(&item(), UFTCPunchType::In),
            None
        );
    }
}
