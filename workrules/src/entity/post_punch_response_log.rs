//! Port of `com.unifocus.watson.server.hibernate.entity.PostPunchResponseLog`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/hibernate/entity/PostPunchResponseLog.java`.
//!
//! The record of an employee's answer to a post-punch question, kept so a rule can
//! tell later whether they already answered it today. Only the answer comes across.

/// An answered post-punch question. `PostPunchResponseLog`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostPunchResponseLog {
    response: String,
}

impl PostPunchResponseLog {
    /// Build one from the answer's text (as stored, e.g. `"No"`).
    pub fn new(response: impl Into<String>) -> Self {
        Self {
            response: response.into(),
        }
    }

    /// `getResponse()`: the answer as stored.
    pub fn response(&self) -> &str {
        &self.response
    }
}
