//! Port of `com.unifocus.watson.server.hibernate.entity.Property`.
//!
//! Ground truth not re-read in full for this wave — only `getCurrentWeek()` (`DATA_MODEL.md` §3 /
//! `ScheduleModel.getWeekForDate`), `getScheduleMode()` (`process/checkers/
//! {EmployeeMonthlyAvailableHoursChecker,EmployeeWeeklyAvailableHoursChecker}`), and
//! `getPeriodStartDate()` (`DayOffPlanRotator`/`DayOffPlan.rotateEmployees`, Phase 2 step 2).
//! `getPayPeriodType()` is still not modeled — every ported call site that would need it stays
//! inside the deferred `ContractCalculator` boundary (see `PARITY_AUDIT.md` finding 10).

use ids::{PropertyId, ShiftCategoryId};
use crate::entity::schedule_mode::ScheduleMode;
use date_range_rs::DateRange;
use joda_rs::LocalDate;

/// A physical location. `Property`.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    id: PropertyId,
    /// `getCurrentWeek()` — a template weekly range, walked forward/backward by
    /// `getDateRangeContainingDate` to find the week that contains an arbitrary date. Built via
    /// `date_range_rs::WeeklyDateRange::with_end_date`, matching Java's `WeeklyDateRange`.
    current_week: DateRange,
    /// `getDefaultShiftCategory()`. The column is nullable, but shifts can't be generated without
    /// one, so loading a property that has none should fail.
    default_shift_category_id: ShiftCategoryId,
    schedule_mode: Option<ScheduleMode>,
    period_start_date: Option<LocalDate>,
    max_scheduler_passes: i32,
    max_employee_skills: i32,
    max_balance_levels: i32,
}

impl Property {
    pub fn new(id: PropertyId, current_week: DateRange, default_shift_category_id: ShiftCategoryId) -> Self {
        Self {
            id,
            current_week,
            default_shift_category_id,
            schedule_mode: None,
            period_start_date: None,
            max_scheduler_passes: 0,
            max_employee_skills: 0,
            max_balance_levels: 0,
        }
    }

    /// A property for tests that don't care about the default shift category.
    #[cfg(test)]
    pub(crate) fn test(id: PropertyId, current_week: DateRange) -> Self {
        Self::new(id, current_week, ShiftCategoryId::from_u128(999_999))
    }

    /// `setScheduleMode(ScheduleMode)`.
    #[must_use]
    pub fn with_schedule_mode(mut self, schedule_mode: ScheduleMode) -> Self {
        self.schedule_mode = Some(schedule_mode);
        self
    }

    /// `setPeriodStartDate(LocalDate)`.
    #[must_use]
    pub fn with_period_start_date(mut self, period_start_date: LocalDate) -> Self {
        self.period_start_date = Some(period_start_date);
        self
    }

    /// `setMaxSchedulerPasses(int)`.
    #[must_use]
    pub fn with_max_scheduler_passes(mut self, max_scheduler_passes: i32) -> Self {
        self.max_scheduler_passes = max_scheduler_passes;
        self
    }

    /// `setMaxEmployeeSkills(int)`.
    #[must_use]
    pub fn with_max_employee_skills(mut self, max_employee_skills: i32) -> Self {
        self.max_employee_skills = max_employee_skills;
        self
    }

    /// `setMaxBalanceLevels(int)`.
    #[must_use]
    pub fn with_max_balance_levels(mut self, max_balance_levels: i32) -> Self {
        self.max_balance_levels = max_balance_levels;
        self
    }

    /// `getID()`.
    pub fn id(&self) -> PropertyId {
        self.id
    }

    /// `getDefaultShiftCategory()`.
    pub fn default_shift_category_id(&self) -> ShiftCategoryId {
        self.default_shift_category_id
    }

    /// `getCurrentWeek().getDateRangeContainingDate(date)` — `ScheduleModel.getWeekForDate`
    /// calls this through `Property` directly, so it lives here rather than duplicated there.
    pub fn week_for_date(&self, date: LocalDate) -> DateRange {
        self.current_week.range_containing_date(date)
    }

    /// `getScheduleMode()`. `None` here where Java would presumably never actually be `null` in
    /// a real property, but nothing has grounded that assumption yet — checkers reading this
    /// compare `Some(mode) == Some(ScheduleMode::X)`, so an unset mode is simply never `Monthly`
    /// or `Weekly`, not a crash.
    pub fn schedule_mode(&self) -> Option<ScheduleMode> {
        self.schedule_mode
    }

    /// `getPeriodStartDate()`. `None` here where Java's `LocalDate` field would presumably never
    /// actually be `null` for a property running through the schedule pipeline — see
    /// `DayOffPlan::rotate_employees`'s doc for how its one caller handles an unset value.
    pub fn period_start_date(&self) -> Option<LocalDate> {
        self.period_start_date
    }

    /// `getMaxSchedulerPasses()`.
    pub fn max_scheduler_passes(&self) -> i32 {
        self.max_scheduler_passes
    }

    /// `getMaxEmployeeSkills()`.
    pub fn max_employee_skills(&self) -> i32 {
        self.max_employee_skills
    }

    /// `getMaxBalanceLevels()`.
    pub fn max_balance_levels(&self) -> i32 {
        self.max_balance_levels
    }
}
