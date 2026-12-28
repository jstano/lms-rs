//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeShift`.
//!
//! Ground truth not re-read in full for this wave — the field slice matches `DATA_MODEL.md` §3,
//! carried over from Phase 0's read of `engine/model/{ShiftList,Schedules}.java`, plus
//! `end_date_time`/`net_hours` for `process/checkers/`. Employee/property back-refs, punches, and
//! distributions are still not modeled — every checker that would need them
//! (`ScheduleRestrictionRuleChecker`, `EmployeeCertificationsChecker`) reaches into a deferred
//! external subsystem anyway (see `PARITY_AUDIT.md` finding 10), so there's no ported call site
//! for them yet.
//!
//! `end_date_time`/`net_hours` are `with_*` builder fields defaulting to `start_date_time`/`0.0`
//! — see `entity::labor_structure::LaborStructure`'s doc for why. `planned_shift` was added for
//! `SchedulePreparationService` (Phase 2 step 5), its first read/write — carried as the full
//! `PlannedShift` value (it's a small `Copy` type already held by value elsewhere, e.g.
//! `JobData.planned_shifts`), not flattened to an id like `labor_structure_id`.
//!
//! `employee_id`/`flags`/`shift_category_id` were added for `EmployeeShiftCreator` (Phase 2 step
//! 6), its first writer — also `with_*` builder fields, defaulting to `0`/`0`/`None`.
//! `EmployeeShiftCreator.createShift` also sets punches (`addPunch`), `createdOnDT`, and
//! `shiftType`/`source` (fixed constants, same treatment as `PlannedShift`'s undocumented
//! constant fields) — none of them are modeled, since nothing ported reads any of them back yet.
//!
//! `errors`/`hours_distributions` were added for `ScheduleChecker`/`ScheduleHoursDistributionValidator`
//! (Phase 3's `autosched` wave, their first real reader/writer) — Java's `getErrors()` returns a
//! live, mutable `List<EmployeeShiftError>` the shift owns directly, so this type had to drop
//! `Copy` to host it (decided with the user ahead of this wave: `Vec` isn't `Copy`, and the
//! alternative — a side table keyed by shift id, kept outside `EmployeeShift` — would've diverged
//! from Java's "the shift owns its own errors" shape). Every one of the ~55 other files
//! referencing `EmployeeShift` from earlier waves used it as a plain `Copy` value; none held onto
//! a copy across a mutation of the original (see `PARITY_AUDIT.md`'s finding on this wave for the
//! handful of call sites that needed `.clone()` instead of `.copied()` as a result.

use ids::{EmployeeId, EmployeeShiftId, JobId, LaborStructureId, ShiftCategoryId};
use crate::entity::employee_shift_error::EmployeeShiftError;
use crate::entity::hours_distribution::HoursDistribution;
use crate::entity::planned_shift::PlannedShift;
use crate::entity::shift_error_type::ShiftErrorType;
use date_range_rs::DateTimeRange;
use joda_rs::{LocalDate, LocalDateTime};

/// A scheduled or worked shift for an employee. `EmployeeShift`.
#[derive(Debug, Clone, PartialEq)]
pub struct EmployeeShift {
    id: EmployeeShiftId,
    shift_date: LocalDate,
    start_date_time: LocalDateTime,
    end_date_time: LocalDateTime,
    job_id: JobId,
    labor_structure_id: Option<LaborStructureId>,
    net_hours: f64,
    planned_shift: Option<PlannedShift>,
    employee_id: EmployeeId,
    flags: i32,
    shift_category_id: ShiftCategoryId,
    errors: Vec<EmployeeShiftError>,
    hours_distributions: Vec<HoursDistribution>,
}

impl EmployeeShift {
    pub fn new(
        id: EmployeeShiftId,
        employee_id: EmployeeId,
        shift_date: LocalDate,
        start_date_time: LocalDateTime,
        job_id: JobId,
        labor_structure_id: Option<LaborStructureId>,
        shift_category_id: ShiftCategoryId,
    ) -> Self {
        Self {
            id,
            shift_date,
            start_date_time,
            end_date_time: start_date_time,
            job_id,
            labor_structure_id,
            net_hours: 0.0,
            planned_shift: None,
            employee_id,
            flags: 0,
            shift_category_id,
            errors: Vec::new(),
            hours_distributions: Vec::new(),
        }
    }

    /// A shift for tests that don't care about the shift category.
    #[cfg(test)]
    pub(crate) fn test(
        id: EmployeeShiftId,
        employee_id: EmployeeId,
        shift_date: LocalDate,
        start_date_time: LocalDateTime,
        job_id: JobId,
        labor_structure_id: Option<LaborStructureId>,
    ) -> Self {
        let category = ShiftCategoryId::from_u128(999_999);
        Self::new(id, employee_id, shift_date, start_date_time, job_id, labor_structure_id, category)
    }

    /// `setEndDateTime(LocalDateTime)`.
    #[must_use]
    pub fn with_end_date_time(mut self, end_date_time: LocalDateTime) -> Self {
        self.end_date_time = end_date_time;
        self
    }

    /// `setNetHours(double)`.
    #[must_use]
    pub fn with_net_hours(mut self, net_hours: f64) -> Self {
        self.net_hours = net_hours;
        self
    }

    /// `setPlannedShift(PlannedShift)`.
    #[must_use]
    pub fn with_planned_shift(mut self, planned_shift: PlannedShift) -> Self {
        self.planned_shift = Some(planned_shift);
        self
    }

    /// `setFlags(int)`.
    #[must_use]
    pub fn with_flags(mut self, flags: i32) -> Self {
        self.flags = flags;
        self
    }

    /// `setHoursDistributions(List<HoursDistribution>)`.
    #[must_use]
    pub fn with_hours_distributions(mut self, hours_distributions: Vec<HoursDistribution>) -> Self {
        self.hours_distributions = hours_distributions;
        self
    }

    /// `getID()`.
    pub fn id(&self) -> EmployeeShiftId {
        self.id
    }

    /// `getShiftDate()`.
    pub fn shift_date(&self) -> LocalDate {
        self.shift_date
    }

    /// `getStartDateTime()`.
    pub fn start_date_time(&self) -> LocalDateTime {
        self.start_date_time
    }

    /// `getJob().getID()`.
    pub fn job_id(&self) -> JobId {
        self.job_id
    }

    /// `getAssignment().getID()` — `getAssignment()` may be `null` in Java.
    pub fn labor_structure_id(&self) -> Option<LaborStructureId> {
        self.labor_structure_id
    }

    /// `getEndDateTime()`.
    pub fn end_date_time(&self) -> LocalDateTime {
        self.end_date_time
    }

    /// `getNetHours()`.
    pub fn net_hours(&self) -> f64 {
        self.net_hours
    }

    /// `getPlannedShift()`.
    pub fn planned_shift(&self) -> Option<PlannedShift> {
        self.planned_shift
    }

    /// `getEmployee().getID()`.
    pub fn employee_id(&self) -> EmployeeId {
        self.employee_id
    }

    /// `getFlags()`.
    pub fn flags(&self) -> i32 {
        self.flags
    }

    /// `getShiftCategory().getID()` — `null` when unset.
    pub fn shift_category_id(&self) -> ShiftCategoryId {
        self.shift_category_id
    }

    /// `setPlannedShift(PlannedShift)`.
    pub fn set_planned_shift(&mut self, planned_shift: Option<PlannedShift>) {
        self.planned_shift = planned_shift;
    }

    /// `toDateTimeRange()`.
    pub fn to_date_time_range(&self) -> DateTimeRange {
        DateTimeRange::of(self.start_date_time, self.end_date_time)
    }

    /// `getDuration()` — `@Transient`, just returns `netHours`.
    pub fn duration(&self) -> f64 {
        self.net_hours
    }

    /// `getHoursDistributions()`.
    pub fn hours_distributions(&self) -> &[HoursDistribution] {
        &self.hours_distributions
    }

    /// `hoursDistributionStream()`.
    pub fn hours_distribution_dates(&self) -> impl Iterator<Item = LocalDate> + '_ {
        self.hours_distributions.iter().map(|d| d.date())
    }

    /// `getErrors()`.
    pub fn errors(&self) -> &[EmployeeShiftError] {
        &self.errors
    }

    /// `getErrors().clear()`.
    pub fn clear_errors(&mut self) {
        self.errors.clear();
    }

    /// `addError(EmployeeShiftError)`.
    pub fn add_error(&mut self, error: EmployeeShiftError) {
        self.errors.push(error);
    }

    /// `hasError(ShiftErrorType)`.
    pub fn has_error(&self, error_type: ShiftErrorType) -> bool {
        self.errors.iter().any(|e| e.error_type() == error_type)
    }
}
