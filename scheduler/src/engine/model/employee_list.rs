//! Port of `com.unifocus.watson.server.scheduler.engine.model.EmployeeList`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/model/
//! EmployeeList.java`. Id-keyed collection of `EmployeeData`; see `DATA_MODEL.md` §4.

use ids::{EmployeeId, JobId};
use crate::engine::model::employee_data::EmployeeData;
use joda_rs::LocalDate;
use std::collections::BTreeMap;

/// `EmployeeList`.
///
/// Employees are kept in ID order, so every list built from them is the same on each run, and
/// sorting by name leaves employees with the same name in ID order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EmployeeList {
    employee_data: BTreeMap<EmployeeId, EmployeeData>,
}

impl EmployeeList {
    pub fn new() -> Self {
        Self::default()
    }

    /// `addEmployeeData(EmployeeData)`.
    pub fn add_employee_data(&mut self, employee_data: EmployeeData) {
        self.employee_data
            .insert(employee_data.employee().id(), employee_data);
    }

    /// `getEmployeeData(Employee)`.
    pub fn employee_data(&self, employee_id: EmployeeId) -> Option<&EmployeeData> {
        self.employee_data.get(&employee_id)
    }

    /// `getEmployeeData(Employee)` (mutable).
    pub fn employee_data_mut(&mut self, employee_id: EmployeeId) -> Option<&mut EmployeeData> {
        self.employee_data.get_mut(&employee_id)
    }

    /// Removes and returns one employee's data, for a caller that needs simultaneous mutable
    /// access to both this `EmployeeList`'s owner (`ScheduleModel`) and the single `EmployeeData`
    /// it holds — Rust can't alias `&mut ScheduleModel` with `&mut EmployeeData` borrowed out of
    /// it, where Java's shared object graph gives `PreScheduleProcess` both for free (see
    /// `PARITY_AUDIT.md`'s finding on `PreScheduleProcess`). Pair with
    /// [`add_employee_data`](Self::add_employee_data) to put it back once the caller is done.
    pub fn take_employee_data(&mut self, employee_id: EmployeeId) -> Option<EmployeeData> {
        self.employee_data.remove(&employee_id)
    }

    /// `getEmployeeIDs()`.
    pub fn employee_ids(&self) -> impl Iterator<Item = EmployeeId> + '_ {
        self.employee_data.keys().copied()
    }

    /// `getEmployeeDataList()` — sorted by employee name, case-insensitive.
    pub fn employee_data_list(&self) -> Vec<&EmployeeData> {
        let mut list: Vec<&EmployeeData> = self.employee_data.values().collect();
        list.sort_by_key(|e| e.employee().name().to_lowercase());
        list
    }

    /// `getUnsortedEmployeeDataList()` — in ID order (see `DATA_MODEL.md` §4).
    pub fn unsorted_employee_data_list(&self) -> Vec<&EmployeeData> {
        self.employee_data.values().collect()
    }

    /// `getEmployeeDataList()` (mutable) — `SchedulePreparationService` mutates each employee's
    /// shift data in place; order doesn't affect the outcome (each employee is processed
    /// independently), so this carries no sort, unlike the read-only `employee_data_list`.
    pub fn employee_data_list_mut(&mut self) -> impl Iterator<Item = &mut EmployeeData> {
        self.employee_data.values_mut()
    }

    /// `getEmployeesWithJob(Assignment, LocalDate)`.
    pub fn employees_with_job(&self, job_id: JobId, date: LocalDate) -> Vec<&EmployeeData> {
        self.employee_data
            .values()
            .filter(|e| e.has_job_at_any_level(job_id, date))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::employee_type::EmployeeType;
    use crate::entity::schedule_calc_data_set::ScheduleCalcDataSet;
    use crate::entity::employee::Employee;
    use crate::entity::work_class::WorkClass;

    fn employee_data(id: u128, name: &str) -> EmployeeData {
        let employee = Employee::new(
            EmployeeId::from_u128(id),
            name,
            EmployeeType::Regular,
            None,
            WorkClass::new(40.0, true),
            None,
            None,
            LocalDate::of(2000, 1, 1),
            Vec::new(),
            Vec::new(),
        );
        EmployeeData::new(employee, ScheduleCalcDataSet::default(), 0)
    }

    #[test]
    fn employees_with_the_same_name_are_listed_in_id_order() {
        let mut list = EmployeeList::new();
        for id in [5, 2, 8, 1, 7, 3, 6, 4] {
            list.add_employee_data(employee_data(id, "Pat"));
        }
        list.add_employee_data(employee_data(9, "Alex"));

        let ids: Vec<EmployeeId> = list
            .employee_data_list()
            .iter()
            .map(|e| e.employee().id())
            .collect();

        assert_eq!(ids, [9, 1, 2, 3, 4, 5, 6, 7, 8].map(EmployeeId::from_u128));
    }
}
