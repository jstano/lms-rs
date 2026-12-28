//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeCertification`
//! (with the `Certification` it points at).
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/hibernate/entity/EmployeeCertification.java`.
//!
//! A certification an employee holds for a span of dates. Only what the post-punch
//! rules read comes across: which certification (id and name) and the span.

use ids::CertificationId;
use joda_rs::LocalDate;

/// A certification an employee holds. `EmployeeCertification`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeCertification {
    certification_id: CertificationId,
    certification_name: String,
    start_date: LocalDate,
    end_date: LocalDate,
}

impl EmployeeCertification {
    /// Build one.
    pub fn new(
        certification_id: CertificationId,
        certification_name: impl Into<String>,
        start_date: LocalDate,
        end_date: LocalDate,
    ) -> Self {
        Self {
            certification_id,
            certification_name: certification_name.into(),
            start_date,
            end_date,
        }
    }

    /// `getCertification().getID()`.
    pub fn certification_id(&self) -> CertificationId {
        self.certification_id
    }

    /// `getCertification().getName()`.
    pub fn certification_name(&self) -> &str {
        &self.certification_name
    }

    /// `getStartDate()`.
    pub fn start_date(&self) -> LocalDate {
        self.start_date
    }

    /// `getEndDate()`.
    pub fn end_date(&self) -> LocalDate {
        self.end_date
    }
}
