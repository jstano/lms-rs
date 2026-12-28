//! The data the rules reach for, as traits.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/dao/`.
//!
//! Rules do not only compute — 18 of the DAOs in
//! `com.unifocus.watson.server.dao` are reachable from the algorithm packages,
//! across 38 distinct methods. They are good repository traits *by method
//! surface*: small, named, single-purpose finders. Their bodies are not
//! portable — Hibernate `Criteria`, HQL, and in a few places hand-built SQL —
//! so only the surface comes across, and the implementations belong to whatever
//! persistence layer the engine is eventually wired to.
//!
//! # Scope
//!
//! Only the ports whose signatures can be spelled with entities that exist are
//! defined here. The rest arrive with the family that needs them, because a
//! port's method set is only knowable from its call sites — `EmployeeShiftDAO`
//! is 1,497 lines of which exactly four methods are reachable from the rules
//! tree, and guessing the other seventeen ports now would be inventing an API
//! nobody calls.
//!
//! Still to define, with the methods the rules actually call:
//!
//! | DAO | Uses | Methods | Blocked on |
//! |---|---:|---|---|
//! | `AccrualAppliedAuditDAO` | 16 | `applyAmount` | — |
//! | `AccrualTransactionDAO` | 4 | `getTransactionsForEmployeeWithUnappliedHours`, `getLatestTransactionsPriorToPayPeriod` | `AccrualTransaction` |
//! | `HolidayDataDAO` | 9 | `loadHolidayEligibilityHours`, `getWeekStartOfNthPastWorkedWeek`, `getNumberDatesOfHolidayEligibility` | — |
//! | `RawPunchLogDAO` | 10 | four `get*RawPunchLogOfTypeWithinTimeRange` variants | `RawPunchLog` |
//! | `EmployeeScheduleLabelDAO` | 15 | `countEmployeeLabelsMatchingText`, `save` | `EmployeeScheduleLabel` |
//! | `EmployeeSetDAO` | 2 | `findAllForProperty`, `filterEmployees` | `EmployeeSet` |
//! | `EmployeeInOutDAO` | 2 | `isEmployeeOnClock` | — |
//! | `EmployeeTimeOffTypeDAO` | 2 | `findByID` | `EmployeeTimeOffType` |
//! | `SalaryDistDAO` | 2 | `findByID` | `SalaryDist` |
//! | `PostPunchResponseLogDAO` | 3 | `getPostPunchResponseLogForDate` | `PostPunchResponseLog` |
//! | `WatsonUserDAO` | 2 | — | `WatsonUser` |

use ids::{EarningTypeId, EmployeeEarningId, EmployeeId, JobId, LaborStructureId, PropertyId, RuleItemId, SalaryDistId, ShiftCategoryId, UserId};
use crate::common::enums::shift_type::ShiftType;
use crate::entity::accrual_transaction::AccrualTransaction;
use crate::entity::labor_structure::LaborStructure;
use crate::entity::earning_type::EarningType;
use crate::entity::employee_earning::EmployeeEarning;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use date_range_rs::DateRange;
use joda_rs::LocalDate;

/// A configurable per-site setting. `com.unifocus.watson.common.enums.PropertyDataKey`.
///
/// The Java enum is a 312-line catalogue of every setting the product has; only
/// the keys the rules and their runners actually read come across.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropertyDataKey {
    /// The rounding threshold in minutes — a single value, or four
    /// comma-separated values for in, out, break and back.
    PunchRoundingThreshold,
    /// The longest shift time and attendance will accept.
    MaxShiftTa,
    /// The certification a pre-shift screening rule checks for.
    PreScreenSurveyCertificationId,
    /// Whether punch matching should also look for shift errors.
    CheckForShiftErrorsWhileMatching,
    /// Whether to skip the shift-length check.
    BypassShiftLengthCheck,
    /// Whether overtime is validated.
    ValidateOvertime,
    /// Whether availability is validated.
    ValidateAvailability,
    /// Whether daily differential earnings show on empty time cards.
    ShowDailyDifferentialEarningsOnEmptyTimeCards,
}

impl PropertyDataKey {
    /// The stored key name, which is the Java enum constant's own spelling.
    pub fn key(&self) -> &'static str {
        match self {
            Self::PunchRoundingThreshold => "punchRoundingThreshold",
            Self::MaxShiftTa => "maxShiftTA",
            Self::PreScreenSurveyCertificationId => "preScreenSurveyCertificationID",
            Self::CheckForShiftErrorsWhileMatching => "checkForShiftErrorsWhileMatching",
            Self::BypassShiftLengthCheck => "bypassShiftLengthCheck",
            Self::ValidateOvertime => "validateOvertime",
            Self::ValidateAvailability => "validateAvailability",
            Self::ShowDailyDifferentialEarningsOnEmptyTimeCards => {
                "showDailyDifferentialEarningsOnEmptyTimeCards"
            }
        }
    }
}

/// Per-site settings. `PropertyDataDAO`.
///
/// `PropertyDataRoundingRuleImpl` — one of the six punch-rounding rules — reads
/// its threshold from here rather than from its own parameters, which is why
/// the simplest-looking family still needs a port.
pub trait PropertyDataPort {
    /// The raw value for a key, or `None` if unset.
    ///
    /// Java's `getValue(Property, key, default)` takes the whole entity and the
    /// default inline. This takes the id, because that is all the query uses and
    /// because a rule reaching it has navigated
    /// `punch.getEmployeeShift().getJob().getProperty()` — a chain that needs no
    /// lazy loading if only the id is wanted. `Option` replaces the inline
    /// default; every rules call site passes `null` for it anyway.
    fn value(&self, property_id: PropertyId, key: PropertyDataKey) -> Option<String>;

    /// The value as a number. `getValueAsDouble`.
    fn value_as_double(&self, property_id: PropertyId, key: PropertyDataKey) -> Option<f64>;

    /// The value as a flag. `getValueAsBoolean`.
    fn value_as_boolean(&self, property_id: PropertyId, key: PropertyDataKey) -> Option<bool>;
}

/// Earning types by id. `EarningTypeDAO`.
///
/// `findByID` is the single most-called DAO method in the engine — 87 call
/// sites — because rules carry earning type *ids* in their parameters and have
/// to resolve them to price anything.
pub trait EarningTypePort {
    /// `findByID(int)`.
    fn find_by_id(&self, id: EarningTypeId) -> Option<EarningType>;
}

/// Jobs by id. `AssignmentDAO`.
pub trait LaborStructurePort {
    /// `findByID(int)`.
    fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure>;
}

/// Reading and writing earnings. `EmployeeEarningDAO`.
///
/// The rate and earning families exist to produce these, so this is the
/// engine's main write port.
pub trait EmployeeEarningPort {
    /// Persist an earning. `save` / `makePersistent`, which Java uses
    /// interchangeably at these call sites.
    fn save(&mut self, earning: EmployeeEarning);

    /// Persist several. `saveAll`.
    fn save_all(&mut self, earnings: Vec<EmployeeEarning>) {
        for earning in earnings {
            self.save(earning);
        }
    }

    /// Remove an earning. `makeTransient`.
    /// An ID that was never stored is ignored.
    fn remove(&mut self, earning_id: EmployeeEarningId);

    /// Total hours in a period across a set of earning types.
    /// `getEarningHoursForPeriodAndTypes`.
    fn earning_hours_for_period_and_types(
        &self,
        employee_id: EmployeeId,
        period: &DateRange,
        earning_type_ids: &[EarningTypeId],
    ) -> Option<f64>;

    /// An employee's already-banked cost-over-hours rate for a pair of accrual
    /// buckets. `getBankedRateForRule(Integer, Integer, Integer)`.
    ///
    /// `CalculatedAccrualRateRuleImpl`'s last-bucket fallback when its own
    /// `AccrualTransaction` pair for the bucket's `asOfDate` has no matching
    /// cost transaction. Hand-built SQL dividing one earning-type's summed
    /// `dollars` by another's summed `hours`; `None` where Java's
    /// `uniqueResult()` is null (no rows, or an hours sum of zero making the
    /// division undefined).
    fn banked_rate_for_rule(
        &self,
        employee_id: EmployeeId,
        hours_earning_type_id: EarningTypeId,
        cost_earning_type_id: EarningTypeId,
    ) -> Option<f64>;
}

/// A salaried employee's pay for a pay period. `PayRateCalculator.getPeriodSalary`.
///
/// A calculator service rather than a DAO, and only a single scalar is read
/// off it, so it comes across as its own one-method port the way
/// [`MinWagePort`] does. `SalariedMinWageRuleImpl` is the first user; the
/// still-deferred `AnnualSalaryOverHoursRegRateRuleImpl` is the other.
pub trait PeriodSalaryPort {
    /// The salary earned over the pay period that ends on `period_end_date`.
    /// `getPeriodSalary(Employee, LocalDate)`.
    fn period_salary(&self, employee_id: EmployeeId, period_end_date: LocalDate) -> f64;
}

/// Persisting a shift. `EmployeeShiftDAO.save`.
///
/// Its own trait rather than a method on [`EmployeeShiftPort`], which is
/// about reading totals: `SplitToScheduleCorrectionRuleImpl` is the only rule
/// that writes a shift, and a rule that only reads should not need an
/// implementor that can write.
///
/// Takes `&mut` because Hibernate's `save` assigns the new row's id onto the
/// entity it is given.
pub trait EmployeeShiftSavePort {
    /// Persist a new shift, assigning its id.
    fn save(&self, shift: &mut crate::entity::employee_shift::EmployeeShift);
}

/// Shift totals the rules need but do not hold. `EmployeeShiftDAO`.
///
/// The Java DAO is 1,497 lines; these are the methods the rules tree reaches.
pub trait EmployeeShiftPort {
    /// Net actual hours worked in a period. `getNetActualHoursInPeriod`.
    fn net_actual_hours_in_period(&self, employee_id: EmployeeId, period: &DateRange) -> f64;

    /// Is the employee scheduled at this moment, within grace?
    /// `isScheduled(Employee, LocalDateTime, int, int)`.
    fn is_scheduled(
        &self,
        employee_id: EmployeeId,
        date_time: joda_rs::LocalDateTime,
        grace_pre_schedule: i32,
        grace_post_schedule: i32,
    ) -> bool;

    /// Distributed hours over a period that the time card does not reach back
    /// far enough to hold. `getNetAndOTHoursForPeriod`.
    ///
    /// `RollingXWeeksOTHrsRuleImpl` uses it to seed a rolling multi-week
    /// window when the window starts before `getDatasetStartDate()`.
    ///
    /// # It counts by hard-coded bucket id
    ///
    /// The SQL is
    /// `SUM(CASE WHEN hd.HoursDistributionTypeID = 1 THEN OriginalHours ELSE 0 END)`
    /// for net and `= 2 ... hd.hours` for overtime — the `REGULAR_ID` and
    /// `OVERTIME_ID` constants, not the property's configured buckets. The
    /// same rule's in-card path uses `getRegularHoursDistributionTypeIds()`
    /// and counts **every** non-regular bucket as overtime, so the two halves
    /// of one calculation disagree about what a double-time hour is. See the
    /// finding in `PARITY_AUDIT.md`.
    ///
    /// # Its two callers disagree about the third column
    ///
    /// The query also selects a `dtHours` sum — `= 3 ... hd.hours`.
    /// `RollingXWeeksOTHrsRuleImpl` reads `result[0]` and `result[1]` only and
    /// throws it away; `ContractOTHrsRuleImpl` reads all three, adding
    /// `dtHours` to the same running total as `otHours`. So one caller counts
    /// double time as overtime already paid and the other does not, off the
    /// same query. All three columns are carried.
    ///
    /// `None` where Java's `result[0]` is null — an empty row set, which makes
    /// all three `SUM`s null together, so Java's separate per-element checks
    /// collapse into one.
    fn net_and_ot_hours_for_period(
        &self,
        employee_id: EmployeeId,
        period: &DateRange,
        shift_type: ShiftType,
        home_dept_only: bool,
    ) -> Option<NetAndOtHours>;
}

/// The two figures `getNetAndOTHoursForPeriod` yields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetAndOtHours {
    /// Summed `originalHours` of the regular bucket.
    pub net_hours: f64,
    /// Summed `hours` of the overtime bucket.
    pub ot_hours: f64,
    /// Summed `hours` of the double-time bucket — the query's third column.
    ///
    /// `RollingXWeeksOTHrsRuleImpl` selects it and never reads it, which is how
    /// this port first came across; `ContractOTHrsRuleImpl` **does** read it,
    /// adding it to the same running total as the overtime column. So the
    /// column is carried after all, and the two callers disagree about whether
    /// double time counts as overtime already paid.
    pub dt_hours: f64,
}

/// The minimum wage in force for a job on a date.
///
/// **Not a DAO port.** It stands in for `Employee.getMinWage(Assignment, LocalDate)`,
/// which is an entity-graph walk rather than a query:
///
/// ```java
/// double minWage = assignment == null ? 0.0 : assignment.getEffectiveMinWage(effectiveDate);
/// if (minWage == 0.0) {
///    minWage = getProperty().getMinWage();
/// }
/// ```
///
/// `getEffectiveMinWage` picks the latest `AssignmentPayRate` effective on or
/// before the date, falling back up the parent-assignment chain when the job
/// has none of its own; `Property.getMinWage()` reads it off the property's
/// `State`, answering `0.0` when no state is set. Four entities —
/// `AssignmentPayRate`, the labor structure parent chain, `Property`, `State` —
/// none of which any ported rule touches for anything else, to resolve one
/// scalar.
///
/// So it comes across keyed by ids, the way divergence 18 already keyed
/// `PropertyDataPort`: a caller has navigated
/// `employee.getProperty()` and `jobStatus.getJob()` and needs a number off the
/// end of it, not the entities. See divergence 38.
///
/// One caller so far: `WeeklyOTHrsRuleImpl`'s FLSA 7(i) exemption check.
pub trait MinWagePort {
    /// `Employee.getMinWage(Assignment, LocalDate)`.
    ///
    /// `job_id` is `None` where Java passes a null labor structure, which short
    /// circuits to the property's own figure.
    fn min_wage(&self, property_id: PropertyId, job_id: Option<JobId>, effective_date: LocalDate) -> f64;
}

/// The two minimum-wage figures `SplitShiftDifferentialRateRuleImpl` reads that
/// [`MinWagePort`] does not answer: the **job's own** effective minimum wage
/// (`Assignment.getEffectiveMinWage(date)`, from its pay-rate rows) and the
/// minimum wage of the *current* property (`CurrentProperty.getProperty().getMinWage()`
/// — the property the logged-in user is working in, not the employee's).
pub trait JobMinWagePort {
    /// `Assignment.getEffectiveMinWage(LocalDate)`; `0.0` when the job has none.
    fn effective_min_wage(&self, job_id: JobId, date: LocalDate) -> f64;
    /// `CurrentProperty.getProperty().getMinWage()`.
    fn current_property_min_wage(&self) -> f64;
}

/// A property's holiday calendar. `HolidayDAO`.
///
/// Fourteen call sites across the tree; `HolidayDTHrsRuleImpl` is the first
/// ported one and needs only the property-wide finder. `findAllForPeriod`
/// arrives with the holiday families.
pub trait HolidayPort {
    /// Every holiday configured at a property, across all years.
    /// `findAllForProperty(int)`.
    ///
    /// Callers key the result by date, so a property with two holidays on one
    /// date is a configuration this returns and the caller has to decide about
    /// — Java's caller throws.
    fn find_all_for_property(&self, property_id: PropertyId) -> Vec<Holiday>;
}

/// How long a run of worked days was already going before the time card starts.
/// `EmployeeShiftConsecutiveDaysDAO`.
///
/// The two overtime prior-days calculators need to look further back than the
/// time card holds. Both methods count back from an anchor date to the earliest
/// day of the unbroken run that reaches it, and answer how many days that is —
/// zero when the anchor day itself was not worked.
///
/// # The two anchors differ
///
/// `getPriorConsecutiveDayWorked` counts back from
/// `timeCard.getDatasetStartDate()`; `getPriorConsecutiveDaysWorkedIncludingEarnings`
/// counts back from `timeCard.getCalculationStartDate()` — ten days later. Both
/// are cached in the stat map under the *dataset* start date, so the keys do not
/// collide only because the two `CalcDataSetStat` constants differ. Whether the
/// asymmetry is deliberate is not decidable from the source; it is reproduced.
///
/// # What the implementation does
///
/// Both are hand-built SQL windowing over `HoursDistribution` joined to
/// `EmployeeShift`, excluding shifts carrying the has-errors flag and matching
/// shift type to the calculation mode (`ACTUAL` for
/// [`Ta`](crate::common::enums::employee_calculation_mode::EmployeeCalculationMode::Ta),
/// `SCHEDULE` otherwise). The earnings variant unions in `EmployeeEarning` rows
/// of the configured types, and falls back to the shifts-only query when the
/// caller passes no earning type ids.
///
/// # The cache is not ported
///
/// Java wraps each query in
/// `timeCard.getStatMap().computeIfAbsent(key, supplier).intValue()`. The stat
/// map is the cache and nothing else reads either of those two constants, so
/// this is divergence 15's case again — a memo over a pure function. An
/// implementation that wants it can memoize internally.
pub trait EmployeeShiftConsecutiveDaysPort {
    /// Consecutive days worked up to the dataset start date, counting shifts
    /// only. `getPriorConsecutiveDayWorked`.
    fn prior_consecutive_days_worked(&self, time_card: &dyn TimeCard) -> i32;

    /// The same up to the **calculation** start date, also counting days that
    /// carry an earning of one of `earning_type_ids`.
    /// `getPriorConsecutiveDaysWorkedIncludingEarnings`.
    ///
    /// With no earning type ids this is `getPriorConsecutiveDayWorked`, anchor
    /// date included — Java delegates to it outright.
    fn prior_consecutive_days_worked_including_earnings(
        &self,
        time_card: &dyn TimeCard,
        earning_type_ids: &[EarningTypeId],
    ) -> i32;
}

/// A property's current pay period. `PropertyDAO` (reached in Java through
/// `shift.getEmployee().getProperty()`, which the entity graph here does not
/// carry — [`EmployeeShift`](crate::entity::employee_shift::EmployeeShift)
/// only holds the property's id).
///
/// `RegularHoursByWorkWeekRuleImpl` is the only caller so far.
pub trait PropertyPort {
    /// The end date of the property's current pay period.
    /// `Property.getPeriodEndDate()`.
    fn period_end_date(&self, property_id: PropertyId) -> LocalDate;
}

/// An employee's unapplied and prior-period accrual transactions.
/// `AccrualTransactionDAO`.
///
/// Both methods are Hibernate `Criteria` queries with no portable body — see
/// the file-level scope note. `CalculatedAccrualRateRuleImpl` and
/// `PriorBalancesRateRuleImpl` are the only two readers, one method each.
pub trait AccrualTransactionPort {
    /// Every transaction across a set of accrual earning types that still has
    /// unapplied hours, oldest `payPeriodEndDate` first.
    /// `getTransactionsForEmployeeWithUnappliedHours(int, Collection<Integer>)`.
    fn transactions_for_employee_with_unapplied_hours(
        &self,
        employee_id: EmployeeId,
        earning_type_ids: &[EarningTypeId],
    ) -> Vec<AccrualTransaction>;

    /// The transaction(s) as of the pay period immediately before the
    /// property's current one. `getLatestTransactionsPriorToPayPeriod(Employee)`.
    ///
    /// Java resolves the date through `property.getPayPeriod()` and
    /// `Weeks(periodEndDate)` internally; the port takes only the employee id,
    /// the same shape [`PropertyPort`] already keeps property-date arithmetic
    /// out of the rules tree for.
    fn latest_transactions_prior_to_pay_period(&self, employee_id: EmployeeId) -> Vec<AccrualTransaction>;
}

/// The three-field raw-SQL aggregate `AvgDayXWeeksRateRuleImpl` loads over a
/// date window. `earningrate.EligibleHours` — a plain DTO in the Java, not a
/// DAO or entity, populated by `Transformers.aliasToBean` off a hand-written
/// query, not a full row.
///
/// Every field is `None` exactly where Java's boxed `Integer`/`Double` is
/// null — an empty result set, which makes all three columns null together
/// the way [`NetAndOtHours`]'s single-row `SUM` query does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EligibleHours {
    /// Distinct shift dates in the window. `getDateCount()`.
    pub date_count: Option<i32>,
    /// Summed net hours. `getNetHours()`.
    pub net_hours: Option<f64>,
    /// Summed regular hours — loaded by the query, not read by
    /// `AvgDayXWeeksRateRuleImpl`. `getRegHours()`.
    pub reg_hours: Option<f64>,
}

/// The two holiday-eligibility queries `AvgDayXWeeksRateRuleImpl` needs.
/// `HolidayDataDAO`.
pub trait HolidayDataPort {
    /// The start of the work week that begins the `x_weeks`'th worked week
    /// before `calc_period_end_date`. `getWeekStartOfNthPastWorkedWeek(int,
    /// int, LocalDate)`.
    ///
    /// `None` where Java returns null — not enough worked history to count
    /// back that far.
    fn week_start_of_nth_past_worked_week(
        &self,
        employee_id: EmployeeId,
        x_weeks: i32,
        calc_period_end_date: LocalDate,
    ) -> Option<LocalDate>;

    /// The date count and net/regular hours totals across a date window.
    /// `loadEligibleHours` — the query behind `holidayEligibilityHoursQuery`.
    ///
    /// `None` where the caller has no window to query at all (Java's
    /// `loadEligibleHours` short-circuits on a null `DateRange` before
    /// querying); a window with no matching shifts still queries and comes
    /// back `Some` with every field `None`.
    fn eligible_hours(&self, employee_id: EmployeeId, period: &DateRange) -> Option<EligibleHours>;

    /// The employee's per-day hours and dollars across a window, for the
    /// properties given. `loadHolidayEligibilityHours(employeeId, DateRange,
    /// Set<Integer> propertyIds)`.
    ///
    /// The caller passes the property ids because Java derives them from
    /// `Employee.collectPropertyIdsFromEmployeeJobStatuses()`, which walks each
    /// job status to its job's property — an entity-graph step the Rust
    /// `EmployeeJobStatus` (which carries only a job id) cannot take.
    fn load_holiday_eligibility_hours(
        &self,
        employee_id: EmployeeId,
        period: &DateRange,
        property_ids: &[PropertyId],
    ) -> Vec<crate::rules::algorithm::holidayeligibility::hours::HolidayEligibilityHours>;

    /// How many distinct dates in the window carry holiday-eligible pay.
    /// `getNumberDatesOfHolidayEligibility(employeeId, DateRange)`. Used only by
    /// `MinDaysRuleImpl`.
    fn number_dates_of_holiday_eligibility(&self, employee_id: EmployeeId, period: &DateRange) -> i32;

    /// As [`load_holiday_eligibility_hours`](Self::load_holiday_eligibility_hours),
    /// also counting the hours of the listed earning types.
    /// `loadHolidayEligibilityHours(employeeId, DateRange, List<Integer>
    /// otherEarnings, Set<Integer> propertyIds)` — a separate Java overload, used
    /// only by `AvgHrsWithBeforeAndAfterRuleImpl`.
    fn load_holiday_eligibility_hours_with_other_earnings(
        &self,
        employee_id: EmployeeId,
        period: &DateRange,
        other_earnings: &[EarningTypeId],
        property_ids: &[PropertyId],
    ) -> Vec<crate::rules::algorithm::holidayeligibility::hours::HolidayEligibilityHours>;
}

/// Saving and clearing schedule labels. `EmployeeScheduleLabelDAO`.
pub trait EmployeeScheduleLabelPort {
    /// `save(EmployeeScheduleLabel)`.
    fn save(&mut self, label: &crate::entity::employee_schedule_label::EmployeeScheduleLabel);
    /// `removeRuleGeneratedLabelsForPeriod(employeeID, DateRange)`.
    fn remove_rule_generated_labels_for_period(&mut self, employee_id: EmployeeId, period: &DateRange);
    /// `countEmployeeLabelsMatchingText(employeeID, text, DateRange)`: stored
    /// labels with this text in the period.
    fn count_employee_labels_matching_text(
        &self,
        employee_id: EmployeeId,
        text: &str,
        period: &DateRange,
    ) -> i32;
    /// `saveAll(List<EmployeeScheduleLabel>)`.
    fn save_all(
        &mut self,
        labels: &[crate::entity::employee_schedule_label::EmployeeScheduleLabel],
    );
}

/// An accrual's closing balance on a date. `AccrualEndingBalanceDTO`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AccrualEndingBalance {
    /// `getEndingTotalBalance()`.
    pub ending_total_balance: f64,
    /// `getAsOfDate()`: the date the balance is struck.
    pub as_of_date: LocalDate,
}

/// The benefit query the accrual-balance label addendum uses.
/// `BenefitQueriesAPIJava`.
pub trait AccrualBalancePort {
    /// `getEarliestAccrualBalanceOnOrAfterDate(employeeID, accrualTypeID, date)`;
    /// `None` where Java returns null (no transaction or projection found).
    fn earliest_accrual_balance_on_or_after(
        &self,
        employee_id: EmployeeId,
        accrual_earning_type_id: EarningTypeId,
        date: LocalDate,
    ) -> Option<AccrualEndingBalance>;
}

/// Approved absence call-ins for an employee's shifts.
/// `EmployeeShiftRequestRepository.getCallInRequestsForEmployeeShiftsEndingAfterDate`.
///
/// Not a DAO port in the usual sense: `HolidayFixedHoursRuleImpl` is the only
/// reader and filters the repository's result down to one question — is there
/// an **approved**, **absence**-typed call-in request for a planned shift on
/// this date — so that is the question the port answers.
pub trait CallInAbsencePort {
    /// Whether an approved absence call-in covers a planned shift dated `date`.
    fn has_approved_absence_call_in(&self, employee_id: EmployeeId, date: LocalDate) -> bool;
}

/// The current moment at the property the user is working in.
/// `PropertyDateTimeProvider.currentDateTimeForCurrentProperty()`.
pub trait CurrentDateTimePort {
    /// The property-local "now".
    fn current_date_time_for_current_property(&self) -> joda_rs::LocalDateTime;
}

/// The language the server is running in. `ResourceMgr.getDefaultLocale().getLanguage()`.
pub trait DefaultLocalePort {
    /// The default locale's ISO language code, e.g. `"en"`.
    fn default_language(&self) -> String;
}

/// Raw punches the clock has reported. `RawPunchLogDAO`.
///
/// Only the one lookup the post-punch response handlers use.
pub trait RawPunchLogPort {
    /// `getLatestRejectedRawPunchLogOfTypeWithinTimeRange(property, employee,
    /// punchType, earliestStartTime, currentTime)`: the **latest rejected** punch of
    /// that type for the employee, with a punch time between the two bounds
    /// inclusive, if any.
    fn latest_rejected_of_type_within(
        &self,
        property_id: PropertyId,
        employee_id: EmployeeId,
        punch_type: crate::common::enums::punch_type::PunchType,
        earliest_start_time: joda_rs::LocalDateTime,
        current_time: joda_rs::LocalDateTime,
    ) -> Option<crate::entity::raw_punch_log::RawPunchLog>;

    /// `getLatestRawPunchLogOfTypeWithinTimeRange`: the **latest** raw punch of the
    /// type, rejected or not, strictly between the two times (the SQL uses `gt`/`lt`,
    /// unlike its siblings). Defaults to none.
    fn latest_of_type_within(
        &self,
        _property_id: PropertyId,
        _employee_id: EmployeeId,
        _punch_type: crate::common::enums::punch_type::PunchType,
        _earliest_start_time: joda_rs::LocalDateTime,
        _current_time: joda_rs::LocalDateTime,
    ) -> Option<crate::entity::raw_punch_log::RawPunchLog> {
        None
    }

    /// `getFirstRawPunchLogOfTypeWithinTimeRange`: the **first** raw punch of the
    /// type, rejected or not, between the two times inclusive. Defaults to none.
    fn first_of_type_within(
        &self,
        _property_id: PropertyId,
        _employee_id: EmployeeId,
        _punch_type: crate::common::enums::punch_type::PunchType,
        _earliest_start_time: joda_rs::LocalDateTime,
        _current_time: joda_rs::LocalDateTime,
    ) -> Option<crate::entity::raw_punch_log::RawPunchLog> {
        None
    }

    /// `getFirstNonRejectedRawPunchLogOfTypeWithinTimeRange`: as
    /// [`first_of_type_within`](Self::first_of_type_within) but only accepted punches.
    /// Defaults to none.
    fn first_non_rejected_of_type_within(
        &self,
        _property_id: PropertyId,
        _employee_id: EmployeeId,
        _punch_type: crate::common::enums::punch_type::PunchType,
        _earliest_start_time: joda_rs::LocalDateTime,
        _current_time: joda_rs::LocalDateTime,
    ) -> Option<crate::entity::raw_punch_log::RawPunchLog> {
        None
    }
}

/// The record of post-punch answers. `PostPunchResponseLogDAO`.
pub trait PostPunchResponseLogPort {
    /// `getPostPunchResponseLogForDate(employeeID, ruleItemID, date)`: the employee's
    /// answer to this rule item's question on that day, if they gave one.
    fn post_punch_response_log_for_date(
        &self,
        employee_id: EmployeeId,
        rule_item_id: RuleItemId,
        date: joda_rs::LocalDate,
    ) -> Option<crate::entity::post_punch_response_log::PostPunchResponseLog>;
}

/// The record of which labor structure an employee actually worked from a time on.
/// `ActualAssignmentLogger.logActualAssignment(empId, assignmentId, user, effectiveOnDateTime, property)`.
pub trait ActualLaborStructureLogPort {
    /// Log that `emp_id` (the clock's employee id) is working `labor_structure_id` from
    /// `effective_on`, recorded by `user_id` at the property.
    fn log_actual_labor_structure(
        &self,
        emp_id: &str,
        labor_structure_id: LaborStructureId,
        user_id: UserId,
        effective_on: joda_rs::LocalDateTime,
        property_id: PropertyId,
    );
}

/// The signed-in user and the clock in their time zone.
/// `CurrentUser.getWatsonUser()` and
/// `ServerDTUtils.getClientLocalDateTime(CurrentTimeZone.getTimeZoneOffset())`,
/// which `ApproveByScheduleRuleImpl` reads together to stamp an approval.
pub trait CurrentUserPort {
    /// The id of the signed-in `WatsonUser`.
    fn watson_user_id(&self) -> UserId;
    /// "Now" in the user's own (client) time zone.
    fn client_local_date_time(&self) -> joda_rs::LocalDateTime;
}

/// Whether the user may overwrite scheduling penalties. `ActionSecurityProvider`
/// asked for `SCHEDULING_FAIR_WORK_WEEK_CHANGES`.
pub trait SchedulingPermissionPort {
    /// Is `SCHEDULING_FAIR_WORK_WEEK_CHANGES` among the property's accessible actions?
    fn can_overwrite_fair_work_week_changes(&self, property_id: PropertyId) -> bool;
}

/// Whether an employee is scheduled around a moment. `EmployeeShiftDAO.isScheduled`.
pub trait SchedulePresencePort {
    /// Is the employee scheduled to work at `date_time`, allowing the given grace
    /// minutes before the scheduled start and after the scheduled end?
    fn is_scheduled(
        &self,
        employee: &crate::entity::employee::Employee,
        date_time: joda_rs::LocalDateTime,
        grace_before_minutes: i32,
        grace_after_minutes: i32,
    ) -> bool;
}

/// Whether an employee is clocked in. `EmployeeInOutDAO.isEmployeeOnClock`.
pub trait OnClockPort {
    /// Is the employee on the clock at `date_time`?
    fn is_employee_on_clock(
        &self,
        employee: &crate::entity::employee::Employee,
        date_time: joda_rs::LocalDateTime,
    ) -> bool;
}

/// Looking up a salary distribution. `SalaryDistDAO`.
pub trait SalaryDistPort {
    /// `findByID(int)`.
    fn find_by_id(&self, id: SalaryDistId) -> Option<crate::entity::salary_dist::SalaryDist>;
}

/// A property's default shift category, for a shift built without one of its own.
/// `Property.getDefaultShiftCategory()`.
pub trait DefaultShiftCategoryPort {
    /// The category's id. The column is nullable, but loading a property that has
    /// none should fail.
    fn default_shift_category_id(&self, property_id: PropertyId) -> ShiftCategoryId;
}

/// The id of the property the user is working in. `CurrentProperty.getProperty().getID()`.
pub trait CurrentPropertyIdPort {
    /// The property's id.
    fn property_id(&self) -> PropertyId;
}

/// The property the user is working in (not the employee's). `CurrentProperty`.
pub trait CurrentPropertyPort {
    /// `getProperty().getPayPeriod()`: the property's current pay period.
    fn pay_period(&self) -> DateRange;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct FakePropertyData(HashMap<&'static str, String>);

    impl PropertyDataPort for FakePropertyData {
        fn value(&self, _property_id: PropertyId, key: PropertyDataKey) -> Option<String> {
            self.0.get(key.key()).cloned()
        }
        fn value_as_double(&self, property_id: PropertyId, key: PropertyDataKey) -> Option<f64> {
            self.value(property_id, key)?.parse().ok()
        }
        fn value_as_boolean(&self, property_id: PropertyId, key: PropertyDataKey) -> Option<bool> {
            Some(self.value(property_id, key)?.eq_ignore_ascii_case("true"))
        }
    }

    struct CollectingEarnings(Vec<EmployeeEarning>);

    impl EmployeeEarningPort for CollectingEarnings {
        fn save(&mut self, earning: EmployeeEarning) {
            self.0.push(earning);
        }
        fn remove(&mut self, earning_id: EmployeeEarningId) {
            self.0.retain(|e| e.id() != earning_id);
        }
        fn earning_hours_for_period_and_types(
            &self,
            _employee_id: EmployeeId,
            _period: &DateRange,
            _earning_type_ids: &[EarningTypeId],
        ) -> Option<f64> {
            Some(self.0.iter().map(EmployeeEarning::hours).sum())
        }
        fn banked_rate_for_rule(
            &self,
            _employee_id: EmployeeId,
            _hours_earning_type_id: EarningTypeId,
            _cost_earning_type_id: EarningTypeId,
        ) -> Option<f64> {
            None
        }
    }

    #[test]
    fn property_data_keys_carry_their_stored_spelling() {
        assert_eq!(
            PropertyDataKey::PunchRoundingThreshold.key(),
            "punchRoundingThreshold"
        );
        assert_eq!(PropertyDataKey::MaxShiftTa.key(), "maxShiftTA");
    }

    #[test]
    fn an_unset_property_value_is_none() {
        let data = FakePropertyData(HashMap::new());
        assert_eq!(
            data.value(PropertyId::from_u128(11), PropertyDataKey::PunchRoundingThreshold),
            None
        );
    }

    #[test]
    fn a_property_value_reads_back_in_each_form() {
        let data = FakePropertyData(HashMap::from([
            ("punchRoundingThreshold", "15".to_string()),
            ("validateOvertime", "true".to_string()),
        ]));

        assert_eq!(
            data.value(PropertyId::from_u128(11), PropertyDataKey::PunchRoundingThreshold),
            Some("15".to_string())
        );
        assert_eq!(
            data.value_as_double(PropertyId::from_u128(11), PropertyDataKey::PunchRoundingThreshold),
            Some(15.0)
        );
        assert_eq!(
            data.value_as_boolean(PropertyId::from_u128(11), PropertyDataKey::ValidateOvertime),
            Some(true)
        );
    }

    #[test]
    fn the_rounding_threshold_may_carry_four_comma_separated_values() {
        // PropertyDataRoundingRuleImpl splits on "," and expects four.
        let data = FakePropertyData(HashMap::from([(
            "punchRoundingThreshold",
            "15,10,5,5".to_string(),
        )]));

        let raw = data
            .value(PropertyId::from_u128(11), PropertyDataKey::PunchRoundingThreshold)
            .unwrap();
        let parts: Vec<_> = raw.split(',').collect();

        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], "15");
    }

    #[test]
    fn saving_earnings_collects_them() {
        use crate::common::enums::earning_source::EarningSource;
        let mut port = CollectingEarnings(Vec::new());

        port.save_all(vec![
            EmployeeEarning::new(
                EmployeeEarningId::from_u128(1),
                EmployeeId::from_u128(100),
                JobId::from_u128(200),
                EarningTypeId::from_u128(5),
                joda_rs::LocalDate::of(2010, 1, 2),
                8.0,
                12.5,
                EarningSource::Rule,
            ),
            EmployeeEarning::new(
                EmployeeEarningId::from_u128(2),
                EmployeeId::from_u128(100),
                JobId::from_u128(200),
                EarningTypeId::from_u128(5),
                joda_rs::LocalDate::of(2010, 1, 3),
                4.0,
                12.5,
                EarningSource::Rule,
            ),
        ]);

        assert_eq!(port.0.len(), 2);

        port.remove(EmployeeEarningId::from_u128(1));
        assert_eq!(port.0.len(), 1);
        assert_eq!(port.0[0].id(), EmployeeEarningId::from_u128(2));
    }
}
