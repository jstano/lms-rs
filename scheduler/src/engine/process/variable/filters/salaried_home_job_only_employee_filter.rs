//! Port of `com.unifocus.watson.server.scheduler.engine.process.variable.filters.SalariedHomeJobOnlyEmployeeFilter`.
//!
//! Ground truth: `taps/.../process/variable/filters/SalariedHomeJobOnlyEmployeeFilter.java`.

use crate::engine::model::employee_data::EmployeeData;
use crate::engine::model::schedule_model::ScheduleModel;
use crate::engine::process::variable::filters::employee_filter::{
    EmployeeFilter, EmployeeFilterKey,
};
use crate::entity::employee_pay_type::EmployeePayType;
use crate::entity::planned_shift::PlannedShift;

/// `SalariedHomeJobOnlyEmployeeFilter`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SalariedHomeJobOnlyEmployeeFilter;

impl EmployeeFilter for SalariedHomeJobOnlyEmployeeFilter {
    fn name(&self) -> &str {
        "Salaried, Home Job Only"
    }

    fn key(&self) -> EmployeeFilterKey {
        EmployeeFilterKey::SalariedHomeJobOnly
    }

    fn include_employee(
        &self,
        _schedule_model: &ScheduleModel,
        employee_data: &EmployeeData,
        planned_shift: &PlannedShift,
    ) -> bool {
        let Some(status) = employee_data
            .employee()
            .employee_job_status(planned_shift.job_id(), planned_shift.shift_date())
        else {
            return false;
        };

        if status.is_sub_only() {
            return false;
        }

        if !status.is_home() {
            return false;
        }

        matches!(
            status.pay_type(),
            Some(EmployeePayType::SalariedNonExempt) | Some(EmployeePayType::SalariedExempt)
        )
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, JobId, PlannedShiftId, PropertyId};
    use super::*;
    use crate::entity::employee::Employee;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_type::EmployeeType;
    use crate::entity::schedule_calc_data_set::ScheduleCalcDataSet;
    use crate::entity::work_class::WorkClass;
    use joda_rs::{LocalDate, LocalDateTime};

    fn status(
        is_home: bool,
        is_sub_only: bool,
        pay_type: Option<EmployeePayType>,
    ) -> EmployeeJobStatus {
        let status = EmployeeJobStatus::new(
            JobId::from_u128(500),
            None,
            LocalDate::of(2020, 1, 1),
            LocalDate::of(2099, 1, 1),
            is_home,
            1,
            LocalDate::of(2020, 1, 1),
            0.0,
            is_sub_only,
            0,
        );
        match pay_type {
            Some(pay_type) => status.with_pay_type(pay_type),
            None => status,
        }
    }

    fn employee_data(status: EmployeeJobStatus) -> EmployeeData {
        let employee = Employee::new(
            EmployeeId::from_u128(1),
            "Employee",
            EmployeeType::Regular,
            None,
            WorkClass::new(40.0, true),
            None,
            None,
            LocalDate::of(2000, 1, 1),
            vec![],
            vec![status],
        );
        EmployeeData::new(employee, ScheduleCalcDataSet::default(), 0)
    }

    fn shift() -> PlannedShift {
        PlannedShift::test(
            PlannedShiftId::from_u128(1),
            JobId::from_u128(500),
            LocalDate::of(2024, 1, 1),
            LocalDateTime::of(2024, 1, 1, 9, 0, 0),
            8.0,
            None,
        )
    }

    fn model() -> ScheduleModel {
        let range =
            date_range_rs::DateRange::new(LocalDate::of(2024, 1, 1), LocalDate::of(2024, 1, 1));
        let property = crate::entity::property::Property::test(PropertyId::from_u128(1), range);
        ScheduleModel::new(property, range)
    }

    #[test]
    fn includes_salaried_exempt_home_employee() {
        let data = employee_data(status(true, false, Some(EmployeePayType::SalariedExempt)));

        assert!(SalariedHomeJobOnlyEmployeeFilter.include_employee(&model(), &data, &shift()));
    }

    #[test]
    fn includes_salaried_non_exempt_home_employee() {
        let data = employee_data(status(
            true,
            false,
            Some(EmployeePayType::SalariedNonExempt),
        ));

        assert!(SalariedHomeJobOnlyEmployeeFilter.include_employee(&model(), &data, &shift()));
    }

    #[test]
    fn excludes_non_salaried_pay_type() {
        let data = employee_data(status(true, false, Some(EmployeePayType::Hourly)));

        assert!(!SalariedHomeJobOnlyEmployeeFilter.include_employee(&model(), &data, &shift()));
    }

    #[test]
    fn excludes_non_home() {
        let data = employee_data(status(false, false, Some(EmployeePayType::SalariedExempt)));

        assert!(!SalariedHomeJobOnlyEmployeeFilter.include_employee(&model(), &data, &shift()));
    }
}
