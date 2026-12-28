//! The weekly "dollars-only RULE earning" both FLSA make-up rules write.

use ids::{EarningTypeId, EmployeeEarningId};
use crate::common::enums::earning_source::EarningSource;
use crate::entity::employee_earning::EmployeeEarning;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::ports::{EarningTypePort, EmployeeEarningPort};
use date_range_rs::DateRange;

/// Add (and save) a zero-hours, zero-rate earning of `dollars` dated and paid on
/// the work week's end date, on the employee's home job that day.
///
/// Nothing is written if the earning type cannot be resolved or the employee has
/// no home job that day (Java dereferences null in both cases — divergence 136).
#[allow(clippy::too_many_arguments)]
pub fn add_week_dollars_earning(
    time_card: &mut dyn TimeCard,
    work_week: &DateRange,
    rule_item: &RuleItem,
    earning_type_id: Option<EarningTypeId>,
    earning_types: &dyn EarningTypePort,
    earnings: &mut dyn EmployeeEarningPort,
    dollars: f64,
    note: String,
) {
    let end = work_week.end_date();
    let Some(earning_type) = earning_type_id.and_then(|id| earning_types.find_by_id(id)) else {
        return;
    };
    let Some(employee) = time_card.employee() else {
        return;
    };
    let Some(home) = employee.home_employee_job_status(end) else {
        return;
    };
    let mut earning = EmployeeEarning::new(
        EmployeeEarningId::new(),
        employee.id(),
        home.job_id(),
        earning_type.id(),
        end,
        0.0,
        0.0,
        EarningSource::Rule,
    )
    .from_rule_item(rule_item, None);
    earning.set_pay_date(Some(end));
    earning.set_dollars(dollars);
    earning.calc_and_set_total_dollars();
    earning.set_note(note);

    time_card.earnings_mut().push(earning.clone());
    earnings.save(earning);
}
