//! Port of `com.unifocus.watson.server.scheduler.engine.misc.ScheduleSaver`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/misc/
//! ScheduleSaver.java`. Java reads `employeeShift.getPlannedShift()` unconditionally and would
//! NPE if it were `null`; every call site ported so far always sets one
//! (`EmployeeShiftCreator::create_shift` always calls `with_planned_shift`), so this stays a safe
//! no-op on `None` instead — same "flag the NPE-shaped divergence rather than translate it
//! literally" treatment as `PARITY_AUDIT.md` finding 19.

use crate::engine::model::schedule_model::ScheduleModel;
use crate::entity::employee_shift::EmployeeShift;

/// `ScheduleSaver`.
pub struct ScheduleSaver;

impl ScheduleSaver {
    /// `saveSchedule(ScheduleModel, EmployeeShift)`.
    pub fn save_schedule(&self, schedule_model: &mut ScheduleModel, employee_shift: EmployeeShift) {
        let job_id = employee_shift.job_id();
        let shift_date = employee_shift.shift_date();
        let net_hours = employee_shift.net_hours();
        let planned_shift = employee_shift.planned_shift();

        if let Some(job_data) = schedule_model
            .job_list_mut()
            .and_then(|job_list| job_list.job_data_mut(job_id))
        {
            job_data
                .scheduled_hours_mut()
                .add_hours_to_date(shift_date, net_hours);
        }

        schedule_model
            .new_shift_list_mut()
            .add_employee_shift(employee_shift);

        if let Some(planned_shift) = planned_shift {
            if planned_shift.is_new() {
                schedule_model
                    .new_shift_list_mut()
                    .add_planned_shift(Some(planned_shift));
            } else if let Some(job_data) = schedule_model
                .job_list_mut()
                .and_then(|job_list| job_list.job_data_mut(job_id))
            {
                job_data.remove_planned_shift(planned_shift);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::planned_shift::PlannedShift;
    use crate::entity::property::Property;
    use date_range_rs::DateRange;
    use ids::{EmployeeId, EmployeeShiftId, JobId, PlannedShiftId, PropertyId};
    use joda_rs::{LocalDate, LocalTime};

    fn saved_planned_shifts(is_new: bool) -> usize {
        let date = LocalDate::of(2024, 1, 1);
        let start = date.at_time(LocalTime::of(9, 0, 0));
        let mut planned_shift = PlannedShift::test(PlannedShiftId::new(), JobId::new(), date, start, 8.0, None);
        if is_new {
            planned_shift = planned_shift.as_new();
        }
        let employee_shift = EmployeeShift::test(EmployeeShiftId::new(), EmployeeId::from_u128(1), date, start, planned_shift.job_id(), None)
            .with_planned_shift(planned_shift);
        let range = DateRange::new(date, date);
        let mut schedule_model = ScheduleModel::new(Property::test(PropertyId::new(), range), range);

        ScheduleSaver.save_schedule(&mut schedule_model, employee_shift);

        schedule_model.new_shift_list().planned_shifts().len()
    }

    #[test]
    fn a_new_planned_shift_is_saved_with_the_employee_shift() {
        assert_eq!(saved_planned_shifts(true), 1);
    }

    #[test]
    fn a_stored_planned_shift_is_not_saved_again() {
        assert_eq!(saved_planned_shifts(false), 0);
    }
}
