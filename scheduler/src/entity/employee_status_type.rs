//! Port of `com.unifocus.watson.common.enums.EmployeeStatusType`.

/// `EmployeeStatusType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmployeeStatusType {
    Active,
    LeaveOfAbsence,
    Rehire,
    Terminated,
    Transferred,
}

crate::coded::coded!(EmployeeStatusType {
    Active => "A",
    LeaveOfAbsence => "L",
    Rehire => "R",
    Terminated => "T",
    Transferred => "F",
});
