//! Failures the forecaster engine can report.
//!
//! Replaces `KBIComputeException` (carries a business driver code + message), `InvalidDateException`, and
//! `DataAccessException` with a single crate-wide enum, following `planner`'s `GenerationError`
//! precedent (`planner/src/workcontent/generators/error.rs`).

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForecasterError {
    /// `KBIComputeException` — carries the business driver code of the formula being evaluated when the
    /// failure occurred, plus a message.
    BusinessDriverCompute { business_driver_code: String, message: String },

    /// `InvalidDateException`.
    InvalidDate { message: String },

    /// `DataAccessException`, surfaced through the I/O port traits (Phase 3).
    DataAccess { message: String },
}

impl fmt::Display for ForecasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BusinessDriverCompute { business_driver_code, message } => {
                write!(f, "Business driver compute error for {business_driver_code}: {message}")
            }
            Self::InvalidDate { message } => write!(f, "invalid date: {message}"),
            Self::DataAccess { message } => write!(f, "data access error: {message}"),
        }
    }
}

impl std::error::Error for ForecasterError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_describe_themselves() {
        assert_eq!(
            ForecasterError::BusinessDriverCompute {
                business_driver_code: "ROOMS".to_string(),
                message: "unable to find the business driver in the database".to_string(),
            }
            .to_string(),
            "Business driver compute error for ROOMS: unable to find the business driver in the database"
        );
    }
}
