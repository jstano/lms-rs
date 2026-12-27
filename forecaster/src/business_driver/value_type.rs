//! `KBIStatType.java`. Introduced ahead of the rest of Phase 2's enum set because the Phase 1
//! formula evaluator's `calculate(date, valueType)` signature already needs it.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BusinessDriverValueType {
    Estimated,
    Forecasted,
    Adjusted,
    Actual,
}

impl BusinessDriverValueType {
    pub fn code(self) -> &'static str {
        match self {
            BusinessDriverValueType::Estimated => "EST",
            BusinessDriverValueType::Forecasted => "FST",
            BusinessDriverValueType::Adjusted => "ADJ",
            BusinessDriverValueType::Actual => "ACT",
        }
    }

    /// `KBIStatType.getStatType(code)`. Returns `None` instead of throwing
    /// `IllegalArgumentException` on an unrecognized code.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "EST" => Some(BusinessDriverValueType::Estimated),
            "FST" => Some(BusinessDriverValueType::Forecasted),
            "ADJ" => Some(BusinessDriverValueType::Adjusted),
            "ACT" => Some(BusinessDriverValueType::Actual),
            _ => None,
        }
    }
}
