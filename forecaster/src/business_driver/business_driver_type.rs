//! `KBIType.java` — selects which `BusinessDriver` variant a row deserializes into.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BusinessDriverType {
    Input,
    Calculated,
    Statistical,
    PercentOfBase,
}

impl BusinessDriverType {
    pub fn code(self) -> &'static str {
        match self {
            BusinessDriverType::Input => "I",
            BusinessDriverType::Calculated => "C",
            BusinessDriverType::Statistical => "S",
            BusinessDriverType::PercentOfBase => "P",
        }
    }

    /// `KBIType.getKBIType(code)`. Returns `None` instead of throwing
    /// `IllegalArgumentException` on an unrecognized code.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "I" => Some(BusinessDriverType::Input),
            "C" => Some(BusinessDriverType::Calculated),
            "S" => Some(BusinessDriverType::Statistical),
            "P" => Some(BusinessDriverType::PercentOfBase),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_code() {
        for t in [
            BusinessDriverType::Input,
            BusinessDriverType::Calculated,
            BusinessDriverType::Statistical,
            BusinessDriverType::PercentOfBase,
        ] {
            assert_eq!(BusinessDriverType::from_code(t.code()), Some(t));
        }
    }

    #[test]
    fn unknown_code_is_none() {
        assert_eq!(BusinessDriverType::from_code("X"), None);
    }
}
