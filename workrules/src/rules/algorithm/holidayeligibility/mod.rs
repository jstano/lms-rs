//! `RuleType::HolidayEligibility` — twelve rules that decide whether, and for how
//! many hours, an employee is paid for a holiday.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/holidayeligibility/`,
//! configs at `.../watson/common/labor/rules/algorithm/holidayeligibility/`.
//!
//! Every rule fills in an [`EmployeeHolidayEligibility`] for one employee and one
//! holiday from the employee's time card and its own parameters. Java's
//! `HolidayEligibilityRuleImpl` base class `@Autowired`s the services the rules
//! share; here they arrive as [`HolidayEligibilityServices`], a bundle of port
//! references passed to `execute`.
//!
//! No runner exists in `calcshift/rules`: the holiday-pay process drives the rules.
//! Four of the twelve are ported so far — see `PARITY_AUDIT.md`.

pub mod avg_day_calculator;
pub mod avg_hrs;
pub mod before_and_after;
pub mod config;
pub mod holiday_fixed_hours;
pub mod holiday_hrs_factor;
pub mod hours;
pub mod no_holiday;
pub mod period;
pub mod util;

use crate::common::enums::holiday_calculation_period_type::HolidayCalculationPeriodType;
use crate::common::enums::start_calculation_from_type::StartCalculationFromType;
use crate::entity::employee::Employee;
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::ports::{
    CallInAbsencePort, CurrentDateTimePort, EarningTypePort, HolidayDataPort, MinWagePort,
};
use date_range_rs::DateRange;
use period::{HolidayCalendar, calculation_period};
use util::{AVG_DAY_CALC_PERIOD, LAST_X_VALUE, START_CALCULATION_FROM};

/// What `HolidayEligibilityRuleImpl` and its subclasses `@Autowired`.
pub struct HolidayEligibilityServices<'a> {
    /// The pay group's and property's current periods.
    pub calendar: &'a HolidayCalendar,
    /// `HolidayDataDAO`.
    pub holiday_data: &'a dyn HolidayDataPort,
    /// `EarningTypeDAO`.
    pub earning_types: &'a dyn EarningTypePort,
    /// `Employee.getMinWage`.
    pub min_wage: &'a dyn MinWagePort,
    /// `EmployeeShiftRequestRepository`, as the one question asked of it.
    pub call_ins: &'a dyn CallInAbsencePort,
    /// The property-local "now" (`CurrentProperty`).
    pub clock: &'a dyn CurrentDateTimePort,
    /// The ids of the properties the employee's jobs belong to
    /// (`collectPropertyIdsFromEmployeeJobStatuses`).
    pub property_ids: &'a [i32],
}

/// `HolidayEligibilityRuleImpl.execute`.
pub trait HolidayEligibilityRule {
    /// Fill `eligibility` in for the time card's employee and `holiday`.
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    );
}

/// `getPeriodToAverage(dataSet, params, holiday)`: the window the rule's
/// `avgDayCalcPeriod`, `startCalculationFrom` and `lastXDaysValue` describe.
/// `None` where there is no window (see [`period::calculation_period`]).
pub(crate) fn period_to_average(
    services: &HolidayEligibilityServices<'_>,
    employee: &Employee,
    params: &RuleParams,
    holiday: &Holiday,
) -> Option<DateRange> {
    let period_type = HolidayCalculationPeriodType::from_code(params.get(AVG_DAY_CALC_PERIOD)?)?;
    let start_from = StartCalculationFromType::from_code(params.get(START_CALCULATION_FROM)?)?;
    calculation_period(
        period_type,
        start_from,
        params.int_at(LAST_X_VALUE),
        employee,
        services.calendar,
        holiday.holiday_date(),
        services.holiday_data,
    )
}

/// `getAverageDay(dataSet, params, holiday)`. With no window the average is 0
/// and nothing is queried.
pub(crate) fn average_day(
    services: &HolidayEligibilityServices<'_>,
    employee: &Employee,
    params: &RuleParams,
    holiday: &Holiday,
) -> f64 {
    let period = period_to_average(services, employee, params, holiday);
    let hours = match &period {
        Some(period) => services.holiday_data.load_holiday_eligibility_hours(
            employee.id(),
            period,
            services.property_ids,
        ),
        None => Vec::new(),
    };
    util::average_day_calc(params).calc_average_day(&hours, period.as_ref())
}

/// The three figures every rule records before deciding anything: average day,
/// hours worked on the holiday, and other benefit hours that day.
pub(crate) fn record_hours(
    services: &HolidayEligibilityServices<'_>,
    eligibility: &mut EmployeeHolidayEligibility,
    dataset: &dyn TimeCard,
    employee: &Employee,
    holiday: &Holiday,
    params: &RuleParams,
) {
    eligibility.avg_day = average_day(services, employee, params, holiday);
    eligibility.hours_worked =
        util::holiday_worked_hours(dataset.shifts(), holiday.holiday_date(), true);
    eligibility.other_hours = util::other_worked_hours(
        dataset.earnings(),
        holiday.holiday_date(),
        services.earning_types,
    );
}

/// The time card's employee. Java dereferences it unchecked.
pub(crate) fn employee_of(dataset: &dyn TimeCard) -> &Employee {
    dataset.employee().expect("no employee on the dataset")
}

/// Set the three outputs every non-`NoHoliday` rule copies from its parameters.
pub(crate) fn record_earning_and_flags(
    eligibility: &mut EmployeeHolidayEligibility,
    params: &RuleParams,
) {
    eligibility.earning_type_id = Some(params.int_at(util::EARNING));
    eligibility.eligible_not_worked = params.bool_at(util::ELIGIBLE_NOT_WORKED);
    eligibility.eligible_worked = params.bool_at(util::ELIGIBLE_WORKED);
}
