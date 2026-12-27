//! Port of `com.unifocus.watson.common.enums.EmployeeAvailType`.

/// `EmployeeAvailType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmployeeAvailType {
    AvailableToWork,
    RequiredOff,
    PreferredOff,
    RotatedOff,
}

crate::coded::coded!(EmployeeAvailType {
    AvailableToWork => "AV",
    RequiredOff => "RQ",
    PreferredOff => "PF",
    RotatedOff => "RO",
});
