//! Port of `CertificationExpirationRuleImpl` (with the one method it uses of
//! `EmployeeCertificationValidator`).
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postpunch/CertificationExpirationRuleImpl.java`
//! and `.../server/labor/employee/EmployeeCertificationValidator.java`.
//!
//! On a punch of a switched-on type (`notifyOn…Punch`, **all four default on**), warns the
//! employee of certifications about to lapse: one OK-only message listing each as
//! `Your <certification> will expire on MM/dd/yyyy. Please renew it before that date …<br>`.
//!
//! A certification the employee holds is **expiring** if all of:
//! - its end date falls in the window `[punch date + startDaysUntilExpiration, punch date +
//!   stopDaysUntilExpiration]`, both inclusive;
//! - on the **window's last day** the employee holds a job status, in the **time clock's
//!   property**, for a job that requires that certification; and
//! - the employee has **no other holding of the same certification** whose dates include the
//!   day after this one ends (renewed with no gap).
//!
//! Nothing is asked if no certification is expiring. The response only dismisses the message:
//! `handleResponse` is a no-op and the offline method returns `null`.

use ids::CertificationId;
use super::config::{
    CertificationExpirationRuleConfig, NOTIFY_ON_BACK_PUNCH, NOTIFY_ON_BREAK_PUNCH,
    NOTIFY_ON_IN_PUNCH, NOTIFY_ON_OUT_PUNCH, START_DAYS_UNTIL_EXPIRATION,
    STOP_DAYS_UNTIL_EXPIRATION,
};
use super::{
    OfflinePostPunchRuleItem, PostPunchError, PostPunchResponse, PostPunchResponseDto,
    PostPunchRule, RequestForPostPunchResponse, TimekeepingEarning,
};
use crate::common::enums::uftc_punch_type::UFTCPunchType;
use crate::entity::employee::Employee;
use crate::entity::employee_certification::EmployeeCertification;
use crate::entity::punch_log::PunchLog;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::ports::{LaborStructurePort, CurrentPropertyIdPort};
use crate::rules::rule_config::RuleConfig;
use joda_rs::LocalDate;

const HTML_BREAK_TAG: &str = "<br>";

/// `CertificationExpirationRuleImpl`.
pub struct CertificationExpirationRule<A: LaborStructurePort, P: CurrentPropertyIdPort> {
    labor_structures: A,
    current_property: P,
}

/// `ResourceMgr.lookup("res_employeeCertificationExpiring", name, date)` with the
/// `MM/dd/yyyy` date.
pub fn expiring_message(certification_name: &str, end_date: LocalDate) -> String {
    format!(
        "Your {certification_name} will expire on {:02}/{:02}/{}. Please renew it before that date to avoid interruption in your work eligibility.",
        end_date.month_value(),
        end_date.day_of_month(),
        end_date.year()
    )
}

impl<A: LaborStructurePort, P: CurrentPropertyIdPort> CertificationExpirationRule<A, P> {
    /// Build the rule over the ports it reads.
    pub fn new(labor_structures: A, current_property: P) -> Self {
        Self {
            labor_structures,
            current_property,
        }
    }

    /// `hasJobStatusForCertificationOnDateInProperty`.
    fn has_job_status_for_certification(
        &self,
        employee: &Employee,
        certification_id: CertificationId,
        date: LocalDate,
    ) -> bool {
        let property_id = self.current_property.property_id();
        employee
            .active_job_statuses_for_date(date)
            .iter()
            .any(|status| {
                self.labor_structures
                    .find_by_id(status.job_id().into())
                    .is_some_and(|job| {
                        job.property_id() == property_id
                            && job.certification_ids().contains(&certification_id)
                    })
            })
    }

    /// `isExpiringCertification`.
    fn is_expiring(
        &self,
        employee: &Employee,
        cert: &EmployeeCertification,
        window: (LocalDate, LocalDate),
    ) -> bool {
        let in_window = window.0 <= cert.end_date() && cert.end_date() <= window.1;
        if !(in_window
            && self.has_job_status_for_certification(employee, cert.certification_id(), window.1))
        {
            return false;
        }
        let day_after = cert.end_date().plus_days(1);
        !employee.certifications().iter().any(|other| {
            other.certification_id() == cert.certification_id()
                && other.start_date() <= day_after
                && day_after <= other.end_date()
        })
    }

    fn should_run(punch_log: &PunchLog, params: &RuleParams) -> bool {
        match punch_log.punch_type() {
            UFTCPunchType::In => params.bool_at(NOTIFY_ON_IN_PUNCH),
            UFTCPunchType::Break => params.bool_at(NOTIFY_ON_BREAK_PUNCH),
            UFTCPunchType::Back => params.bool_at(NOTIFY_ON_BACK_PUNCH),
            UFTCPunchType::Out => params.bool_at(NOTIFY_ON_OUT_PUNCH),
            _ => false,
        }
    }
}

impl<A: LaborStructurePort, P: CurrentPropertyIdPort> PostPunchRule
    for CertificationExpirationRule<A, P>
{
    fn run_post_punch(
        &self,
        time_card: &dyn TimeCard,
        punch_log: &PunchLog,
        rule_item: &RuleItem,
    ) -> Vec<RequestForPostPunchResponse> {
        let params = rule_item
            .params()
            .fixed(&CertificationExpirationRuleConfig.default_values());
        if !Self::should_run(punch_log, &params) {
            return Vec::new();
        }
        let Some(employee) = time_card.employee() else {
            return Vec::new();
        };
        let punch_date = punch_log.punch_date_time().to_local_date();
        let window = (
            punch_date.plus_days(i64::from(params.int_at(START_DAYS_UNTIL_EXPIRATION))),
            punch_date.plus_days(i64::from(params.int_at(STOP_DAYS_UNTIL_EXPIRATION))),
        );
        let message: String = employee
            .certifications()
            .iter()
            .filter(|cert| self.is_expiring(employee, cert, window))
            .map(|cert| {
                format!(
                    "{}{HTML_BREAK_TAG}",
                    expiring_message(cert.certification_name(), cert.end_date())
                )
            })
            .collect();
        if message.is_empty() {
            return Vec::new();
        }
        vec![RequestForPostPunchResponse::new(
            punch_log.clone(),
            rule_item.id(),
            vec![PostPunchResponseDto::from_response(PostPunchResponse::Ok)],
            message,
        )]
    }

    /// A no-op: the answer only dismisses the message.
    fn handle_response(
        &self,
        _time_card: &dyn TimeCard,
        _request: &RequestForPostPunchResponse,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) -> Result<Option<TimekeepingEarning>, PostPunchError> {
        Ok(None)
    }

    /// Java returns `null`: this rule does not run offline.
    fn offline_post_punch_rule_items(
        &self,
        _rule_item: &RuleItem,
        _punch_type: UFTCPunchType,
    ) -> Option<Vec<OfflinePostPunchRuleItem>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeJobStatusId, JobId, LaborStructureId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::rule_class::RuleClass;

    const CLOCK_PROPERTY: PropertyId = PropertyId::from_u128(1);
    const JOB: JobId = JobId::from_u128(5);
    const DRIVING: CertificationId = CertificationId::from_u128(1);
    const GAMING: CertificationId = CertificationId::from_u128(2);
    const INFINITE: CertificationId = CertificationId::from_u128(3);
    const START_FORWARD: i64 = 5;
    const END_FORWARD: i64 = 10;

    struct Jobs {
        certifications: Vec<CertificationId>,
        property: PropertyId,
    }
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            (id == JOB.into()).then(|| {
                LaborStructure::new(id, self.property, "job", "J", None)
                    .with_certification_ids(self.certifications.clone())
            })
        }
    }
    struct ClockProperty;
    impl CurrentPropertyIdPort for ClockProperty {
        fn property_id(&self) -> PropertyId {
            CLOCK_PROPERTY
        }
    }

    fn today() -> LocalDate {
        LocalDate::of(2014, 5, 6)
    }
    fn punch(kind: UFTCPunchType) -> PunchLog {
        PunchLog::new(today().at_start_of_day().plus_hours(9), kind)
    }
    fn cert(id: CertificationId, name: &str, from: i64, to: i64) -> EmployeeCertification {
        EmployeeCertification::new(id, name, today().plus_days(from), today().plus_days(to))
    }
    fn certs() -> Vec<EmployeeCertification> {
        vec![
            cert(DRIVING, "drivingCertification", -60, START_FORWARD),
            cert(GAMING, "gamingCertification", -60, END_FORWARD),
            cert(INFINITE, "infiniteCertification", -60, 999),
        ]
    }
    /// The Groovy's status: active only from `start forward` to `end forward` days out.
    fn employee(certifications: Vec<EmployeeCertification>) -> Employee {
        Employee::test(
            EmployeeId::from_u128(1),
            CLOCK_PROPERTY,
            "emp",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JOB,
                today().plus_days(START_FORWARD),
                today().plus_days(END_FORWARD),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
        .with_certifications(certifications)
    }
    fn item() -> RuleItem {
        RuleItem::new(
            RuleItemId::from_u128(3),
            RuleSetId::from_u128(1),
            "ce",
            RuleClass::CertExpirationPpr,
            rule_params! {
                START_DAYS_UNTIL_EXPIRATION => "5", STOP_DAYS_UNTIL_EXPIRATION => "10",
                NOTIFY_ON_BREAK_PUNCH => "false", NOTIFY_ON_BACK_PUNCH => "false"
            },
        )
    }
    fn run(
        kind: UFTCPunchType,
        emp: Employee,
        job_certifications: Vec<CertificationId>,
        property: PropertyId,
    ) -> Vec<RequestForPostPunchResponse> {
        let card = TimeCardData::new().with_employee(emp);
        CertificationExpirationRule::new(
            Jobs {
                certifications: job_certifications,
                property,
            },
            ClockProperty,
        )
        .run_post_punch(&card, &punch(kind), &item())
    }
    fn message() -> String {
        format!(
            "{}<br>{}<br>",
            expiring_message("drivingCertification", today().plus_days(START_FORWARD)),
            expiring_message("gamingCertification", today().plus_days(END_FORWARD))
        )
    }

    // ---- java_parity_tests: CertificationExpirationRuleImplTest.groovy ----

    #[test]
    fn a_message_is_returned_when_a_certification_will_expire_within_the_configured_dates() {
        for kind in [UFTCPunchType::In, UFTCPunchType::Out] {
            let r = run(
                kind,
                employee(certs()),
                vec![DRIVING, GAMING],
                CLOCK_PROPERTY,
            );
            assert_eq!(r.len(), 1, "{kind:?}");
            assert_eq!(r[0].responses().len(), 1);
            assert_eq!(r[0].responses()[0].code(), PostPunchResponse::Ok.code());
            assert_eq!(r[0].message(), message(), "{kind:?}");
            assert_eq!(r[0].rule_item_id(), RuleItemId::from_u128(3));
        }
    }

    #[test]
    fn empty_when_the_employee_has_no_job_status_that_requires_the_certification() {
        assert!(run(UFTCPunchType::In, employee(certs()), vec![], CLOCK_PROPERTY).is_empty());
    }

    #[test]
    fn empty_when_the_punch_type_is_not_selected() {
        for kind in [UFTCPunchType::Break, UFTCPunchType::Back] {
            assert!(
                run(
                    kind,
                    employee(certs()),
                    vec![DRIVING, GAMING],
                    CLOCK_PROPERTY
                )
                .is_empty(),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn empty_when_a_certification_that_expires_is_renewed_with_no_gap() {
        let mut all = certs();
        // Driving is renewed from today to the day after the window closes; gaming from then on.
        all.push(cert(DRIVING, "drivingCertification", 0, END_FORWARD + 1));
        all.push(cert(GAMING, "gamingCertification", END_FORWARD + 1, 999));
        assert!(
            run(
                UFTCPunchType::In,
                employee(all),
                vec![DRIVING, GAMING],
                CLOCK_PROPERTY
            )
            .is_empty()
        );
    }

    #[test]
    fn handle_response_returns_nothing() {
        let rule = CertificationExpirationRule::new(
            Jobs {
                certifications: vec![],
                property: PropertyId::from_u128((1) as u128),
            },
            ClockProperty,
        );
        let request = RequestForPostPunchResponse::new(punch(UFTCPunchType::In), RuleItemId::from_u128(3), vec![], "");
        assert_eq!(
            rule.handle_response(&TimeCardData::new(), &request, &item(), "RS"),
            Ok(None)
        );
    }

    // ---- behaviour from the Java ----

    #[test]
    fn the_message_text_and_date_format() {
        assert_eq!(
            expiring_message("CPR", LocalDate::of(2014, 5, 6)),
            "Your CPR will expire on 05/06/2014. Please renew it before that date to avoid interruption in your work eligibility."
        );
    }

    #[test]
    fn a_job_in_another_property_does_not_count() {
        assert!(
            run(
                UFTCPunchType::In,
                employee(certs()),
                vec![DRIVING, GAMING],
                PropertyId::from_u128((99) as u128)
            )
            .is_empty()
        );
    }

    #[test]
    fn only_certifications_whose_end_is_in_the_window_are_listed() {
        // Driving needed, gaming not: only driving's message.
        let r = run(
            UFTCPunchType::In,
            employee(certs()),
            vec![DRIVING],
            CLOCK_PROPERTY,
        );
        assert_eq!(
            r[0].message(),
            format!(
                "{}<br>",
                expiring_message("drivingCertification", today().plus_days(START_FORWARD))
            )
        );
    }

    #[test]
    fn the_job_status_is_checked_on_the_last_day_of_the_window() {
        // A status that ends the day before the window closes does not count.
        let short = Employee::test(
            EmployeeId::from_u128(1),
            CLOCK_PROPERTY,
            "emp",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JOB,
                today().minus_days(10),
                today().plus_days(END_FORWARD - 1),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
        .with_certifications(certs());
        assert!(
            run(
                UFTCPunchType::In,
                short,
                vec![DRIVING, GAMING],
                CLOCK_PROPERTY
            )
            .is_empty()
        );
    }

    #[test]
    fn a_renewal_with_a_gap_does_not_suppress_the_warning() {
        let mut all = certs();
        // Renewal starts two days after driving ends: the day after is uncovered.
        all.push(cert(
            DRIVING,
            "drivingCertification",
            START_FORWARD + 2,
            999,
        ));
        let r = run(
            UFTCPunchType::In,
            employee(all),
            vec![DRIVING],
            CLOCK_PROPERTY,
        );
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn all_four_punch_types_are_on_by_default() {
        let card = TimeCardData::new().with_employee(employee(certs()));
        let bare = RuleItem::new(
            RuleItemId::from_u128(3),
            RuleSetId::from_u128(1),
            "ce",
            RuleClass::CertExpirationPpr,
            rule_params! { START_DAYS_UNTIL_EXPIRATION => "5", STOP_DAYS_UNTIL_EXPIRATION => "10" },
        );
        let rule = CertificationExpirationRule::new(
            Jobs {
                certifications: vec![DRIVING],
                property: PropertyId::from_u128((1) as u128),
            },
            ClockProperty,
        );
        for kind in [
            UFTCPunchType::In,
            UFTCPunchType::Out,
            UFTCPunchType::Break,
            UFTCPunchType::Back,
        ] {
            assert_eq!(
                rule.run_post_punch(&card, &punch(kind), &bare).len(),
                1,
                "{kind:?}"
            );
        }
        assert!(
            rule.run_post_punch(&card, &punch(UFTCPunchType::Tips), &bare)
                .is_empty()
        );
    }
}
