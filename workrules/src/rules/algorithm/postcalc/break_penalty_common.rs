//! What the two break-period-penalty post-calc rules share: the rate a penalty is
//! priced at. Both copy `getEarningRate` verbatim.

use ids::EarningTypeId;
use crate::entity::earning_type::EarningType;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::time_card::TimeCard;
use crate::rules::ports::{MinWagePort, PropertyPort};
use date_range_rs::daterange::weekly_date_range::WeeklyDateRange;

/// `getEarningRate(shift, dataset, earningID)`.
///
/// - `use_flsa_rate`: the FLSA effective regular rate **at minimum wage** for the
///   work week containing the shift (weeks end on the property's period end
///   date's weekday), ignoring everything else.
/// - Otherwise: the employee's hourly rate for the shift's job that day, **plus the
///   rate of every earning already attached to this shift** whose type is in
///   `other_earning_type_ids`, raised to the job's minimum wage if the earning
///   type pays at least minimum wage.
///
/// `None` where Java would dereference null: no FLSA data for the week, or no
/// status for the job on the day (divergence 139).
pub fn earning_rate(
    time_card: &dyn TimeCard,
    shift: &EmployeeShift,
    earning_type: &EarningType,
    use_flsa_rate: bool,
    other_earning_type_ids: &[EarningTypeId],
    min_wage: &dyn MinWagePort,
    property: &dyn PropertyPort,
) -> Option<f64> {
    let employee = time_card.employee()?;
    let date = shift.shift_date();
    if use_flsa_rate {
        let week_end =
            WeeklyDateRange::with_end_date(property.period_end_date(employee.property_id()))
                .range_containing_date(date)
                .end_date();
        return time_card
            .flsa_data_map()
            .get(&week_end)
            .map(|flsa| flsa.effective_regular_rate(true));
    }
    let mut rate = employee
        .employee_job_status(shift.job_id(), date)?
        .hourly_rate();
    for earning in time_card.earnings() {
        if earning.shift_id() == Some(shift.id())
            && other_earning_type_ids.contains(&earning.earning_type_id())
        {
            rate += earning.rate();
        }
    }
    let wage = min_wage.min_wage(employee.property_id(), Some(shift.job_id()), date);
    if earning_type.pay_at_least_min_wage() && rate < wage {
        rate = wage;
    }
    Some(rate)
}
