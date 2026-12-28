//! Port of `FrontLoadTimeOffDistributionRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/timeoffdistribution/FrontLoadTimeOffDistributionRuleImpl.java`.
//!
//! Fills the eligible days **from the front**: each day takes the smaller of
//! `maxHrsPaid` and what is left, until the request is used up. The **last**
//! eligible day takes everything left, ignoring the cap, so the whole request is
//! always placed (a request longer than `days × maxHrsPaid` overloads its last day).
//! A day that would get no hours gets no distribution, and the loop stops once
//! nothing is left.

use super::config::FrontLoadTimeOffDistributionRuleConfig;
use super::{TimeOffDistributionRule, create_distribution, default_earning_id, eligible_dates};
use crate::entity::employee::Employee;
use crate::entity::employee_time_off::EmployeeTimeOff;
use crate::entity::rule_item::RuleItem;
use crate::rules::algorithm::dailyearning::config::MAX_HRS_PAID;
use crate::rules::ports::EarningTypePort;
use crate::rules::rule_config::RuleConfig;

/// `FrontLoadTimeOffDistributionRuleImpl`.
pub struct FrontLoadTimeOffDistributionRule<T: EarningTypePort> {
    earning_types: T,
}

impl<T: EarningTypePort> FrontLoadTimeOffDistributionRule<T> {
    /// Build the rule over the earning-type port.
    pub fn new(earning_types: T) -> Self {
        Self { earning_types }
    }
}

impl<T: EarningTypePort> TimeOffDistributionRule for FrontLoadTimeOffDistributionRule<T> {
    fn execute(&self, time_off: &mut EmployeeTimeOff, employee: &Employee, rule_item: &RuleItem) {
        let defaults = FrontLoadTimeOffDistributionRuleConfig.default_values();
        let max_per_day = rule_item.params().fixed(&defaults).double_at(MAX_HRS_PAID);
        let earning_id = default_earning_id(rule_item, &defaults);
        let dates = eligible_dates(time_off, employee, rule_item, &defaults);

        let mut hours_left = time_off.hours_requested();
        let mut distributions = Vec::new();
        for (i, &date) in dates.iter().enumerate() {
            if hours_left <= 0.0 {
                break;
            }
            let is_last = i == dates.len() - 1;
            let hours = if is_last {
                hours_left
            } else {
                max_per_day.min(hours_left).max(0.0)
            };
            if hours > 0.0
                && let Some(distribution) = create_distribution(
                    time_off,
                    employee,
                    &self.earning_types,
                    date,
                    hours,
                    earning_id,
                )
            {
                distributions.push(distribution);
            }
            hours_left -= hours;
        }
        time_off.add_tor_distributions(distributions);
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, JobId, RuleItemId, RuleSetId};
    use super::super::even_spread::tests::{d, employee, request, types};
    use super::*;
    use crate::rule_params;
    use crate::rules::algorithm::timeoffdistribution::config::DEFAULT_EARNING;
    use crate::rules::algorithm::weeklyearning::config::DOW_PROP;
    use crate::rules::rule_class::RuleClass;

    fn item(extra: &[(&str, &str)]) -> RuleItem {
        let mut p = rule_params! { DEFAULT_EARNING => "00000000-0000-0000-0000-000000000007" };
        for (k, v) in extra {
            p.set(*k, *v);
        }
        RuleItem::new(RuleItemId::from_u128(1), RuleSetId::from_u128(1), "toed", RuleClass::FrontLoadToed, p)
    }
    fn run(mut r: EmployeeTimeOff, extra: &[(&str, &str)]) -> EmployeeTimeOff {
        FrontLoadTimeOffDistributionRule::new(types()).execute(&mut r, &employee(), &item(extra));
        r
    }
    fn hours(r: &EmployeeTimeOff) -> Vec<f64> {
        r.tor_distributions().iter().map(|t| t.hours()).collect()
    }

    #[test]
    fn days_fill_to_the_cap_from_the_front_and_stop_when_the_hours_run_out() {
        // 20 h at 8 h/day over Mon-Fri: 8, 8, 4 then nothing.
        let r = run(request(5, 9, 20.0), &[]);
        assert_eq!(hours(&r), vec![8.0, 8.0, 4.0]);
        let dates: Vec<_> = r.tor_distributions().iter().map(|t| t.date()).collect();
        assert_eq!(dates, vec![d(5), d(6), d(7)]);
        assert_eq!(r.tor_distributions()[0].earning_type_id(), Some(EarningTypeId::from_u128(7)));
        assert_eq!(r.tor_distributions()[0].job_id(), JobId::from_u128(19));
    }

    #[test]
    fn the_last_eligible_day_takes_everything_left_ignoring_the_cap() {
        // 50 h over Mon-Fri at 8 h: 8, 8, 8, 8, then the last day gets the remaining 18.
        let r = run(request(5, 9, 50.0), &[]);
        assert_eq!(hours(&r), vec![8.0, 8.0, 8.0, 8.0, 18.0]);
    }

    #[test]
    fn the_cap_is_a_parameter() {
        let r = run(request(5, 9, 10.0), &[(MAX_HRS_PAID, "4")]);
        assert_eq!(hours(&r), vec![4.0, 4.0, 2.0]);
    }

    #[test]
    fn only_selected_weekdays_count_and_the_last_selected_day_is_the_last() {
        // Mon and Wed only (ids 2, 4): 10 h at the default cap: 8 then the remaining 2 on the last day.
        let r = run(request(5, 11, 10.0), &[(DOW_PROP, "[2,4]")]);
        assert_eq!(hours(&r), vec![8.0, 2.0]);
        // One selected day: it takes all, however many hours.
        let one = run(request(5, 11, 30.0), &[(DOW_PROP, "[2]")]);
        assert_eq!(hours(&one), vec![30.0]);
    }

    #[test]
    fn a_non_positive_cap_gives_the_whole_request_to_the_last_day() {
        let r = run(request(5, 9, 10.0), &[(MAX_HRS_PAID, "0")]);
        assert_eq!(hours(&r), vec![10.0]);
        assert_eq!(r.tor_distributions()[0].date(), d(9));
    }

    #[test]
    fn nothing_without_hours_or_days() {
        assert!(run(request(5, 9, 0.0), &[]).tor_distributions().is_empty());
        assert!(
            run(request(5, 9, 8.0), &[(DOW_PROP, "[]")])
                .tor_distributions()
                .is_empty()
        );
    }
}
