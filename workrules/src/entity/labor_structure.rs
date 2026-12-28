//! Port of `com.unifocus.watson.server.hibernate.entity.Assignment`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/hibernate/entity/Assignment.java`.
//!
//! A job. The Java entity is 1,133 lines with 17 `@OneToMany` relations — the
//! heaviest relation graph in the model — but rules read seven fields of it:
//! identity, its property, its code, and its parent in the labour hierarchy.
//! The scheduling and standards half is untouched.
//!
//! # Resolving the parent
//!
//! Java holds `parentAssignment` as a live reference and walks it with plain
//! field access. This crate's entity graph is one-way (see `entity`), so a
//! rule that needs the parent *object* — not just its id — resolves it through
//! [`LaborStructurePort`](crate::rules::ports::LaborStructurePort), the same port
//! [`effective_hourly_pay_rate`](LaborStructure::effective_hourly_pay_rate) uses to
//! walk the chain itself.

use ids::{CertificationId, LaborStructureId, PropertyId};
use crate::entity::labor_structure_pay_rate::LaborStructurePayRate;
use crate::rules::ports::LaborStructurePort;
use joda_rs::LocalDate;

/// A job. `Assignment`.
#[derive(Debug, Clone, PartialEq)]
pub struct LaborStructure {
    id: LaborStructureId,
    property_id: PropertyId,
    name: String,
    code: String,
    parent_labor_structure_id: Option<LaborStructureId>,
    pay_rates: Vec<LaborStructurePayRate>,
    certification_ids: Vec<CertificationId>,
    abbrev: String,
    is_job: bool,
    child_ids: Vec<LaborStructureId>,
}

impl LaborStructure {
    /// Build a job.
    pub fn new(
        id: LaborStructureId,
        property_id: PropertyId,
        name: impl Into<String>,
        code: impl Into<String>,
        parent_labor_structure_id: Option<LaborStructureId>,
    ) -> Self {
        Self {
            id,
            property_id,
            name: name.into(),
            code: code.into(),
            parent_labor_structure_id,
            pay_rates: Vec::new(),
            certification_ids: Vec::new(),
            abbrev: String::new(),
            is_job: false,
            child_ids: Vec::new(),
        }
    }

    /// Set the abbreviation. `setAbbrev()`.
    #[must_use]
    pub fn with_abbrev(mut self, abbrev: impl Into<String>) -> Self {
        self.abbrev = abbrev.into();
        self
    }

    /// Mark this as being at the **job** level of the labour hierarchy
    /// (`getLevel().isJob()`): the level at which the department above it stops
    /// being part of a name shown to an employee.
    #[must_use]
    pub fn with_is_job(mut self, is_job: bool) -> Self {
        self.is_job = is_job;
        self
    }

    /// Set the ids of the labor structures directly under this one. `getAssignments()`.
    #[must_use]
    pub fn with_child_ids(mut self, child_ids: Vec<LaborStructureId>) -> Self {
        self.child_ids = child_ids;
        self
    }

    /// `isJob()`.
    pub fn is_job(&self) -> bool {
        self.is_job
    }

    /// The ids of the labor structures directly under this one. `getAssignments()`.
    pub fn child_ids(&self) -> &[LaborStructureId] {
        &self.child_ids
    }

    fn name_or_abbreviation(&self) -> &str {
        if self.abbrev.is_empty() {
            &self.name
        } else {
            &self.abbrev
        }
    }

    /// Every labor structure under this one, in Java's order: all the direct children first,
    /// then, child by child, that child's own descendants the same way.
    /// `getAssignmentsAndSubAssignments()`.
    pub fn labor_structures_and_sub_labor_structures(
        &self,
        labor_structures: &dyn LaborStructurePort,
    ) -> Vec<LaborStructure> {
        fn below(of: &LaborStructure, labor_structures: &dyn LaborStructurePort) -> Vec<LaborStructure> {
            let children: Vec<LaborStructure> = of
                .child_ids
                .iter()
                .filter_map(|id| labor_structures.find_by_id(*id))
                .collect();
            let mut all = children.clone();
            for child in &children {
                all.extend(below(child, labor_structures));
            }
            all
        }
        below(self, labor_structures)
    }

    /// The name with the path **up to the job** level, using each labor structure's abbreviation
    /// when it has one: `job\assignment\sub`. Stops at a job-level labor structure or a root.
    /// `getFullNameFromJob()`.
    pub fn full_name_from_job(&self, labor_structures: &dyn LaborStructurePort) -> String {
        let name = self.name_or_abbreviation().to_string();
        let parent = if self.is_job {
            None
        } else {
            self.parent_labor_structure_id
                .and_then(|id| labor_structures.find_by_id(id))
        };
        match parent {
            Some(parent) => format!("{}\\{name}", parent.full_name_from_job(labor_structures)),
            None => name,
        }
    }

    /// Set the certifications the job requires. `setCertifications()`.
    #[must_use]
    pub fn with_certification_ids(mut self, certification_ids: Vec<CertificationId>) -> Self {
        self.certification_ids = certification_ids;
        self
    }

    /// The ids of the certifications working this job requires.
    /// `getCertifications()`.
    pub fn certification_ids(&self) -> &[CertificationId] {
        &self.certification_ids
    }

    /// Attach the job's own dated pay rates. `setAssignmentPayRates()`.
    #[must_use]
    pub fn with_pay_rates(mut self, pay_rates: Vec<LaborStructurePayRate>) -> Self {
        self.pay_rates = pay_rates;
        self
    }

    /// `getID()`.
    pub fn id(&self) -> LaborStructureId {
        self.id
    }

    /// `getProperty().getID()`.
    ///
    /// Resolution needs this: the last fallback is the property's own rule set,
    /// reached in Java as `job.getProperty().getRuleSetForType(ruleType)`.
    pub fn property_id(&self) -> PropertyId {
        self.property_id
    }

    /// `getName()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `getCode()`.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The parent in the labour hierarchy, if this is not a top-level job.
    /// `getParentAssignment().getID()`.
    pub fn parent_labor_structure_id(&self) -> Option<LaborStructureId> {
        self.parent_labor_structure_id
    }

    /// The rate in force on a date, falling back up the parent-assignment
    /// chain when this job has none of its own. `getEffectiveHourlyPayRate(LocalDate)`.
    ///
    /// `0.0` where Java's `findEffectiveAssignmentPayRate` returns null — no
    /// rate on or before `effective_date` anywhere up the chain.
    pub fn effective_hourly_pay_rate(
        &self,
        effective_date: LocalDate,
        labor_structures: &dyn LaborStructurePort,
    ) -> f64 {
        self.effective_pay_rate(effective_date, labor_structures)
            .map_or(0.0, |rate| rate.hourly_rate())
    }

    /// The tip rate in force on a date, found the same way as the hourly rate
    /// (this job's own latest on or before the date, else up the parent chain);
    /// `0.0` if there is none. `getEffectiveTipRate(LocalDate)`.
    pub fn effective_tip_rate(
        &self,
        effective_date: LocalDate,
        labor_structures: &dyn LaborStructurePort,
    ) -> f64 {
        self.effective_pay_rate(effective_date, labor_structures)
            .map_or(0.0, |rate| rate.tip_rate())
    }

    /// `findEffectiveAssignmentPayRate(LocalDate)`.
    fn effective_pay_rate(
        &self,
        effective_date: LocalDate,
        labor_structures: &dyn LaborStructurePort,
    ) -> Option<LaborStructurePayRate> {
        let own = self
            .pay_rates
            .iter()
            .filter(|rate| rate.effective_date().is_on_or_before(effective_date))
            .max_by_key(|rate| rate.effective_date())
            .copied();

        match own {
            Some(rate) => Some(rate),
            None => {
                let parent = labor_structures.find_by_id(self.parent_labor_structure_id?)?;
                parent.effective_pay_rate(effective_date, labor_structures)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_carries_its_property_and_code() {
        let job = LaborStructure::new(LaborStructureId::from_u128(200), PropertyId::from_u128(11), "Front Desk", "FD", None);

        assert_eq!(job.id(), LaborStructureId::from_u128(200));
        assert_eq!(job.property_id(), PropertyId::from_u128(11));
        assert_eq!(job.name(), "Front Desk");
        assert_eq!(job.code(), "FD");
        assert_eq!(job.parent_labor_structure_id(), None);
    }

    #[test]
    fn a_job_may_sit_under_a_parent() {
        let job = LaborStructure::new(LaborStructureId::from_u128(201), PropertyId::from_u128(11), "Night Audit", "NA", Some(LaborStructureId::from_u128(200)));
        assert_eq!(job.parent_labor_structure_id(), Some(LaborStructureId::from_u128(200)));
    }

    struct NoLaborStructures;
    impl LaborStructurePort for NoLaborStructures {
        fn find_by_id(&self, _id: LaborStructureId) -> Option<LaborStructure> {
            None
        }
    }

    struct OneLaborStructure(LaborStructure);
    impl LaborStructurePort for OneLaborStructure {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            (self.0.id() == id).then(|| self.0.clone())
        }
    }

    #[test]
    fn the_latest_rate_on_or_before_the_date_wins() {
        let job = LaborStructure::new(LaborStructureId::from_u128(200), PropertyId::from_u128(11), "Front Desk", "FD", None).with_pay_rates(vec![
            LaborStructurePayRate::new(LocalDate::of(1999, 1, 1), 6.5),
            LaborStructurePayRate::new(LocalDate::of(2010, 1, 1), 8.0),
        ]);

        assert_eq!(
            job.effective_hourly_pay_rate(LocalDate::of(2005, 1, 1), &NoLaborStructures),
            6.5
        );
        assert_eq!(
            job.effective_hourly_pay_rate(LocalDate::of(2020, 1, 1), &NoLaborStructures),
            8.0
        );
    }

    #[test]
    fn a_job_with_no_rate_of_its_own_falls_back_to_the_parent() {
        let parent = LaborStructure::new(LaborStructureId::from_u128(100), PropertyId::from_u128(11), "Department", "DEPT", None)
            .with_pay_rates(vec![LaborStructurePayRate::new(LocalDate::of(1999, 1, 1), 6.5)]);
        let job = LaborStructure::new(LaborStructureId::from_u128(200), PropertyId::from_u128(11), "Front Desk", "FD", Some(LaborStructureId::from_u128(100)));

        assert_eq!(
            job.effective_hourly_pay_rate(LocalDate::of(2010, 1, 1), &OneLaborStructure(parent)),
            6.5
        );
    }

    #[test]
    fn no_rate_anywhere_in_the_chain_is_zero() {
        let job = LaborStructure::new(LaborStructureId::from_u128(200), PropertyId::from_u128(11), "Front Desk", "FD", None);
        assert_eq!(
            job.effective_hourly_pay_rate(LocalDate::of(2010, 1, 1), &NoLaborStructures),
            0.0
        );
    }

    #[test]
    fn a_rate_effective_after_the_date_does_not_count() {
        let job = LaborStructure::new(LaborStructureId::from_u128(200), PropertyId::from_u128(11), "Front Desk", "FD", None)
            .with_pay_rates(vec![LaborStructurePayRate::new(LocalDate::of(2020, 1, 1), 8.0)]);

        assert_eq!(
            job.effective_hourly_pay_rate(LocalDate::of(2010, 1, 1), &NoLaborStructures),
            0.0
        );
    }
}
