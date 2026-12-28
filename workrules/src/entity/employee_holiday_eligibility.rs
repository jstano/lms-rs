//! Port of `com.unifocus.rms.timekeeping.domain.holidaypay.EmployeeHolidayEligibility`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/rms/timekeeping/domain/holidaypay/EmployeeHolidayEligibility.java`
//! (table `HolidayData`).
//!
//! What a holiday-eligibility rule fills in for one employee and one holiday:
//! the earning to pay it as, the hours it came to, and the figures that led
//! there. The rules only write it; the holiday-pay process reads it afterwards.

use ids::{EarningTypeId, EmployeeId, HolidayEligibilityId, HolidayId, PayGroupId, RuleItemId};
/// One employee's holiday-pay outcome. `EmployeeHolidayEligibility`.
///
/// Every field is public: Java exposes a getter and setter for each and the
/// rules set them one at a time. The numeric columns are `NullableDouble` in
/// Java, which maps null to `0.0`, so plain `f64`s with a zero default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EmployeeHolidayEligibility {
    /// `getId()`.
    pub id: Option<HolidayEligibilityId>,
    /// `getHolidayId()`.
    pub holiday_id: Option<HolidayId>,
    /// `getPayGroupId()`.
    pub pay_group_id: Option<PayGroupId>,
    /// `getEarningTypeId()`; `None` is null — no holiday pay.
    pub earning_type_id: Option<EarningTypeId>,
    /// `getEmployeeId()`.
    pub employee_id: Option<EmployeeId>,
    /// `getRuleItemId()`.
    pub rule_item_id: Option<RuleItemId>,
    /// `getHoursWorked()`: hours worked on the holiday itself.
    pub hours_worked: f64,
    /// `getOtherHours()`: hours from earnings on the holiday.
    pub other_hours: f64,
    /// `getAvgDay()`.
    pub avg_day: f64,
    /// `getEligibleHours()`.
    pub eligible_hours: f64,
    /// `getRate()`.
    pub rate: f64,
    /// `getFixedCosts()`.
    pub fixed_costs: f64,
    /// `isEligibleWorked()`.
    pub eligible_worked: bool,
    /// `isEligibleNotWorked()`.
    pub eligible_not_worked: bool,
    /// `isApproveToPay()`.
    pub approve_to_pay: bool,
}
