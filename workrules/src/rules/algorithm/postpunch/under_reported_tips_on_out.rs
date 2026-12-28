//! Port of `UnderReportedTipsOnOutRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/UnderReportedTipsOnOutRuleImpl.java`.
//!
//! When an employee clocks **OUT** having earned less in tips per hour than the job's
//! configured tip rate, asks them to ACCEPT or ADD MORE TIPS. The answer generates
//! nothing: `handleResponse` is a no-op, and the rule exists only to prompt.
//!
//! **The test**, for the shift the OUT closes (matched by [`find_matching_shift_for_punch`]
//! — error-free shifts only; none, no request):
//! - hours: the net hours of every error-free shift on the **same job and date**,
//!   rounded to two places as they accumulate;
//! - tips: the total dollars of every earning on the same job and date whose type is
//!   *included in tips*, rounded to four places as they accumulate//!   do not exist, and earnings of other kinds do not count);
//! - rate: `tips ÷ hours` to four places (zero if there are no hours), compared with the
//!   job's effective tip rate on the shift date. A request if it is **strictly lower**.
//!
//! **The message** is the `resourceMessageMap` entry for the server's default language,
//! else `defaultMessage`.
//!
//! [`find_matching_shift_for_punch`]: super::shift_matcher::find_matching_shift_for_punch

use super::config::UnderReportedTipsOnOutRuleConfig;
use super::shift_matcher::find_matching_shift_for_punch;
use super::{
    OfflinePostPunchRuleItem, PostPunchError, PostPunchResponse, PostPunchResponseDto,
    PostPunchRule, RequestForPostPunchResponse, TimekeepingEarning,
};
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::common::numbers::{round_currency, round_hours};
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::ports::{LaborStructurePort, DefaultLocalePort, EarningTypePort};
use crate::rules::rule_config::RuleConfig;

const RESPONSES: [PostPunchResponse; 2] =
    [PostPunchResponse::Accept, PostPunchResponse::AddMoreTips];

/// `UnderReportedTipsOnOutRuleImpl`.
pub struct UnderReportedTipsOnOutRule<T: EarningTypePort, A: LaborStructurePort, L: DefaultLocalePort> {
    earning_types: T,
    labor_structures: A,
    locale: L,
}

impl<T: EarningTypePort, A: LaborStructurePort, L: DefaultLocalePort>
    UnderReportedTipsOnOutRule<T, A, L>
{
    /// Build the rule over the ports it reads.
    pub fn new(earning_types: T, labor_structures: A, locale: L) -> Self {
        Self {
            earning_types,
            labor_structures,
            locale,
        }
    }

    fn has_under_reported_tips(&self, time_card: &dyn TimeCard, matched: &EmployeeShift) -> bool {
        let (job, date) = (matched.job_id(), matched.shift_date());
        let net_hours = time_card
            .shifts()
            .iter()
            .filter(|s| !s.has_errors() && s.job_id() == job && s.shift_date() == date)
            .fold(0.0, |hours, s| round_hours(hours + s.net_hours()));
        let total_tips = time_card
            .earnings()
            .iter()
            .filter(|e| {
                e.earning_date() == date
                    && e.job_id() == job
                    && self
                        .earning_types
                        .find_by_id(e.earning_type_id())
                        .is_some_and(|t| t.include_in_tips())
            })
            .fold(0.0, |tips, e| round_currency(tips + e.total_dollars()));
        let computed = if net_hours == 0.0 {
            0.0
        } else {
            round_currency(total_tips / net_hours)
        };
        let effective = self
            .labor_structures
            .find_by_id(job.into())
            .map_or(0.0, |j| j.effective_tip_rate(date, &self.labor_structures));
        computed < effective
    }
}

impl<T: EarningTypePort, A: LaborStructurePort, L: DefaultLocalePort> PostPunchRule
    for UnderReportedTipsOnOutRule<T, A, L>
{
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        if punch_log.punch_type() != UFTCPunchType::Out {
            return Vec::new();
        }
        let params = rule_item
            .params()
            .fixed(&UnderReportedTipsOnOutRuleConfig.default_values());
        let Some(matched) = find_matching_shift_for_punch(time_card, punch_log) else {
            return Vec::new();
        };
        if !self.has_under_reported_tips(time_card, matched) {
            return Vec::new();
        }
        vec![RequestForPostPunchResponse::new(
            punch_log.clone(),
            rule_item.id(),
            RESPONSES
                .iter()
                .map(|r| PostPunchResponseDto::from_response(*r))
                .collect(),
            super::localized_message(&params, &self.locale.default_language()),
        )]
    }

    /// A no-op: the prompt is the whole rule.
    fn handle_response(
        &self,
        _time_card: &dyn TimeCard,
        _request: &RequestForPostPunchResponse,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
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
    use ids::{EarningTypeId, EmployeeEarningId, EmployeeId, EmployeeShiftId, EmployeeShiftPunchId, JobId, LaborStructureId, PropertyId, RuleItemId, RuleSetId};
    use super::super::config::{DEFAULT_MESSAGE, RESOURCE_MESSAGE_MAP};
    use super::*;
    use crate::common::enums::earning_source::EarningSource;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::punch_type::PunchType;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::common::enums::uom::UOM;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::labor_structure_pay_rate::LaborStructurePayRate;
    use crate::entity::earning_type::EarningType;
    use crate::entity::employee_earning::EmployeeEarning;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::{LocalDate, LocalDateTime};

    const JOB: LaborStructureId = LaborStructureId::from_u128(4);
    const OTHER_JOB: LaborStructureId = LaborStructureId::from_u128(2);
    const TIP_TYPE: EarningTypeId = EarningTypeId::from_u128(1);
    const NOT_TIP_TYPE: EarningTypeId = EarningTypeId::from_u128(2);

    struct Jobs;
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            let tip_rate = if id == JOB { 7.0 } else { 0.0 };
            Some(
                LaborStructure::new(id, PropertyId::from_u128(1), "job", "J", None).with_pay_rates(vec![
                    LaborStructurePayRate::new(LocalDate::of(2000, 1, 1), 10.0).with_tip_rate(tip_rate),
                ]),
            )
        }
    }
    struct Types;
    impl EarningTypePort for Types {
        fn find_by_id(&self, id: EarningTypeId) -> Option<EarningType> {
            Some(
                EarningType::new(
                    id,
                    PropertyId::from_u128(1),
                    "t",
                    crate::common::enums::earn_type::EarnType::Regular,
                    UOM::Dollars,
                )
                .with_flags(false, false, false, id == TIP_TYPE),
            )
        }
    }
    struct Language(&'static str);
    impl DefaultLocalePort for Language {
        fn default_language(&self) -> String {
            self.0.to_string()
        }
    }

    fn today() -> LocalDate {
        LocalDate::of(2014, 5, 6)
    }
    fn now() -> LocalDateTime {
        today().at_start_of_day().plus_hours(5)
    }
    /// A shift with one OUT punch at `out`, on `job` and `date`, with 8 net hours.
    fn shift(
        id: EmployeeShiftId,
        job: JobId,
        date: LocalDate,
        out: LocalDateTime,
        errors: bool,
    ) -> EmployeeShift {
        let s = EmployeeShift::test(
            id,
            EmployeeId::from_u128(1),
            job,
            date,
            ShiftType::Actual,
            vec![EmployeeShiftPunch::new(
                EmployeeShiftPunchId::from_u128(1),
                PunchType::Out,
                PunchSource::Clock,
                out,
            )],
        )
        .with_net_hours(8.0);
        if errors {
            s.with_errors(vec![ShiftErrorType::MissingOut])
        } else {
            s
        }
    }
    fn valid_shift() -> EmployeeShift {
        shift(EmployeeShiftId::from_u128(1), JOB.as_job_id(), today(), now(), false)
    }
    fn other() -> EmployeeShift {
        shift(EmployeeShiftId::from_u128(2), OTHER_JOB.as_job_id(), today(), now(), false)
    }
    fn error() -> EmployeeShift {
        shift(EmployeeShiftId::from_u128(3), JOB.as_job_id(), today(), now(), true)
    }
    fn wrong_time() -> EmployeeShift {
        shift(EmployeeShiftId::from_u128(4), JOB.as_job_id(), today(), now().plus_hours(5), false)
    }
    fn wrong_date() -> EmployeeShift {
        shift(EmployeeShiftId::from_u128(5), JOB.as_job_id(), today().plus_days(1), now(), false)
    }
    fn earning(job: JobId, type_id: EarningTypeId, date: LocalDate) -> EmployeeEarning {
        let mut e = EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(1), job, type_id, date, 0.0, 0.0, EarningSource::Manual);
        e.set_dollars(80.0);
        e.calc_and_set_total_dollars();
        e
    }
    fn tip() -> EmployeeEarning {
        earning(JOB.as_job_id(), TIP_TYPE, today())
    }
    fn tip_bad_job() -> EmployeeEarning {
        earning(OTHER_JOB.as_job_id(), TIP_TYPE, today())
    }
    fn tip_bad_date() -> EmployeeEarning {
        earning(JOB.as_job_id(), TIP_TYPE, today().plus_days(1))
    }
    fn not_tip() -> EmployeeEarning {
        earning(JOB.as_job_id(), NOT_TIP_TYPE, today())
    }

    fn run(
        locale: &'static str,
        kind: UFTCPunchType,
        shifts: Vec<EmployeeShift>,
        earnings: Vec<EmployeeEarning>,
    ) -> Vec<RequestForPostPunchResponse> {
        let card = TimeCardData::new()
            .with_shifts(shifts)
            .with_earnings(earnings);
        let punch = PunchLog::new(now(), kind).with_labor_structure_id(JOB);
        let item = RuleItem::new(
            RuleItemId::from_u128(19),
            RuleSetId::from_u128(1),
            "urt",
            RuleClass::UnderReportedTipsOnOutPpr,
            rule_params! { DEFAULT_MESSAGE => "ABC", RESOURCE_MESSAGE_MAP => "{'en':'XYZ'}" },
        );
        UnderReportedTipsOnOutRule::new(Types, Jobs, Language(locale))
            .run_post_punch(&card, &punch, &item)
    }

    /// A row of the Groovy `where:` table: locale, punch type, shifts, earnings, expected message, scenario.
    type Row = (
        &'static str,
        UFTCPunchType,
        Vec<EmployeeShift>,
        Vec<EmployeeEarning>,
        Option<&'static str>,
        &'static str,
    );

    // ---- java_parity_tests: UnderReportedTipsOnOutRuleImplTest.groovy ----

    #[test]
    fn run_post_punch_should_either_return_a_prompt_object_or_empty() {
        use UFTCPunchType::{In, Out};
        let table: Vec<Row> = vec![
            (
                "en",
                In,
                vec![valid_shift()],
                vec![],
                None,
                "wrong punch type",
            ),
            ("en", Out, vec![], vec![], None, "no shifts to match to"),
            (
                "en",
                Out,
                vec![other()],
                vec![],
                None,
                "shift with wrong job",
            ),
            ("en", Out, vec![error()], vec![], None, "shift with error"),
            ("en", Out, vec![wrong_time()], vec![], None, "wrong time"),
            (
                "en",
                Out,
                vec![valid_shift()],
                vec![tip()],
                None,
                "tips are enough",
            ),
            (
                "en",
                Out,
                vec![valid_shift()],
                vec![not_tip()],
                Some("XYZ"),
                "do not count non tip earnings",
            ),
            (
                "es",
                Out,
                vec![valid_shift()],
                vec![not_tip()],
                Some("ABC"),
                "do not count non tip earnings, default message",
            ),
            (
                "en",
                Out,
                vec![valid_shift()],
                vec![tip_bad_date()],
                Some("XYZ"),
                "tip earning wrong date",
            ),
            (
                "en",
                Out,
                vec![valid_shift()],
                vec![tip_bad_job()],
                Some("XYZ"),
                "tip earning wrong job",
            ),
            (
                "en",
                Out,
                vec![valid_shift(), other()],
                vec![tip()],
                None,
                "extra shift with wrong job",
            ),
            (
                "en",
                Out,
                vec![valid_shift(), wrong_date()],
                vec![tip()],
                None,
                "extra shift with wrong date",
            ),
            (
                "en",
                Out,
                vec![valid_shift(), error()],
                vec![tip()],
                None,
                "extra shift with errors",
            ),
            (
                "en",
                Out,
                vec![valid_shift(), wrong_time()],
                vec![tip()],
                Some("XYZ"),
                "multiples",
            ),
            (
                "en",
                Out,
                vec![valid_shift(), wrong_time()],
                vec![tip(), tip()],
                None,
                "multiples 2",
            ),
        ];
        for (locale, kind, shifts, earnings, expected, scenario) in table {
            let requests = run(locale, kind, shifts, earnings);
            match expected {
                None => assert!(requests.is_empty(), "{scenario}"),
                Some(message) => {
                    let r = &requests[0];
                    assert_eq!(r.rule_item_id(), RuleItemId::from_u128(19), "{scenario}");
                    assert_eq!(
                        r.punch_log(),
                        &PunchLog::new(now(), kind).with_labor_structure_id(JOB),
                        "{scenario}"
                    );
                    assert_eq!(r.message(), message, "{scenario}");
                    assert_eq!(
                        r.responses(),
                        &[
                            PostPunchResponseDto::from_response(PostPunchResponse::Accept),
                            PostPunchResponseDto::from_response(PostPunchResponse::AddMoreTips)
                        ],
                        "{scenario}"
                    );
                }
            }
        }
    }

    // ---- behaviour from the Java ----

    #[test]
    fn handle_response_generates_nothing_and_there_are_no_offline_items() {
        let rule = UnderReportedTipsOnOutRule::new(Types, Jobs, Language("en"));
        let card = TimeCardData::new();
        let item = RuleItem::new(
            RuleItemId::from_u128(1),
            RuleSetId::from_u128(1),
            "u",
            RuleClass::UnderReportedTipsOnOutPpr,
            Default::default(),
        );
        let request = RequestForPostPunchResponse::new(
            PunchLog::new(now(), UFTCPunchType::Out),
            RuleItemId::from_u128(1),
            vec![],
            "",
        )
        .with_selected_response(PostPunchResponseDto::from_response(
            PostPunchResponse::Accept,
        ));
        assert_eq!(rule.handle_response(&card, &request, &item, "RS"), Ok(None));
        assert_eq!(
            rule.offline_post_punch_rule_items(&item, UFTCPunchType::Out),
            None
        );
    }

    #[test]
    fn a_tip_rate_exactly_at_the_job_rate_is_enough() {
        // 56 dollars over 8 hours is exactly 7.00 an hour.
        let mut e = earning(JOB.as_job_id(), TIP_TYPE, today());
        e.set_dollars(56.0);
        e.calc_and_set_total_dollars();
        assert!(run("en", UFTCPunchType::Out, vec![valid_shift()], vec![e]).is_empty());
    }

    #[test]
    fn a_job_with_no_tip_rate_never_prompts() {
        let shift = shift(EmployeeShiftId::from_u128(1), OTHER_JOB.as_job_id(), today(), now(), false);
        let punch = PunchLog::new(now(), UFTCPunchType::Out).with_labor_structure_id(OTHER_JOB);
        let card = TimeCardData::new().with_shifts(vec![shift]);
        let item = RuleItem::new(
            RuleItemId::from_u128(1),
            RuleSetId::from_u128(1),
            "u",
            RuleClass::UnderReportedTipsOnOutPpr,
            Default::default(),
        );
        let rule = UnderReportedTipsOnOutRule::new(Types, Jobs, Language("en"));
        assert!(rule.run_post_punch(&card, &punch, &item).is_empty());
    }

    #[test]
    fn with_no_configured_messages_the_default_message_is_empty() {
        let card = TimeCardData::new().with_shifts(vec![valid_shift()]);
        let punch = PunchLog::new(now(), UFTCPunchType::Out).with_labor_structure_id(JOB);
        let item = RuleItem::new(
            RuleItemId::from_u128(1),
            RuleSetId::from_u128(1),
            "u",
            RuleClass::UnderReportedTipsOnOutPpr,
            Default::default(),
        );
        let out = UnderReportedTipsOnOutRule::new(Types, Jobs, Language("en"))
            .run_post_punch(&card, &punch, &item);
        assert_eq!(out[0].message(), "");
    }

    #[test]
    fn an_unparseable_message_map_falls_back_to_the_default_message() {
        let card = TimeCardData::new().with_shifts(vec![valid_shift()]);
        let punch = PunchLog::new(now(), UFTCPunchType::Out).with_labor_structure_id(JOB);
        let item = RuleItem::new(
            RuleItemId::from_u128(1),
            RuleSetId::from_u128(1),
            "u",
            RuleClass::UnderReportedTipsOnOutPpr,
            rule_params! { DEFAULT_MESSAGE => "ABC", RESOURCE_MESSAGE_MAP => "not json" },
        );
        let out = UnderReportedTipsOnOutRule::new(Types, Jobs, Language("en"))
            .run_post_punch(&card, &punch, &item);
        assert_eq!(out[0].message(), "ABC");
    }
}
