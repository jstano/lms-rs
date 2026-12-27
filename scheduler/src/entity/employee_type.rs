//! Port of `com.unifocus.watson.common.enums.EmployeeType`.

/// `EmployeeType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmployeeType {
    Permanent,
    Regular,
    Salaried,
    Supervisor,
    Variable,
}

crate::coded::coded!(EmployeeType {
    Permanent => "P",
    Regular => "R",
    Salaried => "S",
    Supervisor => "U",
    Variable => "V",
});

impl EmployeeType {
    /// `EmployeeType.getEmployeeTypeSortOrder()` — the tie-break order
    /// `EmployeeTypeComparator` indexes into.
    pub fn sort_order() -> &'static [EmployeeType] {
        &[
            EmployeeType::Salaried,
            EmployeeType::Permanent,
            EmployeeType::Regular,
            EmployeeType::Supervisor,
            EmployeeType::Variable,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_order_matches_java() {
        let codes: Vec<&str> = EmployeeType::sort_order().iter().map(|t| t.code()).collect();
        assert_eq!(codes, ["S", "P", "R", "U", "V"]);
    }
}
