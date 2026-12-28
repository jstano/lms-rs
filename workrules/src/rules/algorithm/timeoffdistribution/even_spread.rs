//! Port of `EvenSpreadTimeOffDistributionRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/timeoffdistribution/EvenSpreadTimeOffDistributionRuleImpl.java`.
//!
//! Splits the requested hours **evenly** over the eligible days (see the module
//! docs): `round_hours(requested ÷ days)` on each, then the **last** day takes the
//! rounding remainder, `round_hours(last + requested − sum)`, so the total always
//! equals the request. Writes nothing if there are no eligible days or no hours
//! requested. Unlike `FrontLoad` there is no per-day cap.

use super::config::EvenSpreadTimeOffDistributionRuleConfig;
use super::{TimeOffDistributionRule, create_distribution, default_earning_id, eligible_dates};
use crate::common::numbers::round_hours;
use crate::entity::employee::Employee;
use crate::entity::employee_time_off::EmployeeTimeOff;
use crate::entity::rule_item::RuleItem;
use crate::rules::ports::EarningTypePort;
use crate::rules::rule_config::RuleConfig;

/// `EvenSpreadTimeOffDistributionRuleImpl`.
pub struct EvenSpreadTimeOffDistributionRule<T: EarningTypePort> {
    earning_types: T,
}

impl<T: EarningTypePort> EvenSpreadTimeOffDistributionRule<T> {
    /// Build the rule over the earning-type port.
    pub fn new(earning_types: T) -> Self {
        Self { earning_types }
    }
}

impl<T: EarningTypePort> TimeOffDistributionRule for EvenSpreadTimeOffDistributionRule<T> {
    fn execute(&self, time_off: &mut EmployeeTimeOff, employee: &Employee, rule_item: &RuleItem) {
        let defaults = EvenSpreadTimeOffDistributionRuleConfig.default_values();
        let dates = eligible_dates(time_off, employee, rule_item, &defaults);
        let requested = time_off.hours_requested();
        if dates.is_empty() || requested <= 0.0 {
            return;
        }
        let per_day = round_hours(requested / dates.len() as f64);
        let earning_id = default_earning_id(rule_item, &defaults);
        let mut distributions: Vec<_> = dates
            .iter()
            .filter_map(|&date| {
                create_distribution(
                    time_off,
                    employee,
                    &self.earning_types,
                    date,
                    per_day,
                    earning_id,
                )
            })
            .collect();
        let distributed: f64 = distributions.iter().map(|d| d.hours()).sum();
        if let Some(last) = distributions.last_mut() {
            last.set_hours(round_hours(last.hours() + requested - distributed));
        }
        time_off.add_tor_distributions(distributions);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use ids::{EarningTypeId, EmployeeId, EmployeeJobStatusId, JobId, PropertyId, RuleItemId, RuleSetId, TimeOffTypeId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::employee_status_type::EmployeeStatusType;
    use crate::common::enums::time_off_status::TimeOffStatus;
    use crate::common::enums::uom::UOM;
    use crate::entity::earning_type::EarningType;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_status::EmployeeStatus;
    use crate::rule_params;
    use crate::rules::algorithm::dailyearning::fixtures::FixedEarningType;
    use crate::rules::algorithm::timeoffdistribution::config::DEFAULT_EARNING;
    use crate::rules::algorithm::weeklyearning::config::DOW_PROP;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::{LocalDate, LocalDateTime};

    pub fn d(day: i32) -> LocalDate {
        LocalDate::of(2014, 5, day) // 5 May 2014 is a Monday
    }
    pub fn request(from: i32, to: i32, hours: f64) -> EmployeeTimeOff {
        EmployeeTimeOff::new(
            LocalDateTime::of(2014, 5, from, 0, 0, 0),
            LocalDateTime::of(2014, 5, to, 0, 0, 0),
            TimeOffStatus::Approved,
            TimeOffTypeId::from_u128(1),
        )
        .with_hours_requested(hours)
    }
    pub fn employee() -> Employee {
        Employee::test(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JobId::from_u128(19),
                d(1).minus_years(1),
                d(1).plus_years(1),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
        .with_statuses(vec![EmployeeStatus::new(
            d(1).minus_years(1),
            d(1).plus_years(1),
            EmployeeStatusType::Active,
        )])
    }
    pub fn types() -> FixedEarningType {
        FixedEarningType(EarningType::new(
            EarningTypeId::from_u128(7),
            PropertyId::from_u128(1),
            "PTO",
            crate::common::enums::earn_type::EarnType::Regular,
            UOM::Hours,
        ))
    }
    pub fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p = rule_params! { DEFAULT_EARNING => "00000000-0000-0000-0000-000000000007" };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(1), RuleSetId::from_u128(1), "toed", RuleClass::EvenSpreadToed, p)
    }
    fn run(mut r: EmployeeTimeOff, extra: &[(&str, &str)]) -> EmployeeTimeOff {
        EvenSpreadTimeOffDistributionRule::new(types()).execute(&mut r, &employee(), &item(extra));
        r
    }
    fn hours(r: &EmployeeTimeOff) -> Vec<f64> {
        r.tor_distributions().iter().map(|t| t.hours()).collect()
    }

    #[test]
    fn hours_split_evenly_over_every_day_by_default() {
        let r = run(request(5, 9, 40.0), &[]);
        assert_eq!(hours(&r), vec![8.0; 5]);
        let first = &r.tor_distributions()[0];
        assert_eq!(
            (first.date(), first.job_id(), first.earning_type_id()),
            (d(5), JobId::from_u128(19), Some(EarningTypeId::from_u128(7)))
        );
    }

    #[test]
    fn the_last_day_absorbs_the_rounding_remainder() {
        // 10 h over 3 days: 3.33 each = 9.99, last becomes 3.34.
        let r = run(request(5, 7, 10.0), &[]);
        assert_eq!(hours(&r), vec![3.33, 3.33, 3.34]);
    }

    #[test]
    fn only_the_selected_weekdays_are_used() {
        // Sunday-based ids: Monday = 2, Wednesday = 4. 5-11 May is Mon-Sun.
        let r = run(request(5, 11, 16.0), &[(DOW_PROP, "[2,4]")]);
        let dates: Vec<_> = r.tor_distributions().iter().map(|t| t.date()).collect();
        assert_eq!(dates, vec![d(5), d(7)]);
        assert_eq!(hours(&r), vec![8.0, 8.0]);
    }

    #[test]
    fn days_the_employee_is_not_active_or_has_no_home_job_are_skipped() {
        // Active only from the 7th.
        let late = employee().with_statuses(vec![EmployeeStatus::new(
            d(7),
            d(1).plus_years(1),
            EmployeeStatusType::Active,
        )]);
        let mut r = request(5, 9, 15.0);
        EvenSpreadTimeOffDistributionRule::new(types()).execute(&mut r, &late, &item(&[]));
        assert_eq!(r.tor_distributions().len(), 3);
        assert_eq!(r.tor_distributions()[0].date(), d(7));
        // No home job at all: nothing, though the employee is active.
        let no_job = Employee::test(EmployeeId::from_u128(1), PropertyId::from_u128(1), "Pat", vec![]).with_statuses(vec![EmployeeStatus::new(
            d(1).minus_years(1),
            d(1).plus_years(1),
            EmployeeStatusType::Active,
        )]);
        let mut r = request(5, 9, 15.0);
        EvenSpreadTimeOffDistributionRule::new(types()).execute(&mut r, &no_job, &item(&[]));
        assert!(r.tor_distributions().is_empty());
    }

    #[test]
    fn nothing_without_hours_or_eligible_days() {
        assert!(run(request(5, 9, 0.0), &[]).tor_distributions().is_empty());
        assert!(run(request(5, 9, -4.0), &[]).tor_distributions().is_empty());
        assert!(
            run(request(5, 9, 8.0), &[(DOW_PROP, "[]")])
                .tor_distributions()
                .is_empty()
        );
    }

    #[test]
    fn the_types_default_earning_wins_over_the_rules() {
        let r = run(
            request(5, 5, 8.0).with_default_earning_type_id(Some(EarningTypeId::from_u128(99))),
            &[],
        );
        assert_eq!(r.tor_distributions()[0].earning_type_id(), Some(EarningTypeId::from_u128(99)));
    }

    #[test]
    fn an_unresolvable_default_earning_stores_no_type() {
        struct None_;
        impl EarningTypePort for None_ {
            fn find_by_id(&self, _id: EarningTypeId) -> Option<EarningType> {
                None
            }
        }
        let mut r = request(5, 5, 8.0);
        EvenSpreadTimeOffDistributionRule::new(None_).execute(&mut r, &employee(), &item(&[]));
        assert_eq!(r.tor_distributions()[0].earning_type_id(), None);
    }

    #[test]
    fn existing_distributions_are_kept_and_added_to() {
        let mut r = request(5, 5, 8.0);
        let rule = EvenSpreadTimeOffDistributionRule::new(types());
        rule.execute(&mut r, &employee(), &item(&[]));
        rule.execute(&mut r, &employee(), &item(&[]));
        assert_eq!(r.tor_distributions().len(), 2);
    }
}
