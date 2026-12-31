//! Port of `MissingBreakPostPunchRuleImpl`, its two break requirements, and its
//! response handler's spec.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/missingbreak/`.
//!
//! The largest post-punch rule: asks the employee YES / NO about a meal break that was
//! missing, short or late, and a **NO** adds an earning (through the shared response
//! handler). It runs on two punch types.
//!
//! # On OUT
//!
//! The shift the OUT closes is found with `PostPunchShiftMatcher` (error-free, same job).
//! - **No such shift and `checkForRejectedPunches`**: the shift is *reconstructed* from the
//!   clock's raw punches (see below) and judged the same way.
//! - **Otherwise** nothing, unless a shift was found.
//!
//! A shift is judged only if its net hours (adjusted or rounded times, per `actualPunchTime`)
//! are at least `minShiftLength` and **not more than** `maxHoursWorked`. Then, depending on
//! `checkMissingBreaks`:
//!
//! - **On** (the default): the breaks of at least `minBreakLength` hours are paired **BREAK
//!   immediately followed by BACK**. The *first* break is the first starting more than 0 and up
//!   to `firstBreakLimit` hours after the IN, or failing that the first starting later than the
//!   limit and inside the shift; the *second* likewise from `firstBreakLimit` to `secBreakLimit`,
//!   never reusing the first. A requirement applies only if the shift is at least its
//!   `…MinShiftLength` long. **Missing** → the `…MissingBreakMessage`; **present but starting
//!   after its limit** → the `…LateBreakMessage`.
//! - **Off**: all breaks are paired by position, and three are looked for (up to the first
//!   limit, up to the second, up to 24 hours). A break that is **short** (under `minBreakLength`)
//!   asks the missing message; one that is **late** (or absent while the next one exists) asks
//!   the late message. *No break at all asks nothing.*
//!
//! Requests come out ordered first-break then second-break; each carries `inPunch`,
//! `minBreakLength` and `breakOrder` (1 or 2).
//!
//! ## Reconstructing a shift from raw punches
//!
//! With no matching shift, the latest raw IN within the property's longest shift before the OUT
//! (`maxShiftTA`, default 15 h) is taken as the start, and the first BREAK/BACK after it and the
//! latest BREAK/BACK after that, from the clock's raw punches — an employee's own punches on a
//! shift with errors win where present. The shift's hours are IN→OUT less each break (a break
//! with only one end counts as `minBreakLength`), or `minShiftLength` if that is not positive.
//! No raw IN, no requests.
//!
//! # On BACK, with `checkForInBackPunches`
//!
//! An attestation if the employee has no IN or no BREAK on record: with a matched shift that has
//! no punches, or none of type BREAK, or with none matched and no accepted (or, with
//! `checkForRejectedPunches`, no raw) IN or BREAK since the longest shift began. It sends **two**
//! requests, one for each missing-break message. **Their message text is the parameter's name**
//! (`"firstMissingBreakMessage"`), not its configured value — a bug in Java, reproduced.
//!
//! # Responding
//!
//! With `checkForOnlyOneEarning`, no earning if the employee already answered NO to this rule item
//! today **and** the card already has an earning of the configured type dated today.

use ids::{EmployeeShiftId, EmployeeShiftPunchId, PropertyId};
use crate::rules::ports::DefaultShiftCategoryPort;
use super::config::{
    CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE, CHECK_FOR_ONLY_ONE_EARNING, CHECK_FOR_REJECTED_PUNCHES,
    CHECK_MISSING_BREAKS_PROP, EARNING_HOURS_PROP, FIRST_LATE_BREAK_MESSAGE_PROP,
    FIRST_MISSING_BREAK_MESSAGE, MAX_HOURS_WORKED_PROP, MIN_SHIFT_LENGTH_PROP, MISSING_BREAK_NAME,
    MissingBreakPostPunchRuleConfig, SECOND_LATE_BREAK_MESSAGE_PROP, SECOND_MISSING_BREAK_MESSAGE,
};
use super::response_handler::{PostPunchResponseHandler, ResponseHandlerSpec};
use super::shift_matcher::{find_any_matching_shift_for_punch, find_matching_shift_for_punch};
use super::short_break::responses_json;
use super::{
    ExtraDataValue, OfflinePostPunchRuleItem, PostPunchError, PostPunchResponse,
    PostPunchResponseDto, PostPunchRule, RequestForPostPunchResponse, TimekeepingEarning,
};
use crate::common::dates::duration_in_fractional_hours;
use crate::common::enums::punch_source::PunchSource;
use crate::common::enums::punch_type::PunchType;
use crate::common::enums::shift_type::ShiftType;
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::labor_structure::LaborStructure;
use crate::entity::employee::Employee;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::employee_shift_punch::EmployeeShiftPunch;
use crate::entity::punch_log::PunchLog;
use crate::entity::raw_punch_log::RawPunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::algorithm::shiftearning::config::{
    ACTUAL_PUNCH_PROP, FIRST_BREAK_LIMIT, FIRST_MIN_SHIFT_LENGTH, MIN_BREAK_LENGTH,
    SEC_BREAK_LIMIT, SEC_MIN_SHIFT_LENGTH,
};
use crate::rules::params::RuleParams;
use crate::rules::ports::{
    LaborStructurePort, PostPunchResponseLogPort, PropertyDataKey, PropertyDataPort, RawPunchLogPort,
};
use crate::rules::rule_config::RuleConfig;
use date_range_rs::datetimerange::date_time_range::DateTimeRange;
use joda_rs::LocalDateTime;

const RESPONSES: [PostPunchResponse; 2] = [PostPunchResponse::Yes, PostPunchResponse::No];
const GENERATE_EARNING: [PostPunchResponse; 1] = [PostPunchResponse::No];
/// `PropertyDataKey.maxShiftTA`'s default.
const DEFAULT_MAX_SHIFT_TA: f64 = 15.0;
const HOURS_PER_DAY: f64 = 24.0;

/// `MissingBreakPostPunchRuleResponseHandler`'s five getters.
pub struct MissingBreakResponseHandlerSpec;

impl ResponseHandlerSpec for MissingBreakResponseHandlerSpec {
    fn rule_config(&self) -> &dyn RuleConfig {
        &MissingBreakPostPunchRuleConfig
    }
    fn config_name(&self) -> &str {
        MISSING_BREAK_NAME
    }
    fn responses_that_generate_earnings(&self) -> &[PostPunchResponse] {
        &GENERATE_EARNING
    }
    fn earning_prop(&self) -> Option<&str> {
        Some(EARNING)
    }
    fn earning_hours_prop(&self) -> Option<&str> {
        Some(EARNING_HOURS_PROP)
    }
    fn check_for_rejected_punches_prop(&self) -> Option<&str> {
        Some(CHECK_FOR_REJECTED_PUNCHES)
    }
    fn max_hours_worked_prop(&self) -> Option<&str> {
        Some(MAX_HOURS_WORKED_PROP)
    }
}

/// `MissingBreakRequirement`: one of the two breaks the shift must have, judged by
/// whether it exists and whether it starts soon enough.
#[derive(Debug, Clone)]
pub struct MissingBreakRequirement {
    min_shift_length: f64,
    break_limit: f64,
    break_period: Option<DateTimeRange>,
}

impl MissingBreakRequirement {
    /// `new MissingBreakRequirement(minShiftLength, breakLimit, breakPeriod)`.
    pub fn new(
        min_shift_length: f64,
        break_limit: f64,
        break_period: Option<DateTimeRange>,
    ) -> Self {
        Self {
            min_shift_length,
            break_limit,
            break_period,
        }
    }
    /// `getMinShiftLength()`.
    pub fn min_shift_length(&self) -> f64 {
        self.min_shift_length
    }
    /// `breakIsMissing()`.
    pub fn break_is_missing(&self) -> bool {
        self.break_period.is_none()
    }
    /// `breakIsNotWithinConfiguredTimeLimit(shiftStart)`: there is a break, and it starts
    /// **more than** the limit after the shift started.
    pub fn break_is_not_within_configured_time_limit(&self, shift_start: LocalDateTime) -> bool {
        self.break_period.as_ref().is_some_and(|p| {
            duration_in_fractional_hours(shift_start, p.start()) > self.break_limit
        })
    }
    /// `breakIsMissingOrNotWithinConfiguredTimeLimit(shiftStart)`.
    pub fn break_is_missing_or_not_within_configured_time_limit(
        &self,
        shift_start: LocalDateTime,
    ) -> bool {
        self.break_is_missing() || self.break_is_not_within_configured_time_limit(shift_start)
    }
}

/// `ShortOrLateBreakRequirement`: a break judged on its length as well as its timing,
/// with the *next* break to tell "late" from "never taken".
#[derive(Debug, Clone)]
pub struct ShortOrLateBreakRequirement {
    min_shift_length: f64,
    minimum_break_length: f64,
    break_limit: f64,
    current_break: Option<DateTimeRange>,
    next_break: Option<DateTimeRange>,
}

impl ShortOrLateBreakRequirement {
    /// `new ShortOrLateBreakRequirement(minShiftLength, minimumBreakLength, breakLimit,
    /// currentBreakPeriod, nextBreakPeriod)`.
    pub fn new(
        min_shift_length: f64,
        minimum_break_length: f64,
        break_limit: f64,
        current_break: Option<DateTimeRange>,
        next_break: Option<DateTimeRange>,
    ) -> Self {
        Self {
            min_shift_length,
            minimum_break_length,
            break_limit,
            current_break,
            next_break,
        }
    }
    /// `getMinShiftLength()`.
    pub fn min_shift_length(&self) -> f64 {
        self.min_shift_length
    }
    /// `breakIsShort()`: there is a break and it is under the minimum length.
    pub fn break_is_short(&self) -> bool {
        self.current_break.as_ref().is_some_and(|p| {
            duration_in_fractional_hours(p.start(), p.end()) < self.minimum_break_length
        })
    }
    /// `breakIsLate(shiftStart)`: no current break but a next one exists, or the current one
    /// starts more than the limit after the shift started.
    pub fn break_is_late(&self, shift_start: LocalDateTime) -> bool {
        match &self.current_break {
            None => self.next_break.is_some(),
            Some(p) => duration_in_fractional_hours(shift_start, p.start()) > self.break_limit,
        }
    }
    /// `breakIsShortOrLate(shiftStart)`.
    pub fn break_is_short_or_late(&self, shift_start: LocalDateTime) -> bool {
        match &self.current_break {
            None => self.next_break.is_some(),
            Some(p) => {
                duration_in_fractional_hours(p.start(), p.end()) < self.minimum_break_length
                    || duration_in_fractional_hours(shift_start, p.start()) > self.break_limit
            }
        }
    }
}

/// `MissingBreakPostPunchRuleImpl`.
pub struct MissingBreakPostPunchRule<
    R: RawPunchLogPort + Clone,
    A: LaborStructurePort,
    D: PropertyDataPort + DefaultShiftCategoryPort,
    L: PostPunchResponseLogPort,
> {
    raw_punch_logs: R,
    labor_structures: A,
    property_data: D,
    response_logs: L,
    handler: PostPunchResponseHandler<MissingBreakResponseHandlerSpec, R>,
}

/// `findBreakPeriodWithinMinutesOfShiftStartExcludingPeriod`: the first break (by index) not
/// excluded that starts more than `prior_limit` and up to `limit` hours after the shift started,
/// else the first not excluded that starts after the limit and lies inside the shift.
fn find_break_period(
    breaks: &[DateTimeRange],
    shift_start: LocalDateTime,
    shift_end: Option<LocalDateTime>,
    prior_limit: f64,
    limit: f64,
    exclude: Option<usize>,
) -> Option<usize> {
    let hours = |b: &DateTimeRange| duration_in_fractional_hours(shift_start, b.start());
    let candidates = || {
        breaks
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != exclude)
    };
    candidates()
        .find(|(_, b)| hours(b) > prior_limit && hours(b) <= limit)
        .or_else(|| {
            candidates().find(|(_, b)| {
                let inside = match shift_end {
                    None => b.start() > shift_start,
                    Some(end) => b.start() > shift_start && b.end() < end,
                };
                hours(b) > limit && inside
            })
        })
        .map(|(i, _)| i)
}

/// A reconstructed shift: Java's temporary `EmployeeShift`.
struct TempShift {
    shift: EmployeeShift,
    /// Per punch, the object it stands for (the same punch added twice shares a name).
    identity: Vec<usize>,
    hours: f64,
}

impl<
    R: RawPunchLogPort + Clone,
    A: LaborStructurePort,
    D: PropertyDataPort + DefaultShiftCategoryPort,
    L: PostPunchResponseLogPort,
> MissingBreakPostPunchRule<R, A, D, L>
{
    /// Build the rule over the ports it reads.
    pub fn new(raw_punch_logs: R, labor_structures: A, property_data: D, response_logs: L) -> Self {
        Self {
            handler: PostPunchResponseHandler::new(
                MissingBreakResponseHandlerSpec,
                raw_punch_logs.clone(),
            ),
            raw_punch_logs,
            labor_structures,
            property_data,
            response_logs,
        }
    }

    fn responses() -> Vec<PostPunchResponseDto> {
        RESPONSES
            .iter()
            .map(|r| PostPunchResponseDto::from_response(*r))
            .collect()
    }

    fn max_shift_ta(&self, property_id: PropertyId) -> f64 {
        self.property_data
            .value_as_double(property_id, PropertyDataKey::MaxShiftTa)
            .unwrap_or(DEFAULT_MAX_SHIFT_TA)
    }

    /// `getAssignment`: the job of the latest raw IN, else the home job that day.
    fn labor_structure_from_raw_or_home(
        &self,
        employee: &Employee,
        punch_log: &PunchLog,
        earliest: LocalDateTime,
    ) -> Option<LaborStructure> {
        let raw_in = self.raw_punch_logs.latest_of_type_within(
            employee.property_id(),
            employee.id(),
            PunchType::In,
            earliest,
            punch_log.punch_date_time(),
        );
        match raw_in.and_then(|raw| raw.labor_structure_id()) {
            Some(id) => self.labor_structures.find_by_id(id),
            // Divergence 150: Java dereferences a null home job here.
            None => employee
                .home_employee_job_status(punch_log.punch_date_time().to_local_date())
                .and_then(|home| self.labor_structures.find_by_id(home.job_id().into())),
        }
    }

    // ---- judging a shift ----

    fn requests_for_shift(
        &self,
        shift: &EmployeeShift,
        identity: &[usize],
        punch_log: &PunchLog,
        rule_item: &RuleItem,
        params: &RuleParams,
        shift_hours: f64,
    ) -> Vec<RequestForPostPunchResponse> {
        if shift_hours < params.double_at(MIN_SHIFT_LENGTH_PROP)
            || shift_hours > params.double_at(MAX_HOURS_WORKED_PROP)
        {
            return Vec::new();
        }
        let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);
        // Divergence 150: Java passes a null shift start to a duration calculation.
        let Some(shift_start) = shift.punch_time_of_type(PunchType::In, use_actual) else {
            return Vec::new();
        };
        let shift_end = shift.punch_time_of_type(PunchType::Out, use_actual);
        let min_break = params.double_at(MIN_BREAK_LENGTH);
        let first_limit = params.double_at(FIRST_BREAK_LIMIT);
        let second_limit = params.double_at(SEC_BREAK_LIMIT);

        // (break order, is late, message key) for every request to send, before ordering.
        let mut wanted: Vec<(i64, bool)> = Vec::new();
        if params.bool_at(CHECK_MISSING_BREAKS_PROP) {
            let breaks: Vec<DateTimeRange> = shift
                .breaks_from_shift_with_identity(use_actual, identity)
                .into_iter()
                .filter(|b| b.duration().fractional_hours() >= min_break)
                .collect();
            let first = find_break_period(&breaks, shift_start, shift_end, 0.0, first_limit, None);
            let second = find_break_period(
                &breaks,
                shift_start,
                shift_end,
                first_limit,
                second_limit,
                first,
            );
            let requirements = [
                (
                    1,
                    MissingBreakRequirement::new(
                        params.double_at(FIRST_MIN_SHIFT_LENGTH),
                        first_limit,
                        first.map(|i| breaks[i].clone()),
                    ),
                ),
                (
                    2,
                    MissingBreakRequirement::new(
                        params.double_at(SEC_MIN_SHIFT_LENGTH),
                        second_limit,
                        second.map(|i| breaks[i].clone()),
                    ),
                ),
            ];
            let applicable: Vec<_> = requirements
                .iter()
                .filter(|(_, r)| shift_hours >= r.min_shift_length())
                .collect();
            wanted.extend(
                applicable
                    .iter()
                    .filter(|(_, r)| r.break_is_missing())
                    .map(|(o, _)| (*o, false)),
            );
            wanted.extend(
                applicable
                    .iter()
                    .filter(|(_, r)| r.break_is_not_within_configured_time_limit(shift_start))
                    .map(|(o, _)| (*o, true)),
            );
        } else {
            let breaks = shift.breaks_using(use_actual);
            let first = find_break_period(&breaks, shift_start, shift_end, 0.0, first_limit, None);
            let second = find_break_period(
                &breaks,
                shift_start,
                shift_end,
                first_limit,
                second_limit,
                first,
            );
            let last = find_break_period(
                &breaks,
                shift_start,
                shift_end,
                second_limit,
                HOURS_PER_DAY,
                second,
            );
            let requirements = [
                (
                    1,
                    ShortOrLateBreakRequirement::new(
                        params.double_at(FIRST_MIN_SHIFT_LENGTH),
                        min_break,
                        first_limit,
                        first.map(|i| breaks[i].clone()),
                        second.map(|i| breaks[i].clone()),
                    ),
                ),
                (
                    2,
                    ShortOrLateBreakRequirement::new(
                        params.double_at(SEC_MIN_SHIFT_LENGTH),
                        min_break,
                        second_limit,
                        second.map(|i| breaks[i].clone()),
                        last.map(|i| breaks[i].clone()),
                    ),
                ),
            ];
            let applicable: Vec<_> = requirements
                .iter()
                .filter(|(_, r)| shift_hours >= r.min_shift_length())
                .collect();
            wanted.extend(
                applicable
                    .iter()
                    .filter(|(_, r)| r.break_is_short())
                    .map(|(o, _)| (*o, false)),
            );
            wanted.extend(
                applicable
                    .iter()
                    .filter(|(_, r)| r.break_is_late(shift_start))
                    .map(|(o, _)| (*o, true)),
            );
        }
        wanted.sort_by_key(|(order, _)| *order); // stable: missing/short before late
        wanted
            .into_iter()
            .map(|(order, late)| {
                let key = match (order, late) {
                    (1, false) => FIRST_MISSING_BREAK_MESSAGE,
                    (1, true) => FIRST_LATE_BREAK_MESSAGE_PROP,
                    (_, false) => SECOND_MISSING_BREAK_MESSAGE,
                    (_, true) => SECOND_LATE_BREAK_MESSAGE_PROP,
                };
                RequestForPostPunchResponse::new(
                    punch_log.clone(),
                    rule_item.id(),
                    Self::responses(),
                    params.get(key).unwrap_or("null"),
                )
                .with_extra("inPunch", ExtraDataValue::DateTime(Some(shift_start)))
                .with_extra("minBreakLength", ExtraDataValue::Number(min_break))
                .with_extra("breakOrder", ExtraDataValue::Integer(order))
            })
            .collect()
    }

    // ---- reconstructing a shift from raw punches ----

    #[allow(clippy::too_many_arguments)]
    fn reconstruct(
        &self,
        time_card: &dyn TimeCard,
        employee: &Employee,
        punch_log: &PunchLog,
        job: &LaborStructure,
        earliest: LocalDateTime,
        params: &RuleParams,
    ) -> Option<TempShift> {
        let now = punch_log.punch_date_time();
        let property = job.property_id();
        let any_shift = find_any_matching_shift_for_punch(time_card, punch_log);
        let own: Vec<&EmployeeShiftPunch> = any_shift
            .map(|s| s.punches().iter().collect())
            .unwrap_or_default();
        let own_of = |kind: PunchType, latest: bool| -> Option<(usize, &EmployeeShiftPunch)> {
            let mut matching: Vec<(usize, &EmployeeShiftPunch)> = own
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, p)| p.punch_type() == kind)
                .collect();
            matching.sort_by_key(|(_, p)| p.punch_time());
            if latest {
                matching.pop()
            } else {
                matching.into_iter().next()
            }
        };
        let own_in = own_of(PunchType::In, false);

        let raw_in = self.raw_punch_logs.latest_of_type_within(
            property,
            employee.id(),
            PunchType::In,
            earliest,
            now,
        )?;
        let in_time = raw_in.punch_date_time();
        let raw_first_break = self.raw_punch_logs.first_of_type_within(
            property,
            employee.id(),
            PunchType::Break,
            in_time,
            now,
        );
        let raw_first_back = self.raw_punch_logs.first_of_type_within(
            property,
            employee.id(),
            PunchType::Back,
            in_time,
            now,
        );
        let after_first = raw_first_back
            .as_ref()
            .map_or(earliest, |r| r.punch_date_time());
        let raw_second_break = self.raw_punch_logs.latest_of_type_within(
            property,
            employee.id(),
            PunchType::Break,
            after_first,
            now,
        );
        let raw_second_back = self.raw_punch_logs.latest_of_type_within(
            property,
            employee.id(),
            PunchType::Back,
            after_first,
            now,
        );

        // `addPunchToTempShiftIfPresent`: the employee's own punch if there is one, else the
        // raw punch converted.
        let mut punches: Vec<EmployeeShiftPunch> = Vec::new();
        let mut identity: Vec<usize> = Vec::new();
        let mut add = |own_punch: Option<(usize, &EmployeeShiftPunch)>,
                       raw: &Option<RawPunchLog>| {
            if let Some((index, punch)) = own_punch {
                punches.push(punch.clone());
                identity.push(index);
            } else if let Some(raw) = raw {
                let time = raw.punch_date_time();
                punches.push(
                    EmployeeShiftPunch::new(
                        EmployeeShiftPunchId::new(),
                        raw.punch_type(),
                        PunchSource::Clock,
                        time,
                    )
                    .with_times(Some(time), Some(time), Some(time)),
                );
                // Counted down from the top, so it can't match an own-punch index.
                identity.push(usize::MAX - punches.len());
            }
        };
        add(own_in, &Some(raw_in.clone()));
        add(own_of(PunchType::Break, false), &raw_first_break);
        add(own_of(PunchType::Back, false), &raw_first_back);
        add(own_of(PunchType::Break, true), &raw_second_break);
        add(own_of(PunchType::Back, true), &raw_second_back);

        let min_break = params.double_at(MIN_BREAK_LENGTH);
        let break_hours = |from: &Option<RawPunchLog>, to: &Option<RawPunchLog>| match (from, to) {
            (Some(b), Some(k)) => {
                duration_in_fractional_hours(b.punch_date_time(), k.punch_date_time())
            }
            (None, None) => 0.0,
            _ => min_break,
        };
        let mut hours = duration_in_fractional_hours(in_time, now)
            - break_hours(&raw_first_break, &raw_first_back)
            - break_hours(&raw_second_break, &raw_second_back);
        if hours <= 0.0 {
            hours = params.double_at(MIN_SHIFT_LENGTH_PROP);
        }
        let shift = EmployeeShift::new(
            EmployeeShiftId::new(),
            employee.id(),
            job.id().as_job_id(),
            property,
            now.to_local_date(),
            ShiftType::Actual,
            punches,
            // Java's temporary shift has no category.
            self.property_data.default_shift_category_id(property),
        )
        .with_times(Some(in_time), Some(now));
        Some(TempShift {
            shift,
            identity,
            hours,
        })
    }

    // ---- the BACK attestation ----

    fn attestation_requests(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
        params: &RuleParams,
    ) -> Vec<RequestForPostPunchResponse> {
        let Some(employee) = time_card.employee() else {
            return Vec::new();
        };
        let earliest = punch_log
            .punch_date_time()
            .minus_minutes((self.max_shift_ta(employee.property_id()) * 60.0) as i64);
        let job = punch_log
            .labor_structure_id()
            .and_then(|id| self.labor_structures.find_by_id(id))
            .or_else(|| self.labor_structure_from_raw_or_home(employee, punch_log, earliest));
        let Some(job) = job else {
            return Vec::new();
        };
        let now = punch_log.punch_date_time();
        let in_and_break_missing =
            |first: &dyn Fn(PunchType, LocalDateTime) -> Option<RawPunchLog>| {
                let raw_in = first(PunchType::In, earliest);
                let raw_break = first(
                    PunchType::Break,
                    raw_in.as_ref().map_or(earliest, |r| r.punch_date_time()),
                );
                raw_in.is_none() || raw_break.is_none()
            };
        let accepted = |kind, from| {
            self.raw_punch_logs.first_non_rejected_of_type_within(
                job.property_id(),
                employee.id(),
                kind,
                from,
                now,
            )
        };
        let any = |kind, from| {
            self.raw_punch_logs.first_of_type_within(
                job.property_id(),
                employee.id(),
                kind,
                from,
                now,
            )
        };

        let missing = match find_matching_shift_for_punch(time_card, punch_log) {
            Some(shift) if shift.punches().is_empty() => in_and_break_missing(&accepted),
            Some(shift) => !shift
                .punches()
                .iter()
                .any(|p| p.punch_type() == PunchType::Break),
            None if !params.bool_at(CHECK_FOR_REJECTED_PUNCHES) => in_and_break_missing(&accepted),
            None => in_and_break_missing(&any),
        };
        if !missing {
            return Vec::new();
        }
        // Java passes the property *name* as the message text.
        [FIRST_MISSING_BREAK_MESSAGE, SECOND_MISSING_BREAK_MESSAGE]
            .into_iter()
            .map(|key| {
                RequestForPostPunchResponse::new(
                    punch_log.clone(),
                    rule_item.id(),
                    Self::responses(),
                    key,
                )
            })
            .collect()
    }
}

impl<
    R: RawPunchLogPort + Clone,
    A: LaborStructurePort,
    D: PropertyDataPort + DefaultShiftCategoryPort,
    L: PostPunchResponseLogPort,
> PostPunchRule for MissingBreakPostPunchRule<R, A, D, L>
{
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        let params = rule_item
            .params()
            .fixed(&MissingBreakPostPunchRuleConfig.default_values());
        if punch_log.punch_type() != UFTCPunchType::Out {
            if punch_log.punch_type() == UFTCPunchType::Back
                && params.bool_at(CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE)
            {
                return self.attestation_requests(time_card, punch_log, rule_item, &params);
            }
            return Vec::new();
        }
        let Some(employee) = time_card.employee() else {
            return Vec::new();
        };
        let earliest = punch_log
            .punch_date_time()
            .minus_minutes((self.max_shift_ta(employee.property_id()) * 60.0) as i64);
        let use_actual = params.bool_at(ACTUAL_PUNCH_PROP);

        if let Some(shift) = find_matching_shift_for_punch(time_card, punch_log) {
            let identity: Vec<usize> = (0..shift.punches().len()).collect();
            let hours = shift.net_hours_using(use_actual);
            return self.requests_for_shift(shift, &identity, punch_log, rule_item, &params, hours);
        }
        if !params.bool_at(CHECK_FOR_REJECTED_PUNCHES) {
            return Vec::new();
        }
        let job = punch_log
            .labor_structure_id()
            .and_then(|id| self.labor_structures.find_by_id(id))
            .or_else(|| self.labor_structure_from_raw_or_home(employee, punch_log, earliest));
        let Some(job) = job else {
            return Vec::new();
        };
        match self.reconstruct(time_card, employee, punch_log, &job, earliest, &params) {
            Some(temp) => self.requests_for_shift(
                &temp.shift,
                &temp.identity,
                punch_log,
                rule_item,
                &params,
                temp.hours,
            ),
            None => Vec::new(),
        }
    }

    fn handle_response(
        &self,
        time_card: &dyn TimeCard,
        request: &RequestForPostPunchResponse,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        let params = rule_item.params();
        if params.bool_at(CHECK_FOR_ONLY_ONE_EARNING) {
            let day = request.punch_log().punch_date_time().to_local_date();
            let log = time_card.employee().and_then(|e| {
                self.response_logs.post_punch_response_log_for_date(
                    e.id(),
                    request.rule_item_id(),
                    day,
                )
            });
            if let Some(log) = log {
                let response = PostPunchResponse::from_code(&log.response().to_uppercase())
                    .ok_or_else(|| PostPunchError::UnknownResponse(log.response().to_string()))?;
                if GENERATE_EARNING.contains(&response)
                    && time_card.earnings().iter().any(|e| {
                        e.earning_date() == day
                            && Some(e.earning_type_id()) == params.id_at(EARNING)
                    })
                {
                    return Ok(None);
                }
            }
        }
        self.handler
            .handle_response(time_card, request, rule_item, rule_set_name)
    }

    /// Two items, **both carrying the first missing-break message** (a copy-paste in
    /// Java), whatever the punch type.
    fn offline_post_punch_rule_items(
        &self,
        rule_item: &RuleItem,
        punch_type: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>> {
        let message = rule_item
            .params()
            .get(FIRST_MISSING_BREAK_MESSAGE)
            .unwrap_or_default();
        let item = || {
            OfflinePostPunchRuleItem::new(
                rule_item.id(),
                punch_type.code(),
                message,
                responses_json(&Self::responses()),
            )
        };
        Some(vec![item(), item()])
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeEarningId, EmployeeId, JobId, LaborStructureId, RuleItemId, RuleSetId, ShiftCategoryId};
    use super::super::config::{
        CHECK_FOR_ONLY_ONE_EARNING as ONLY_ONE, FIRST_LATE_BREAK_MESSAGE_PROP as FIRST_LATE,
        SECOND_LATE_BREAK_MESSAGE_PROP as SECOND_LATE,
    };
    use super::*;
    use crate::common::enums::earning_source::EarningSource;
    use crate::common::enums::punch_source::PunchSource;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::employee_earning::EmployeeEarning;
    use crate::entity::employee_shift_punch::EmployeeShiftPunch;
    use crate::entity::post_punch_response_log::PostPunchResponseLog;
    use crate::entity::time_card::TimeCardData;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;
    use std::collections::HashMap;

    const JOB: JobId = JobId::from_u128(12);
    const PROPERTY: PropertyId = PropertyId::from_u128(1);

    // ---- ports ----
    #[derive(Clone, Default)]
    struct Raw {
        latest: HashMap<PunchType, RawPunchLog>,
        first: HashMap<PunchType, RawPunchLog>,
        first_accepted: HashMap<PunchType, RawPunchLog>,
        rejected_in: Option<RawPunchLog>,
    }
    impl RawPunchLogPort for Raw {
        fn latest_rejected_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            kind: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            (kind == PunchType::In)
                .then(|| self.rejected_in.clone())
                .flatten()
        }
        fn latest_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            kind: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            self.latest.get(&kind).cloned()
        }
        fn first_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            kind: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            self.first.get(&kind).cloned()
        }
        fn first_non_rejected_of_type_within(
            &self,
            _: PropertyId,
            _: EmployeeId,
            kind: PunchType,
            _: LocalDateTime,
            _: LocalDateTime,
        ) -> Option<RawPunchLog> {
            self.first_accepted.get(&kind).cloned()
        }
    }
    struct Jobs;
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            // The Groovy's mock answers its one job whatever id (0 included) is asked for.
            let _ = id;
            Some(LaborStructure::new(JOB.into(), PROPERTY, "job", "J", None))
        }
    }
    struct Data;
    impl DefaultShiftCategoryPort for Data {
        fn default_shift_category_id(&self, _: PropertyId) -> ShiftCategoryId {
            ShiftCategoryId::from_u128(999_999)
        }
    }
    impl PropertyDataPort for Data {
        fn value(&self, _: PropertyId, _: PropertyDataKey) -> Option<String> {
            None
        }
        fn value_as_double(&self, _: PropertyId, _: PropertyDataKey) -> Option<f64> {
            Some(15.0)
        }
        fn value_as_boolean(&self, _: PropertyId, _: PropertyDataKey) -> Option<bool> {
            Some(false)
        }
    }
    struct Logs(Option<&'static str>);
    impl PostPunchResponseLogPort for Logs {
        fn post_punch_response_log_for_date(
            &self,
            _: EmployeeId,
            _: RuleItemId,
            _: LocalDate,
        ) -> Option<PostPunchResponseLog> {
            self.0.map(PostPunchResponseLog::new)
        }
    }
    type Rule = MissingBreakPostPunchRule<Raw, Jobs, Data, Logs>;
    fn rule_with(raw: Raw, logs: Option<&'static str>) -> Rule {
        MissingBreakPostPunchRule::new(raw, Jobs, Data, Logs(logs))
    }
    fn rule(raw: Raw) -> Rule {
        rule_with(raw, Some("No"))
    }

    // ---- fixtures ----
    fn at(d: i32, h: i32, m: i32) -> LocalDateTime {
        LocalDateTime::of(2017, 1, d, h, m, 0)
    }
    fn t(h: i32, m: i32) -> LocalDateTime {
        at(1, h, m)
    }
    fn p(id: EmployeeShiftPunchId, kind: PunchType, time: LocalDateTime) -> EmployeeShiftPunch {
        EmployeeShiftPunch::new(id, kind, PunchSource::Clock, time)
    }
    fn shift(punches: Vec<EmployeeShiftPunch>, date: LocalDateTime, net: f64) -> EmployeeShift {
        EmployeeShift::test(EmployeeShiftId::from_u128(1), EmployeeId::from_u128(1), JOB, date.to_local_date(), ShiftType::Actual, punches)
            .with_net_hours(net)
    }
    fn employee() -> Employee {
        Employee::test(EmployeeId::from_u128(1), PROPERTY, "Pat", vec![])
    }
    fn card(shifts: Vec<EmployeeShift>) -> TimeCardData {
        TimeCardData::new()
            .with_employee(employee())
            .with_shifts(shifts)
    }
    fn log(kind: UFTCPunchType, time: LocalDateTime) -> PunchLog {
        PunchLog::new(time, kind).with_labor_structure_id(JOB.into())
    }
    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut params = RuleParams::new();
        for (k, v) in extra {
            params.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(47), RuleSetId::from_u128(1), "mb", RuleClass::MissingBreakPpr, params)
    }
    fn messages(r: &[RequestForPostPunchResponse]) -> Vec<String> {
        r.iter().map(|q| q.message().to_string()).collect()
    }
    /// IN 02:00, BREAK 07:00, BACK 07:30, OUT 14:30.
    fn one_break_shift() -> EmployeeShift {
        shift(
            vec![
                p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(2, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(7, 0)),
                p(EmployeeShiftPunchId::from_u128(3), PunchType::Back, t(7, 30)),
                p(EmployeeShiftPunchId::from_u128(4), PunchType::Out, t(14, 30)),
            ],
            t(14, 30),
            12.0,
        )
    }

    // ---- java_parity_tests: MissingBreakPostPunchRuleImplTest.groovy ----

    #[test]
    fn a_punch_other_than_out_or_back_returns_empty() {
        for kind in UFTCPunchType::VALUES
            .iter()
            .filter(|k| !matches!(k, UFTCPunchType::Out | UFTCPunchType::Back))
        {
            let r = rule(Raw::default()).run_post_punch(
                &card(vec![]),
                &log(*kind, t(12, 0)),
                &item(&[]),
            );
            assert!(r.is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn no_matching_shift_and_no_rejected_check_returns_empty() {
        let params = [
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![]),
            &log(UFTCPunchType::Out, t(12, 0)),
            &item(&params),
        );
        assert!(r.is_empty());
    }

    #[test]
    fn rejected_punches_are_used_to_fill_the_shift_and_return_responses() {
        let now = t(14, 0);
        let mut raw = Raw::default();
        raw.latest.insert(
            PunchType::In,
            RawPunchLog::new(now.minus_hours(11), PunchType::In, None),
        );
        let params = [
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
            (MIN_BREAK_LENGTH, "0.25"),
            (FIRST_MISSING_BREAK_MESSAGE, "firstMissingBreakMessage"),
            (SECOND_MISSING_BREAK_MESSAGE, "secondMissingBreakMessage"),
            (FIRST_LATE, "firstLateBreakMessage"),
            (SECOND_LATE, "secondLateBreakMessage"),
        ];
        let punch = log(UFTCPunchType::Out, now);
        let r = rule(raw).run_post_punch(&card(vec![]), &punch, &item(&params));
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].punch_log(), &punch);
        assert_eq!((r[0].rule_item_id(), r[0].responses().len()), (RuleItemId::from_u128(47), 2));
        assert_eq!(r[0].message(), "firstMissingBreakMessage");
        assert_eq!(
            r[0].extra_data()["minBreakLength"],
            ExtraDataValue::Number(0.25)
        );
    }

    #[test]
    fn a_matching_shift_shorter_than_the_min_shift_length_returns_empty() {
        let punch_time = t(10, 30);
        let matching = shift(vec![p(EmployeeShiftPunchId::from_u128(1), PunchType::Out, punch_time)], punch_time, 6.0);
        let params = [
            (MIN_SHIFT_LENGTH_PROP, "8.0"),
            (ACTUAL_PUNCH_PROP, "false"),
            (MAX_HOURS_WORKED_PROP, "24.0"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![matching]),
            &log(UFTCPunchType::Out, punch_time),
            &item(&params),
        );
        assert!(r.is_empty());
    }

    #[test]
    fn a_matching_shift_longer_than_the_max_hours_worked_returns_empty() {
        let punch_time = t(10, 30);
        let matching = shift(vec![p(EmployeeShiftPunchId::from_u128(1), PunchType::Out, punch_time)], punch_time, 6.0);
        let params = [
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (ACTUAL_PUNCH_PROP, "false"),
            (MAX_HOURS_WORKED_PROP, "5.0"),
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![matching]),
            &log(UFTCPunchType::Out, punch_time),
            &item(&params),
        );
        assert!(r.is_empty());
    }

    #[test]
    fn rejected_punches_without_a_raw_in_return_empty() {
        let params = [
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (ACTUAL_PUNCH_PROP, "false"),
            (MAX_HOURS_WORKED_PROP, "5.0"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![]),
            &log(UFTCPunchType::Out, t(10, 30)),
            &item(&params),
        );
        assert!(r.is_empty());
    }

    #[test]
    fn both_breaks_taken_within_the_limit_and_long_enough_return_empty() {
        for check_missing in ["true", "false"] {
            let matching = shift(
                vec![
                    p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(2, 0)),
                    p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(7, 0)),
                    p(EmployeeShiftPunchId::from_u128(3), PunchType::Back, t(7, 30)),
                    p(EmployeeShiftPunchId::from_u128(4), PunchType::Break, t(12, 0)),
                    p(EmployeeShiftPunchId::from_u128(5), PunchType::Back, t(12, 30)),
                    p(EmployeeShiftPunchId::from_u128(6), PunchType::Out, t(14, 30)),
                ],
                t(14, 30),
                12.0,
            );
            let params = [
                (MIN_SHIFT_LENGTH_PROP, "8.0"),
                (ACTUAL_PUNCH_PROP, "false"),
                (CHECK_MISSING_BREAKS_PROP, check_missing),
                (MAX_HOURS_WORKED_PROP, "24.0"),
            ];
            let r = rule(Raw::default()).run_post_punch(
                &card(vec![matching]),
                &log(UFTCPunchType::Out, t(14, 30)),
                &item(&params),
            );
            assert!(r.is_empty(), "checkMissingBreaks={check_missing}");
        }
    }

    #[test]
    fn a_request_is_returned_for_each_missing_break() {
        let params = [
            (MIN_SHIFT_LENGTH_PROP, "8.0"),
            (MIN_BREAK_LENGTH, "0.5"),
            (FIRST_MISSING_BREAK_MESSAGE, "firstMissingBreakMessage"),
            (SECOND_MISSING_BREAK_MESSAGE, "secondMissingBreakMessage"),
            (ACTUAL_PUNCH_PROP, "false"),
            (MAX_HOURS_WORKED_PROP, "24.0"),
        ];
        let punch = log(UFTCPunchType::Out, t(14, 30));
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![one_break_shift()]),
            &punch,
            &item(&params),
        );
        assert_eq!(r.len(), 1);
        assert_eq!(
            (
                r[0].punch_log(),
                r[0].rule_item_id(),
                r[0].responses().len()
            ),
            (&punch, RuleItemId::from_u128(47), 2)
        );
        assert_eq!(r[0].message(), "secondMissingBreakMessage");
        assert_eq!(
            r[0].extra_data()["inPunch"],
            ExtraDataValue::DateTime(Some(t(2, 0)))
        );
        assert_eq!(
            r[0].extra_data()["minBreakLength"],
            ExtraDataValue::Number(0.5)
        );
        assert_eq!(r[0].extra_data()["breakOrder"], ExtraDataValue::Integer(2));
    }

    #[test]
    fn with_missing_breaks_off_and_no_breaks_taken_no_requests_are_returned() {
        let matching = shift(
            vec![
                p(EmployeeShiftPunchId::from_u128(1), PunchType::In, at(1, 9, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Out, at(1, 21, 0)),
            ],
            at(1, 21, 0),
            12.0,
        );
        let params = [
            (MIN_BREAK_LENGTH, "0.5"),
            (FIRST_MISSING_BREAK_MESSAGE, "firstMissingBreakMessage"),
            (SECOND_MISSING_BREAK_MESSAGE, "secondMissingBreakMessage"),
            (ACTUAL_PUNCH_PROP, "false"),
            (CHECK_MISSING_BREAKS_PROP, "false"),
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![matching]),
            &log(UFTCPunchType::Out, at(1, 21, 0)),
            &item(&params),
        );
        assert!(r.is_empty());
    }

    #[test]
    fn short_or_late_breaks_return_requests_when_missing_breaks_are_not_checked() {
        let matching = shift(
            vec![
                p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(2, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(4, 0)),
                p(EmployeeShiftPunchId::from_u128(3), PunchType::Back, t(4, 15)),
                p(EmployeeShiftPunchId::from_u128(4), PunchType::Break, t(13, 0)),
                p(EmployeeShiftPunchId::from_u128(5), PunchType::Back, t(13, 30)),
                p(EmployeeShiftPunchId::from_u128(6), PunchType::Out, t(14, 30)),
            ],
            t(14, 30),
            12.0,
        );
        let params = [
            (MIN_BREAK_LENGTH, "0.5"),
            (FIRST_MISSING_BREAK_MESSAGE, "firstMissingBreakMessage"),
            (SECOND_MISSING_BREAK_MESSAGE, "secondMissingBreakMessage"),
            (ACTUAL_PUNCH_PROP, "false"),
            (CHECK_MISSING_BREAKS_PROP, "false"),
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (FIRST_LATE, "firstLateBreakMessage"),
            (SECOND_LATE, "secondLateBreakMessage"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![matching]),
            &log(UFTCPunchType::Out, t(14, 30)),
            &item(&params),
        );
        // The first break is short; the second starts 11 hours in, after its 10 hour limit.
        assert_eq!(
            messages(&r),
            vec!["firstMissingBreakMessage", "secondLateBreakMessage"]
        );
    }

    #[test]
    fn late_breaks_return_requests_when_missing_breaks_are_checked() {
        let matching = shift(
            vec![
                p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(1, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(4, 10)),
                p(EmployeeShiftPunchId::from_u128(3), PunchType::Back, t(4, 20)),
                p(EmployeeShiftPunchId::from_u128(4), PunchType::Break, t(11, 30)),
                p(EmployeeShiftPunchId::from_u128(5), PunchType::Back, t(12, 0)),
                p(EmployeeShiftPunchId::from_u128(6), PunchType::Out, t(13, 30)),
            ],
            t(13, 30),
            12.0,
        );
        let params = [
            (MIN_BREAK_LENGTH, "0.01"),
            (FIRST_MISSING_BREAK_MESSAGE, "firstMissingBreakMessage"),
            (SECOND_MISSING_BREAK_MESSAGE, "secondMissingBreakMessage"),
            (ACTUAL_PUNCH_PROP, "false"),
            (CHECK_MISSING_BREAKS_PROP, "true"),
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3"),
            (FIRST_LATE, "firstLateBreakMessage"),
            (SECOND_LATE, "secondLateBreakMessage"),
            (FIRST_BREAK_LIMIT, "3"),
            (SEC_BREAK_LIMIT, "6"),
            (FIRST_MIN_SHIFT_LENGTH, "3"),
            (SEC_MIN_SHIFT_LENGTH, "6"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![matching]),
            &log(UFTCPunchType::Out, t(13, 30)),
            &item(&params),
        );
        assert_eq!(
            messages(&r),
            vec!["firstLateBreakMessage", "secondLateBreakMessage"]
        );
        assert_eq!(r[1].extra_data()["breakOrder"], ExtraDataValue::Integer(2));
    }

    fn no_op_request() -> RequestForPostPunchResponse {
        RequestForPostPunchResponse::new(log(UFTCPunchType::Out, t(14, 0)), RuleItemId::from_u128(47), vec![], "")
            .with_selected_response(PostPunchResponseDto::from_response(PostPunchResponse::No))
    }
    fn earning_card(earnings: Vec<EmployeeEarning>) -> TimeCardData {
        card(vec![]).with_earnings(earnings)
    }
    fn earning_item(only_one: &str) -> RuleItem {
        item(&[
            (ONLY_ONE, only_one),
            (EARNING, "00000000-0000-0000-0000-00000000000f"),
            (EARNING_HOURS_PROP, "1"),
        ])
    }
    fn earning_of_type(type_id: EarningTypeId) -> EmployeeEarning {
        EmployeeEarning::new(
            EmployeeEarningId::from_u128(0),
            EmployeeId::from_u128(1),
            JOB,
            type_id,
            t(14, 0).to_local_date(),
            1.0,
            1.0,
            EarningSource::Manual,
        )
    }

    #[test]
    fn handle_response_delegates_to_the_response_handler() {
        let r = rule(Raw::default()).handle_response(
            &earning_card(vec![earning_of_type(EarningTypeId::from_u128(15))]),
            &no_op_request(),
            &earning_item("false"),
            "RS",
        );
        assert!(
            r.unwrap().is_some(),
            "with the flag off an existing earning does not block it"
        );
    }

    #[test]
    fn another_earning_is_created_when_only_one_per_day_is_set_and_none_exists() {
        let r = rule(Raw::default()).handle_response(
            &earning_card(vec![]),
            &no_op_request(),
            &earning_item("true"),
            "RS",
        );
        assert!(r.unwrap().is_some());
    }

    #[test]
    fn no_other_earning_is_created_when_only_one_per_day_is_set_and_one_exists() {
        let r = rule(Raw::default()).handle_response(
            &earning_card(vec![earning_of_type(EarningTypeId::from_u128(15))]),
            &no_op_request(),
            &earning_item("true"),
            "RS",
        );
        assert_eq!(r, Ok(None));
    }

    #[test]
    fn shift_length_that_cannot_be_determined_returns_no_attestations() {
        // A raw BREAK but no raw IN: the shift cannot be reconstructed.
        let mut raw = Raw::default();
        raw.latest.insert(
            PunchType::Break,
            RawPunchLog::new(t(3, 0), PunchType::Break, None),
        );
        let params = [
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
            (MIN_BREAK_LENGTH, "0.25"),
        ];
        let r = rule(raw).run_post_punch(
            &card(vec![]),
            &PunchLog::new(t(14, 0), UFTCPunchType::Out),
            &item(&params),
        );
        assert!(r.is_empty());
    }

    fn attestation_params() -> Vec<(&'static str, &'static str)> {
        vec![
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "4.99"),
            (FIRST_BREAK_LIMIT, "4.99"),
            (SEC_BREAK_LIMIT, "9.99"),
            (SEC_MIN_SHIFT_LENGTH, "9.99"),
            (ONLY_ONE, "true"),
            (CHECK_FOR_REJECTED_PUNCHES, "true"),
            (MIN_BREAK_LENGTH, "0.25"),
            (FIRST_MISSING_BREAK_MESSAGE, "firstMissingBreakMessage"),
            (SECOND_MISSING_BREAK_MESSAGE, "secondMissingBreakMessage"),
            (FIRST_LATE, "firstLateBreakMessage"),
            (SECOND_LATE, "secondLateBreakMessage"),
        ]
    }

    #[test]
    fn a_matching_shift_is_judged_directly_even_when_rejected_punches_are_on() {
        let mut raw = Raw::default();
        raw.latest.insert(
            PunchType::Break,
            RawPunchLog::new(t(2, 0), PunchType::Break, None),
        );
        raw.latest.insert(
            PunchType::In,
            RawPunchLog::new(t(2, 0), PunchType::In, None),
        );
        let r = rule(raw).run_post_punch(
            &card(vec![one_break_shift()]),
            &log(UFTCPunchType::Out, t(14, 30)),
            &item(&attestation_params()),
        );
        assert_eq!(
            messages(&r),
            vec!["firstLateBreakMessage", "secondMissingBreakMessage"]
        );
    }

    #[test]
    fn with_no_shift_rawpunches_complete_a_shift_longer_than_six_hours() {
        let mut raw = Raw::default();
        raw.latest.insert(
            PunchType::Break,
            RawPunchLog::new(t(2, 0), PunchType::Break, None),
        );
        raw.latest.insert(
            PunchType::In,
            RawPunchLog::new(t(2, 0), PunchType::In, None),
        );
        let r = rule(raw).run_post_punch(
            &card(vec![]),
            &log(UFTCPunchType::Out, t(14, 30)),
            &item(&attestation_params()),
        );
        assert_eq!(
            messages(&r),
            vec!["firstMissingBreakMessage", "secondMissingBreakMessage"]
        );
    }

    #[test]
    fn back_with_no_shift_and_the_attestation_off_returns_empty() {
        let params = [
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![]),
            &log(UFTCPunchType::Back, t(12, 0)),
            &item(&params),
        );
        assert!(r.is_empty());
    }

    fn attestation_item() -> RuleItem {
        item(&[
            (MAX_HOURS_WORKED_PROP, "24.0"),
            (MIN_SHIFT_LENGTH_PROP, "3.0"),
            (CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE, "true"),
            (FIRST_MISSING_BREAK_MESSAGE, "firstMissingBreakMessage"),
            (SECOND_MISSING_BREAK_MESSAGE, "secondMissingBreakMessage"),
        ])
    }

    #[test]
    fn back_with_no_shift_and_no_accepted_in_or_break_sends_two_attestations() {
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![]),
            &log(UFTCPunchType::Back, t(12, 0)),
            &attestation_item(),
        );
        assert_eq!(
            messages(&r),
            vec!["firstMissingBreakMessage", "secondMissingBreakMessage"]
        );
    }

    #[test]
    fn back_with_a_shift_that_has_in_and_break_punches_sends_nothing() {
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![one_break_shift()]),
            &log(UFTCPunchType::Back, t(7, 30)),
            &attestation_item(),
        );
        assert!(r.is_empty());
    }

    #[test]
    fn back_with_a_shift_that_has_only_an_in_sends_two_attestations() {
        let only_in = shift(vec![p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(2, 0))], t(14, 30), 12.0);
        // The matched shift needs a BACK at the punch time to match; add one without a BREAK.
        let only_in =
            EmployeeShift::test(EmployeeShiftId::from_u128(1), EmployeeId::from_u128(1), JOB, t(14, 30).to_local_date(), ShiftType::Actual, {
                let mut v = only_in.punches().to_vec();
                v.push(p(EmployeeShiftPunchId::from_u128(2), PunchType::Back, t(7, 30)));
                v
            });
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![only_in]),
            &log(UFTCPunchType::Back, t(7, 30)),
            &attestation_item(),
        );
        assert_eq!(
            messages(&r),
            vec!["firstMissingBreakMessage", "secondMissingBreakMessage"]
        );
    }

    // ---- java_parity_tests: MissingBreakRequirementTest.groovy / ShortOrLateBreakRequirementTest.groovy ----

    #[test]
    fn break_is_missing_or_not_within_the_configured_time_limit() {
        let shift_start = at(1, 10, 0);
        let range = |a: LocalDateTime, b: LocalDateTime| Some(DateTimeRange::of(a, b));
        for (period, expected) in [
            (None, true),
            (range(at(1, 15, 1), at(1, 15, 31)), true),
            (range(at(1, 15, 0), at(1, 15, 30)), false),
        ] {
            assert_eq!(
                MissingBreakRequirement::new(10.0, 5.0, period)
                    .break_is_missing_or_not_within_configured_time_limit(shift_start),
                expected
            );
        }
    }

    #[test]
    fn break_is_short_or_late() {
        let shift_start = LocalDateTime::of(2021, 1, 1, 9, 0, 0);
        let r = |h1: i32, m1: i32, h2: i32, m2: i32| {
            Some(DateTimeRange::of(
                LocalDateTime::of(2021, 1, 1, h1, m1, 0),
                LocalDateTime::of(2021, 1, 1, h2, m2, 0),
            ))
        };
        for (min_break, current, next, limit, expected) in [
            (0.5, r(10, 0, 10, 15), None, 5.0, true),
            (0.5, None, r(19, 0, 19, 15), 5.0, true),
            (0.5, r(10, 0, 10, 30), None, 5.0, false),
            (0.5, r(18, 0, 18, 30), None, 10.0, false),
            (0.5, r(18, 0, 18, 15), None, 10.0, true),
            (0.5, r(21, 0, 21, 15), None, 24.0, true),
            (0.5, r(21, 0, 21, 30), None, 24.0, false),
            (0.0, r(10, 0, 10, 15), None, 5.0, false),
            (0.0, r(10, 0, 10, 15), None, 10.0, false),
            (0.0, r(19, 0, 19, 30), None, 24.0, false),
            (0.5, r(19, 0, 19, 15), None, 24.0, true),
            (0.5, r(19, 0, 19, 30), None, 24.0, false),
        ] {
            let req = ShortOrLateBreakRequirement::new(8.0, min_break, limit, current, next);
            assert_eq!(
                req.break_is_short_or_late(shift_start),
                expected,
                "{min_break} {limit}"
            );
        }
    }

    // ---- java_parity_tests: MissingBreakPostPunchRuleResponseHandlerTest.groovy ----

    #[test]
    fn the_handler_spec_supplies_the_expected_getters() {
        let spec = MissingBreakResponseHandlerSpec;
        assert_eq!(spec.rule_config().rule_class(), RuleClass::MissingBreakPpr);
        assert_eq!(
            spec.responses_that_generate_earnings(),
            &[PostPunchResponse::No]
        );
        assert_eq!(
            (spec.earning_prop(), spec.earning_hours_prop()),
            (Some(EARNING), Some(EARNING_HOURS_PROP))
        );
        assert_eq!(
            spec.check_for_rejected_punches_prop(),
            Some(CHECK_FOR_REJECTED_PUNCHES)
        );
        assert_eq!(spec.max_hours_worked_prop(), Some(MAX_HOURS_WORKED_PROP));
    }

    // ---- behaviour from the Java ----

    #[test]
    fn requirement_edges() {
        let start = t(0, 0);
        let b = |h: i32| Some(DateTimeRange::of(t(h, 0), t(h, 30)));
        // "Not within the limit" is strictly after it; missing is not "late".
        assert!(
            !MissingBreakRequirement::new(1.0, 5.0, b(5))
                .break_is_not_within_configured_time_limit(start)
        );
        assert!(
            MissingBreakRequirement::new(1.0, 5.0, b(6))
                .break_is_not_within_configured_time_limit(start)
        );
        assert!(
            !MissingBreakRequirement::new(1.0, 5.0, None)
                .break_is_not_within_configured_time_limit(start)
        );
        // ShortOrLate: late means after the limit, or absent while the next break exists.
        let late = ShortOrLateBreakRequirement::new(1.0, 0.5, 5.0, b(6), None);
        assert!(late.break_is_late(start) && !late.break_is_short());
        let none_next = ShortOrLateBreakRequirement::new(1.0, 0.5, 5.0, None, b(20));
        assert!(none_next.break_is_late(start) && !none_next.break_is_short());
        assert!(!ShortOrLateBreakRequirement::new(1.0, 0.5, 5.0, None, None).break_is_late(start));
    }

    #[test]
    fn a_break_must_be_a_break_immediately_followed_by_a_back() {
        // BREAK, OUT-less pair: the BREAK is followed by an IN, so it is not a break.
        let odd = shift(
            vec![
                p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(2, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(7, 0)),
                p(EmployeeShiftPunchId::from_u128(3), PunchType::In, t(7, 30)),
                p(EmployeeShiftPunchId::from_u128(4), PunchType::Out, t(14, 30)),
            ],
            t(14, 30),
            12.0,
        );
        assert!(odd.breaks_from_shift(false).is_empty());
        assert_eq!(one_break_shift().breaks_from_shift(false).len(), 1);
        // The same punch held twice pairs the second copy with what follows the *first*.
        let twice = shift(
            vec![
                p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(2, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(7, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(7, 0)),
                p(EmployeeShiftPunchId::from_u128(3), PunchType::Back, t(7, 30)),
                p(EmployeeShiftPunchId::from_u128(3), PunchType::Back, t(7, 30)),
            ],
            t(14, 30),
            12.0,
        );
        assert!(
            twice
                .breaks_from_shift_with_identity(false, &[0, 1, 1, 2, 2])
                .is_empty(),
            "both BREAKs read the first copy's neighbour, another BREAK"
        );
        assert_eq!(
            twice.breaks_from_shift(false).len(),
            1,
            "with distinct punches the BREAK directly before a BACK pairs"
        );
    }

    #[test]
    fn the_attestation_message_is_the_parameter_name_not_its_value() {
        let params = [
            (CHECK_FOR_IN_BREAK_FOR_BACK_MESSAGE, "true"),
            (FIRST_MISSING_BREAK_MESSAGE, "Take your break!"),
            (SECOND_MISSING_BREAK_MESSAGE, "Take your second break!"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![]),
            &log(UFTCPunchType::Back, t(12, 0)),
            &item(&params),
        );
        assert_eq!(
            messages(&r),
            vec!["firstMissingBreakMessage", "secondMissingBreakMessage"]
        );
    }

    #[test]
    fn offline_items_are_two_copies_of_the_first_missing_break_message() {
        let items = rule(Raw::default())
            .offline_post_punch_rule_items(
                &item(&[
                    (FIRST_MISSING_BREAK_MESSAGE, "first"),
                    (SECOND_MISSING_BREAK_MESSAGE, "second"),
                ]),
                UFTCPunchType::Back,
            )
            .unwrap();
        assert_eq!(items.len(), 2);
        assert!(
            items.iter().all(|i| i.message() == "first"
                && i.punch_type() == "BACK"
                && i.rule_item_id() == RuleItemId::from_u128(47))
        );
    }

    #[test]
    fn the_second_breaks_search_skips_the_first_break_it_already_used() {
        // One break only, at 3h with a 5h first limit: the first requirement finds it, so the second is missing.
        let one = shift(
            vec![
                p(EmployeeShiftPunchId::from_u128(1), PunchType::In, t(2, 0)),
                p(EmployeeShiftPunchId::from_u128(2), PunchType::Break, t(5, 0)),
                p(EmployeeShiftPunchId::from_u128(3), PunchType::Back, t(5, 30)),
                p(EmployeeShiftPunchId::from_u128(4), PunchType::Out, t(14, 30)),
            ],
            t(14, 30),
            12.0,
        );
        let params = [
            (ACTUAL_PUNCH_PROP, "false"),
            (FIRST_MISSING_BREAK_MESSAGE, "m1"),
            (SECOND_MISSING_BREAK_MESSAGE, "m2"),
        ];
        let r = rule(Raw::default()).run_post_punch(
            &card(vec![one]),
            &log(UFTCPunchType::Out, t(14, 30)),
            &item(&params),
        );
        assert_eq!(messages(&r), vec!["m2"]);
    }

    #[test]
    fn a_logged_answer_other_than_no_does_not_block_the_earning() {
        let r = rule_with(Raw::default(), Some("Yes")).handle_response(
            &earning_card(vec![earning_of_type(EarningTypeId::from_u128(15))]),
            &no_op_request(),
            &earning_item("true"),
            "RS",
        );
        assert!(r.unwrap().is_some());
        let r = rule_with(Raw::default(), None).handle_response(
            &earning_card(vec![earning_of_type(EarningTypeId::from_u128(15))]),
            &no_op_request(),
            &earning_item("true"),
            "RS",
        );
        assert!(r.unwrap().is_some(), "no logged answer");
    }
}
