//! `RuleType::PostPunch` — rules the time clock consults **after** it has accepted
//! a punch, to ask the employee a question or to generate an earning from the
//! answer.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/`,
//! configs at `.../watson/common/labor/rules/algorithm/postpunch/`.
//!
//! # A request/response protocol
//!
//! Each rule has two halves. [`run_post_punch`](PostPunchRule::run_post_punch) looks
//! at a punch and returns zero or more [`RequestForPostPunchResponse`]s — a message
//! and the answers the employee may choose from. The clock shows them and sends the
//! chosen answer back, and [`handle_response`](PostPunchRule::handle_response) turns
//! that into an earning request ([`TimekeepingEarning`]) or nothing. A third method
//! supplies the same questions to clocks that must ask **offline**.
//!
//! # The DTOs
//!
//! `RequestForPostPunchResponseDTO`, `PostPunchResponseDTO`, `OfflinePostPunchRuleItemDTO` and
//! `PunchLogDTO` live in `com.unifocus.watson.timeclock.common` — the time clock's own module,
//! **not in `taps`** (which consumes it as a jar). Ground truth:
//! `~/workspace/unifocus/uftc/ui-swing/src/main/java/com/unifocus/watson/timeclock/common/`
//! (a second, identical copy is under `uftc-java6/`). Slice 1 first reconstructed their shapes
//! from how the rules use them; they have since been checked against the source and corrected
//! (see the audit, "The DTOs against the time clock").
//!
//! # Slices
//!
//! Slice 1: the protocol, [`PostPunchResponse`], [`shift_matcher`] and
//! `NoOpPostPunch`.
//!
//! Slice 2: [`response_handler`] (the base the earning-generating rules share) and
//! [`short_break`].
//!
//! Slice 3: [`under_reported_tips_on_out`].
//!
//! Slice 4: [`missing_meal_break`].
//!
//! Slice 5: [`prompt_for_fixed_hours_earning`].
//!
//! Slice 6: [`certification_expiration`].
//!
//! Slice 7: [`missing_break`].
//!
//! Slice 8: [`schedule_validation_attestation`].
//!
//! Slice 9: the runner (`rules/runner/post_punch.rs`) and the registry.
//!
//! Slice 10: [`labor_structure_selection`], the last rule.

pub mod labor_structure_selection;
pub mod certification_expiration;
pub mod config;
pub mod missing_break;
pub mod missing_meal_break;
pub mod prompt_for_fixed_hours_earning;
pub mod response_handler;
pub mod schedule_validation_attestation;
pub mod shift_matcher;
pub mod short_break;
pub mod under_reported_tips_on_out;

use ids::{EarningTypeId, EmployeeId, JobId, LaborStructureId, RuleItemId};
use crate::coded_enum;
use crate::common::enums::earning_source::EarningSource;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use joda_rs::{LocalDate, LocalDateTime};
use std::collections::BTreeMap;

coded_enum! {
    /// An answer an employee can give at the clock. `PostPunchResponse`.
    ///
    /// Java's `fromCode` is `valueOf`, so the code is the constant's own name.
    PostPunchResponse {
        Yes => "YES",
        No => "NO",
        Ok => "OK",
        Accept => "ACCEPT",
        AddMoreTips => "ADD_MORE_TIPS",
        EnterBreak => "ENTER_BREAK",
        DidNotTakeBreak => "DID_NOT_TAKE_BREAK",
    }
}

impl PostPunchResponse {
    /// The resource key naming the answer. `getResourceKey()`.
    pub fn resource_key(&self) -> &'static str {
        match self {
            Self::Yes => "res_yes",
            Self::No => "res_no",
            Self::Ok => "res_ok",
            Self::Accept => "res_accept",
            Self::AddMoreTips => "res_addMoreTips",
            Self::EnterBreak => "res_enterBreak",
            Self::DidNotTakeBreak => "res_didNotTakeBreak",
        }
    }

    /// The English label (`ResourceMgr.lookup(resourceKey)`), which is also
    /// Java's `toString()`.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Yes => "Yes",
            Self::No => "No",
            Self::Ok => "OK",
            Self::Accept => "Accept",
            Self::AddMoreTips => "Add More Tips",
            Self::EnterBreak => "Enter Break",
            Self::DidNotTakeBreak => "Did Not Take Break",
        }
    }
}

/// An answer as shown to and returned from the clock. `PostPunchResponseDTO`:
/// the label shown (Java's `getResponse()`) and the [`PostPunchResponse`] code.
///
/// **Equality and hashing use the code alone** — Java's `equals`/`hashCode` do — so two
/// answers with the same code but different labels (say, in two languages) are equal.
#[derive(Debug, Clone)]
pub struct PostPunchResponseDto {
    response: String,
    code: String,
}

impl PartialEq for PostPunchResponseDto {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code
    }
}

impl Eq for PostPunchResponseDto {}

impl std::hash::Hash for PostPunchResponseDto {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.code.hash(state);
    }
}

impl PostPunchResponseDto {
    /// `new PostPunchResponseDTO(response, code)`.
    pub fn new(response: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            response: response.into(),
            code: code.into(),
        }
    }

    /// `PostPunchResponseDTOCreator.create(response)`: the English label and the
    /// enum name as code.
    pub fn from_response(response: PostPunchResponse) -> Self {
        Self::new(response.label(), response.code())
    }

    /// `getResponse()`: the label shown.
    pub fn response(&self) -> &str {
        &self.response
    }

    /// `getCode()`.
    pub fn code(&self) -> &str {
        &self.code
    }
}

/// A value in a request's free-form extra data. `RequestForPostPunchResponseDTO.getExtraData()`
/// is a `Map<String, Object>`; the rules put strings, a time (possibly null) and a number.
#[derive(Debug, Clone, PartialEq)]
pub enum ExtraDataValue {
    /// A string.
    Text(String),
    /// A time, or null.
    DateTime(Option<LocalDateTime>),
    /// A number.
    Number(f64),
    /// An integer.
    Integer(i64),
}

/// A question for the clock to ask. `RequestForPostPunchResponseDTO`.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestForPostPunchResponse {
    punch_log: PunchLog,
    rule_item_id: RuleItemId,
    responses: Vec<PostPunchResponseDto>,
    message: String,
    selected_response: Option<PostPunchResponseDto>,
    extra_data: BTreeMap<String, ExtraDataValue>,
    employee_id: Option<EmployeeId>,
}

impl RequestForPostPunchResponse {
    /// `new RequestForPostPunchResponseDTO(punchLog, ruleItemID, responses, message)`.
    pub fn new(
        punch_log: PunchLog,
        rule_item_id: RuleItemId,
        responses: Vec<PostPunchResponseDto>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            punch_log,
            rule_item_id,
            responses,
            message: message.into(),
            selected_response: None,
            extra_data: BTreeMap::new(),
            employee_id: None,
        }
    }

    /// Set the employee the question is for. `setEmployeeId()`.
    #[must_use]
    pub fn with_employee_id(mut self, employee_id: EmployeeId) -> Self {
        self.employee_id = Some(employee_id);
        self
    }

    /// `getEmployeeId()`: `None` until set.
    pub fn employee_id(&self) -> Option<EmployeeId> {
        self.employee_id
    }

    /// `getExtraData().put(key, value)`.
    #[must_use]
    pub fn with_extra(mut self, key: impl Into<String>, value: ExtraDataValue) -> Self {
        self.extra_data.insert(key.into(), value);
        self
    }

    /// `getExtraData()`: what the rule attached for the clock to hand back.
    pub fn extra_data(&self) -> &BTreeMap<String, ExtraDataValue> {
        &self.extra_data
    }

    /// Record the answer the employee chose. `selectedResponse = ...`.
    #[must_use]
    pub fn with_selected_response(mut self, response: PostPunchResponseDto) -> Self {
        self.selected_response = Some(response);
        self
    }

    /// `getPunchLogDTO()`.
    pub fn punch_log(&self) -> &PunchLog {
        &self.punch_log
    }

    /// `getPunchLogDTO()`, mutable (the specs retype the punch).
    pub fn punch_log_mut(&mut self) -> &mut PunchLog {
        &mut self.punch_log
    }

    /// `getRuleItemID()`.
    pub fn rule_item_id(&self) -> RuleItemId {
        self.rule_item_id
    }

    /// The answers on offer.
    pub fn responses(&self) -> &[PostPunchResponseDto] {
        &self.responses
    }

    /// `getMessage()`.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// `getSelectedResponse()`: the answer chosen, once the clock has sent it back.
    pub fn selected_response(&self) -> Option<&PostPunchResponseDto> {
        self.selected_response.as_ref()
    }
}

/// A question packaged for an offline clock. `OfflinePostPunchRuleItemDTO`:
/// the rule item, the punch type it applies to, the message, the answers as a JSON
/// string and, in the time clock's current class, a string of extra data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflinePostPunchRuleItem {
    rule_item_id: RuleItemId,
    punch_type: String,
    message: String,
    responses_json: String,
    extra_data: Option<String>,
}

impl OfflinePostPunchRuleItem {
    /// `new OfflinePostPunchRuleItemDTO(ruleItemID, punchType, message, responsesJson)`.
    pub fn new(
        rule_item_id: RuleItemId,
        punch_type: impl Into<String>,
        message: impl Into<String>,
        responses_json: impl Into<String>,
    ) -> Self {
        Self {
            rule_item_id,
            punch_type: punch_type.into(),
            message: message.into(),
            responses_json: responses_json.into(),
            extra_data: None,
        }
    }

    /// The time clock's class also carries a string of extra data between the message and
    /// the answers; the rules (as `taps` calls them) never set it.
    #[must_use]
    pub fn with_extra_data(mut self, extra_data: impl Into<String>) -> Self {
        self.extra_data = Some(extra_data.into());
        self
    }

    /// `getExtraData()`.
    pub fn extra_data(&self) -> Option<&str> {
        self.extra_data.as_deref()
    }

    /// The rule item's id.
    pub fn rule_item_id(&self) -> RuleItemId {
        self.rule_item_id
    }
    /// The punch type's name.
    pub fn punch_type(&self) -> &str {
        &self.punch_type
    }
    /// The message to ask.
    pub fn message(&self) -> &str {
        &self.message
    }
    /// The answers, as JSON.
    pub fn responses_json(&self) -> &str {
        &self.responses_json
    }
}

/// An earning to be created, as the response handlers return it.
/// `TimekeepingEarningDTO` (reduced to ids; Java carries `IDName` beans).
#[derive(Debug, Clone, PartialEq)]
pub struct TimekeepingEarning {
    /// `getEmployee().getID()`.
    pub employee_id: EmployeeId,
    /// `getJob().getID()`.
    pub job_id: JobId,
    /// `getEarningType().getID()`.
    pub earning_type_id: EarningTypeId,
    /// `getEarningDate()`.
    pub earning_date: LocalDate,
    /// `getPayDate()`.
    pub pay_date: LocalDate,
    /// `getHours()`.
    pub hours: f64,
    /// `getDollars()`.
    pub dollars: f64,
    /// `getRate()`.
    pub rate: f64,
    /// `getSource()`.
    pub source: EarningSource,
    /// `getNote()`.
    pub note: String,
    /// `getRuleItemID()`.
    pub rule_item_id: Option<RuleItemId>,
}

/// The message a prompt shows: the `resourceMessageMap` entry for the language, else
/// `defaultMessage`. Shared by the rules whose message is a per-language map.
///
/// Java builds a `JSONObject` from the map and throws on bad text; an unparseable map
/// falls back to the default message here (divergence 146).
pub(crate) fn localized_message(
    params: &crate::rules::params::RuleParams,
    language: &str,
) -> String {
    params
        .get(config::RESOURCE_MESSAGE_MAP)
        .and_then(|text| crate::common::json_resource_map::parse(text).ok())
        .and_then(|pairs| pairs.into_iter().find(|(key, _)| key == language))
        .map(|(_, message)| message)
        .unwrap_or_else(|| {
            params
                .get(config::DEFAULT_MESSAGE)
                .unwrap_or_default()
                .to_string()
        })
}

/// Where Java throws from a post-punch rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostPunchError {
    /// `handleResponse` was called with no answer selected (a null dereference).
    NoResponseSelected,
    /// The selected answer's code is not a [`PostPunchResponse`]
    /// (`IllegalArgumentException` from `valueOf`).
    UnknownResponse(String),
    /// The selected answer is not a labor structure id (`Integer.parseInt` throws).
    InvalidLaborStructureSelection(String),
    /// The job a punch names does not exist (a null dereference in Java).
    UnknownLaborStructure(Option<LaborStructureId>),
    /// A rule dereferenced the latest **rejected** IN punch where there was none
    /// (a null pointer in Java).
    NoRejectedPunchFound,
    /// `assignmentIdFromHomeJob`'s `RuntimeException`: no job on the request and
    /// the employee has no home job on the earning date.
    LaborStructureNotDetermined {
        /// The employee's id.
        employee_id: EmployeeId,
        /// The date the home job was wanted on.
        date: LocalDate,
    },
}

impl std::fmt::Display for PostPunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoResponseSelected => write!(f, "no response was selected"),
            Self::UnknownResponse(code) => write!(f, "unknown post punch response code {code}"),
            Self::NoRejectedPunchFound => write!(f, "no rejected IN punch was found"),
            Self::InvalidLaborStructureSelection(code) => {
                write!(f, "selected answer {code} is not a job id")
            }
            Self::UnknownLaborStructure(Some(id)) => write!(f, "no job with id {id}"),
            Self::UnknownLaborStructure(None) => write!(f, "the punch names no job"),
            Self::LaborStructureNotDetermined { employee_id, date } => {
                write!(
                    f,
                    "Job ID could not be determined for employee {employee_id} on {date}"
                )
            }
        }
    }
}

impl std::error::Error for PostPunchError {}

/// `PostPunchRuleImpl`.
pub trait PostPunchRule {
    /// `runPostPunch(timeCard, punchLogDTO, ruleItem)`: the questions this punch
    /// raises, if any.
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse>;

    /// `handleResponse(timeCard, request, ruleItem)`: the earning the chosen answer
    /// generates, if any. `rule_set_name` is `ruleItem.getRuleSet().getName()`, for
    /// the earning's note.
    ///
    /// An `Err` is where Java throws (divergence 144).
    fn handle_response(
        &self,
        time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError>;

    /// `offlinePostPunchRuleItems(ruleItem, punchType)`. Java's no-op returns
    /// `null` rather than an empty list; that is `None` here.
    fn offline_post_punch_rule_items(
        &self,
        rule_item: &RuleItem,
        punch_type: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>>;
}

/// `NoOpPostPunchRuleImpl`: asks nothing and generates nothing.
pub struct NoOpPostPunchRule;

impl PostPunchRule for NoOpPostPunchRule {
    fn run_post_punch(
        &self,
        _t: &dyn TimeCard,
        _p: &PunchLog,
        _r: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        Vec::new()
    }

    fn handle_response(
        &self,
        _t: &dyn TimeCard,
        _q: &RequestForPostPunchResponse,
        _r: &RuleItem,
        _n: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        Ok(None)
    }

    fn offline_post_punch_rule_items(
        &self,
        _r: &RuleItem,
        _p: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use ids::RuleSetId;
    use super::*;
    use crate::entity::time_card::TimeCardData;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDateTime;

    // ---- java_parity_tests: PostPunchResponseTest.groovy ----

    #[test]
    fn from_code_should_return_the_correct_enum() {
        for (code, expected) in [
            ("YES", PostPunchResponse::Yes),
            ("NO", PostPunchResponse::No),
            ("OK", PostPunchResponse::Ok),
            ("ACCEPT", PostPunchResponse::Accept),
            ("ADD_MORE_TIPS", PostPunchResponse::AddMoreTips),
        ] {
            assert_eq!(PostPunchResponse::from_code(code), Some(expected));
        }
    }

    /// Java's `valueOf` throws `IllegalArgumentException`; an unknown code is `None`.
    #[test]
    fn an_invalid_code_is_none() {
        assert_eq!(PostPunchResponse::from_code("invalidCode"), None);
    }

    // ---- java_parity_tests: PostPunchResponseDTOCreatorTest.groovy ----

    #[test]
    fn create_returns_a_dto_with_the_label_as_response_and_the_enum_name_as_code() {
        for response in [PostPunchResponse::Yes, PostPunchResponse::No] {
            let dto = PostPunchResponseDto::from_response(response);
            assert_eq!(dto.response(), response.label());
            assert_eq!(dto.code(), response.code());
        }
        assert_eq!(
            PostPunchResponseDto::from_response(PostPunchResponse::Yes).response(),
            "Yes"
        );
    }

    // ---- behaviour from the Java ----

    /// Java's `PostPunchResponseDTO.equals` compares codes only.
    #[test]
    fn a_response_dto_is_equal_to_another_with_the_same_code_whatever_its_label() {
        let yes = PostPunchResponseDto::from_response(PostPunchResponse::Yes);
        assert_eq!(yes, PostPunchResponseDto::new("Oui", "YES"));
        assert_ne!(yes, PostPunchResponseDto::new("Yes", "NO"));
        let mut set = std::collections::HashSet::new();
        set.insert(yes);
        assert!(set.contains(&PostPunchResponseDto::new("Ja", "YES")));
    }

    #[test]
    fn the_dtos_carry_the_time_clocks_other_fields() {
        let punch = PunchLog::new(LocalDateTime::of(2014, 5, 6, 8, 0, 0), UFTCPunchType::In)
            .with_extra_data("{}")
            .with_other_info("note")
            .with_auto_punch_mode(true)
            .with_location(40.1, -75.2, 12)
            .with_offline_sent(LocalDateTime::of(2014, 5, 6, 9, 0, 0));
        assert_eq!(
            (punch.extra_data(), punch.other_info()),
            (Some("{}"), Some("note"))
        );
        assert!(punch.is_offline() && punch.is_auto_punch_mode());
        assert_eq!(
            (punch.latitude(), punch.longitude(), punch.accuracy()),
            (Some(40.1), Some(-75.2), Some(12))
        );
        assert_eq!(
            punch.offline_sent(),
            Some(LocalDateTime::of(2014, 5, 6, 9, 0, 0))
        );
        let request = RequestForPostPunchResponse::new(punch, RuleItemId::from_u128(1), vec![], "").with_employee_id(EmployeeId::from_u128(7));
        assert_eq!(request.employee_id(), Some(EmployeeId::from_u128(7)));
        assert_eq!(
            OfflinePostPunchRuleItem::new(RuleItemId::from_u128(1), "IN", "m", "[]").extra_data(),
            None
        );
        assert_eq!(
            OfflinePostPunchRuleItem::new(RuleItemId::from_u128(1), "IN", "m", "[]")
                .with_extra_data("x")
                .extra_data(),
            Some("x")
        );
    }

    #[test]
    fn every_response_has_a_distinct_resource_key_and_label() {
        let mut keys: Vec<_> = PostPunchResponse::VALUES
            .iter()
            .map(|r| r.resource_key())
            .collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 7);
        assert!(
            PostPunchResponse::VALUES
                .iter()
                .all(|r| r.resource_key().starts_with("res_"))
        );
    }

    #[test]
    fn the_no_op_rule_asks_nothing_generates_nothing_and_has_no_offline_items() {
        let card = TimeCardData::new();
        let item = RuleItem::new(RuleItemId::from_u128(1), RuleSetId::from_u128(1), "noop", RuleClass::NoOpPpr, Default::default());
        let punch = PunchLog::new(LocalDateTime::of(2014, 5, 6, 8, 0, 0), UFTCPunchType::In);
        assert!(
            NoOpPostPunchRule
                .run_post_punch(&card, &punch, &item)
                .is_empty()
        );
        let request = RequestForPostPunchResponse::new(punch, RuleItemId::from_u128(1), vec![], "")
            .with_selected_response(PostPunchResponseDto::from_response(PostPunchResponse::No));
        assert_eq!(
            NoOpPostPunchRule.handle_response(&card, &request, &item, "RS"),
            Ok(None)
        );
        assert_eq!(
            NoOpPostPunchRule.offline_post_punch_rule_items(&item, UFTCPunchType::Out),
            None
        );
    }

    #[test]
    fn a_request_carries_its_punch_rule_item_message_and_answers() {
        let punch = PunchLog::new(LocalDateTime::of(2014, 5, 6, 8, 0, 0), UFTCPunchType::Out)
            .with_emp_id("E1")
            .with_labor_structure_id(LaborStructureId::from_u128(4));
        let request = RequestForPostPunchResponse::new(
            punch.clone(),
            RuleItemId::from_u128(19),
            vec![PostPunchResponseDto::from_response(PostPunchResponse::Yes)],
            "Take a break?",
        );
        assert_eq!(
            (
                request.rule_item_id(),
                request.message(),
                request.responses().len()
            ),
            (RuleItemId::from_u128(19), "Take a break?", 1)
        );
        assert_eq!(request.punch_log(), &punch);
        assert_eq!(
            (
                request.punch_log().emp_id(),
                request.punch_log().labor_structure_id()
            ),
            ("E1", Some(LaborStructureId::from_u128(4)))
        );
        assert!(request.selected_response().is_none());
    }
}

/// Dispatch for the post-punch rules. `RuleImplFactory`, narrowed to this family.
///
/// Every rule owns its ports, so the ones several share — jobs, raw punches, property data
/// and the language — must be `Clone`, in practice a cheap handle onto the same store.
#[allow(clippy::type_complexity)]
pub struct PostPunchRegistry<T, A, R, D, C, L, P, G, X, U>
where
    T: crate::rules::ports::EarningTypePort,
    A: crate::rules::ports::LaborStructurePort,
    R: crate::rules::ports::RawPunchLogPort + Clone,
    D: crate::rules::ports::PropertyDataPort + crate::rules::ports::DefaultShiftCategoryPort,
    C: crate::rules::ports::CurrentDateTimePort,
    L: crate::rules::ports::DefaultLocalePort,
    P: crate::rules::ports::CurrentPropertyIdPort,
    G: crate::rules::ports::PostPunchResponseLogPort,
    X: crate::rules::ports::ActualLaborStructureLogPort,
    U: crate::rules::ports::CurrentUserPort,
{
    no_op: NoOpPostPunchRule,
    labor_structure_selection: labor_structure_selection::LaborStructureSelectionRule<A, X, U>,
    prompt_fixed_hours:
        prompt_for_fixed_hours_earning::PromptForFixedHoursEarningRule<A, R, D, C, L>,
    under_reported_tips: under_reported_tips_on_out::UnderReportedTipsOnOutRule<T, A, L>,
    certification_expiration: certification_expiration::CertificationExpirationRule<A, P>,
    missing_meal_break: missing_meal_break::MissingMealBreakRule,
    short_break: short_break::ShortBreakPostPunchRule<R>,
    missing_break: missing_break::MissingBreakPostPunchRule<R, A, D, G>,
    schedule_validation:
        schedule_validation_attestation::ScheduleValidationAttestationPostPunchRule<R>,
}

impl<T, A, R, D, C, L, P, G, X, U> PostPunchRegistry<T, A, R, D, C, L, P, G, X, U>
where
    T: crate::rules::ports::EarningTypePort,
    A: crate::rules::ports::LaborStructurePort + Clone,
    R: crate::rules::ports::RawPunchLogPort + Clone,
    D: crate::rules::ports::PropertyDataPort + crate::rules::ports::DefaultShiftCategoryPort + Clone,
    C: crate::rules::ports::CurrentDateTimePort,
    L: crate::rules::ports::DefaultLocalePort + Clone,
    P: crate::rules::ports::CurrentPropertyIdPort,
    G: crate::rules::ports::PostPunchResponseLogPort,
    X: crate::rules::ports::ActualLaborStructureLogPort,
    U: crate::rules::ports::CurrentUserPort,
{
    /// Build every rule over the shared ports.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        earning_types: T,
        labor_structures: A,
        raw_punch_logs: R,
        property_data: D,
        clock: C,
        locale: L,
        current_property: P,
        response_logs: G,
        labor_structure_log: X,
        user: U,
    ) -> Self {
        Self {
            no_op: NoOpPostPunchRule,
            labor_structure_selection: labor_structure_selection::LaborStructureSelectionRule::new(
                labor_structures.clone(),
                labor_structure_log,
                user,
            ),
            prompt_fixed_hours: prompt_for_fixed_hours_earning::PromptForFixedHoursEarningRule::new(
                labor_structures.clone(),
                raw_punch_logs.clone(),
                property_data.clone(),
                clock,
                locale.clone(),
            ),
            under_reported_tips: under_reported_tips_on_out::UnderReportedTipsOnOutRule::new(
                earning_types,
                labor_structures.clone(),
                locale,
            ),
            certification_expiration: certification_expiration::CertificationExpirationRule::new(
                labor_structures.clone(),
                current_property,
            ),
            missing_meal_break: missing_meal_break::MissingMealBreakRule,
            short_break: short_break::ShortBreakPostPunchRule::new(raw_punch_logs.clone()),
            missing_break: missing_break::MissingBreakPostPunchRule::new(
                raw_punch_logs.clone(),
                labor_structures,
                property_data,
                response_logs,
            ),
            schedule_validation:
                schedule_validation_attestation::ScheduleValidationAttestationPostPunchRule::new(
                    raw_punch_logs,
                ),
        }
    }
}

impl<T, A, R, D, C, L, P, G, X, U> crate::rules::dispatch::RuleRegistry<dyn PostPunchRule>
    for PostPunchRegistry<T, A, R, D, C, L, P, G, X, U>
where
    T: crate::rules::ports::EarningTypePort + 'static,
    A: crate::rules::ports::LaborStructurePort + 'static,
    R: crate::rules::ports::RawPunchLogPort + Clone + 'static,
    D: crate::rules::ports::PropertyDataPort + crate::rules::ports::DefaultShiftCategoryPort + 'static,
    C: crate::rules::ports::CurrentDateTimePort + 'static,
    L: crate::rules::ports::DefaultLocalePort + 'static,
    P: crate::rules::ports::CurrentPropertyIdPort + 'static,
    G: crate::rules::ports::PostPunchResponseLogPort + 'static,
    X: crate::rules::ports::ActualLaborStructureLogPort + 'static,
    U: crate::rules::ports::CurrentUserPort + 'static,
{
    fn rule_type(&self) -> crate::rules::rule_type::RuleType {
        crate::rules::rule_type::RuleType::PostPunch
    }

    fn rule_for(
        &self,
        rule_class: crate::rules::rule_class::RuleClass,
    ) -> Option<&(dyn PostPunchRule + 'static)> {
        use crate::rules::rule_class::RuleClass;
        match rule_class {
            RuleClass::NoOpPpr => Some(&self.no_op),
            RuleClass::LaborStructureSelectionPpr => Some(&self.labor_structure_selection),
            RuleClass::PromptFixedHrsEarnPpr => Some(&self.prompt_fixed_hours),
            RuleClass::UnderReportedTipsOnOutPpr => Some(&self.under_reported_tips),
            RuleClass::CertExpirationPpr => Some(&self.certification_expiration),
            RuleClass::MissingMealBreakPpr => Some(&self.missing_meal_break),
            RuleClass::ShortBreakPpr => Some(&self.short_break),
            RuleClass::MissingBreakPpr => Some(&self.missing_break),
            RuleClass::ScheduleValidationAttestationPpr => Some(&self.schedule_validation),
            _ => None,
        }
    }
}

#[cfg(test)]
mod registry_tests {
    use ids::{PropertyId, UserId};
    use super::*;
    use crate::common::enums::punch_type::PunchType;
    use crate::common::enums::uom::UOM;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::post_punch_response_log::PostPunchResponseLog;
    use crate::entity::raw_punch_log::RawPunchLog;
    use crate::rules::algorithm::dailyearning::fixtures::{FixedEarningType, earning_type};
    use crate::rules::dispatch::RuleRegistry;
    use crate::rules::ports::*;

    #[derive(Clone)]
    struct Jobs;
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, _id: LaborStructureId) -> Option<LaborStructure> {
            None
        }
    }
    #[derive(Clone)]
    struct Raw;
    impl RawPunchLogPort for Raw {
        fn latest_rejected_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            _: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            None
        }
    }
    #[derive(Clone)]
    struct Data;
    impl crate::rules::ports::DefaultShiftCategoryPort for Data {
        fn default_shift_category_id(&self, _: PropertyId) -> ids::ShiftCategoryId {
            ids::ShiftCategoryId::from_u128(999_999)
        }
    }
    impl PropertyDataPort for Data {
        fn value(&self, _: PropertyId, _: PropertyDataKey) -> Option<String> {
            None
        }
        fn value_as_double(&self, _: PropertyId, _: PropertyDataKey) -> Option<f64> {
            None
        }
        fn value_as_boolean(&self, _: PropertyId, _: PropertyDataKey) -> Option<bool> {
            None
        }
    }
    struct Clock;
    impl CurrentDateTimePort for Clock {
        fn current_date_time_for_current_property(&self) -> LocalDateTime {
            LocalDateTime::of(2014, 5, 6, 0, 0, 0)
        }
    }
    #[derive(Clone)]
    struct Language;
    impl DefaultLocalePort for Language {
        fn default_language(&self) -> String {
            "en".into()
        }
    }
    struct PropertyIdStub;
    impl CurrentPropertyIdPort for PropertyIdStub {
        fn property_id(&self) -> PropertyId {
            PropertyId::from_u128(1)
        }
    }
    struct LaborStructureLog;
    impl ActualLaborStructureLogPort for LaborStructureLog {
        fn log_actual_labor_structure(&self, _: &str, _: LaborStructureId, _: UserId, _: LocalDateTime, _: PropertyId) {}
    }
    struct User;
    impl CurrentUserPort for User {
        fn watson_user_id(&self) -> UserId {
            UserId::from_u128(1)
        }
        fn client_local_date_time(&self) -> LocalDateTime {
            LocalDateTime::of(2014, 5, 6, 0, 0, 0)
        }
    }
    struct Logs;
    impl PostPunchResponseLogPort for Logs {
        fn post_punch_response_log_for_date(
            &self,
            _: EmployeeId,
            _: RuleItemId,
            _: LocalDate,
        ) -> Option<PostPunchResponseLog> {
            None
        }
    }

    /// All nine catalogue entries dispatch, none is missing.
    #[test]
    fn every_ported_post_punch_rule_class_dispatches() {
        let registry = PostPunchRegistry::new(
            FixedEarningType(earning_type(UOM::Hours)),
            Jobs,
            Raw,
            Data,
            Clock,
            Language,
            PropertyIdStub,
            Logs,
            LaborStructureLog,
            User,
        );
        assert_eq!(registry.dispatchable().len(), 9);
        assert!(registry.missing().is_empty());
    }
}
