//! Port of `com.unifocus.watson.common.enums.EmployeePayType`.

/// `EmployeePayType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmployeePayType {
    Hourly,
    Piece,
    SalariedExempt,
    SalariedNonExempt,
    Contract,
}

crate::coded::coded!(EmployeePayType {
    Hourly => "H",
    Piece => "P",
    SalariedExempt => "S",
    SalariedNonExempt => "N",
    Contract => "C",
});
