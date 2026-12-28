//! `RuleType::TimeOffDistribution` — three rules that spread a time-off request's
//! hours over days.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/timeoffdistribution/`,
//! configs at `.../watson/common/labor/rules/algorithm/timeoffdistribution/`.
//!
//! Each rule takes a request and appends [`TorDistribution`]s to it: one per
//! chosen day, each with its hours, the employee's home job that day, and the
//! earning type to pay it as (the request's time-off type's default earning type,
//! else the rule's `defaultEarning`). Both spreading rules first pick the
//! request's days: those whose weekday is in the rule's `dow` list (ids are Sunday
//! = 1), on which the employee is active **and** has a home job.
//!
//! No Groovy spec exists for any of the three; behaviour tests are written from the
//! Java. Java has no runner in `calcshift/rules` — the time-off subsystem drives
//! these.

pub mod config;
pub mod even_spread;
pub mod front_load;

use ids::EarningTypeId;
use crate::common::dates::translate_dow_from_iso;
use crate::common::json_ids::ints_for_key;
use crate::entity::employee::Employee;
use crate::entity::employee_time_off::EmployeeTimeOff;
use crate::entity::rule_item::RuleItem;
use crate::entity::tor_distribution::TorDistribution;
use crate::rules::algorithm::weeklyearning::config::DOW_PROP;
use crate::rules::dispatch::RuleRegistry;
use crate::rules::ports::EarningTypePort;
use crate::rules::rule_class::RuleClass;
use crate::rules::rule_type::RuleType;
use config::DEFAULT_EARNING;
use even_spread::EvenSpreadTimeOffDistributionRule;
use front_load::FrontLoadTimeOffDistributionRule;
use joda_rs::LocalDate;

/// `TimeOffDistributionRuleImpl`.
pub trait TimeOffDistributionRule {
    /// `execute(employeeTimeOff, ruleItem)`. Java reads the employee off the
    /// request (`getEmployee()`); the request here does not carry one, so it is
    /// passed alongside.
    fn execute(&self, time_off: &mut EmployeeTimeOff, employee: &Employee, rule_item: &RuleItem);
}

/// `NoTimeOffEarningDistributionRuleImpl`: does nothing.
pub struct NoTimeOffEarningDistributionRule;

impl TimeOffDistributionRule for NoTimeOffEarningDistributionRule {
    fn execute(&self, _t: &mut EmployeeTimeOff, _e: &Employee, _r: &RuleItem) {}
}

/// The days a request can be distributed over, in date order: the request's
/// weekday-selected dates on which the employee is active and has a home job.
pub(crate) fn eligible_dates(
    time_off: &EmployeeTimeOff,
    employee: &Employee,
    rule_item: &RuleItem,
    defaults: &crate::rules::params::RuleParams,
) -> Vec<LocalDate> {
    let params = rule_item.params().fixed(defaults);
    let dow_ids = ints_for_key(DOW_PROP, &params);
    time_off
        .to_date_range()
        .dates()
        .into_iter()
        .filter(|date| dow_ids.contains(&translate_dow_from_iso(date.day_of_week().value())))
        .filter(|date| employee.is_active_on_date(*date))
        .filter(|date| employee.home_employee_job_status(*date).is_some())
        .collect()
}

/// `createTORDistribution(...)`, with `getEarningType`: the type's default earning
/// type if it has one, else the rule's `defaultEarning` looked up (a miss stores
/// no type, as Java stores null). `None` when the employee has no home job that
/// day, where Java dereferences null — which [`eligible_dates`] rules out.
pub(crate) fn create_distribution(
    time_off: &EmployeeTimeOff,
    employee: &Employee,
    earning_types: &dyn EarningTypePort,
    date: LocalDate,
    hours: f64,
    default_earning_id: Option<EarningTypeId>,
) -> Option<TorDistribution> {
    let job_id = employee.home_employee_job_status(date)?.job_id();
    let earning_type_id = time_off
        .default_earning_type_id()
        .or_else(|| {
            default_earning_id
                .and_then(|id| earning_types.find_by_id(id))
                .map(|t| t.id())
        });
    Some(TorDistribution::new(date, hours, job_id, earning_type_id))
}

/// Read the `defaultEarning` parameter.
pub(crate) fn default_earning_id(
    rule_item: &RuleItem,
    defaults: &crate::rules::params::RuleParams,
) -> Option<EarningTypeId> {
    rule_item.params().fixed(defaults).id_at(DEFAULT_EARNING)
}

/// Dispatch for the three time-off-distribution rules. `RuleImplFactory`, narrowed
/// to this family.
pub struct TimeOffDistributionRegistry<T: EarningTypePort + Clone> {
    no_distribution: NoTimeOffEarningDistributionRule,
    front_load: FrontLoadTimeOffDistributionRule<T>,
    even_spread: EvenSpreadTimeOffDistributionRule<T>,
}

impl<T: EarningTypePort + Clone> TimeOffDistributionRegistry<T> {
    /// Build the rules over the earning-type port.
    pub fn new(earning_types: T) -> Self {
        Self {
            no_distribution: NoTimeOffEarningDistributionRule,
            front_load: FrontLoadTimeOffDistributionRule::new(earning_types.clone()),
            even_spread: EvenSpreadTimeOffDistributionRule::new(earning_types),
        }
    }
}

impl<T: EarningTypePort + Clone + 'static> RuleRegistry<dyn TimeOffDistributionRule>
    for TimeOffDistributionRegistry<T>
{
    fn rule_type(&self) -> RuleType {
        RuleType::TimeOffDistribution
    }

    fn rule_for(&self, rule_class: RuleClass) -> Option<&(dyn TimeOffDistributionRule + 'static)> {
        match rule_class {
            RuleClass::NoToed => Some(&self.no_distribution),
            RuleClass::FrontLoadToed => Some(&self.front_load),
            RuleClass::EvenSpreadToed => Some(&self.even_spread),
            _ => None,
        }
    }
}

#[cfg(test)]
mod registry_tests {
    use super::*;
    use crate::common::enums::uom::UOM;
    use crate::rules::algorithm::dailyearning::fixtures::{FixedEarningType, earning_type};

    #[test]
    fn every_time_off_distribution_rule_class_dispatches() {
        let registry = TimeOffDistributionRegistry::new(FixedEarningType(earning_type(UOM::Hours)));
        assert_eq!(registry.dispatchable().len(), 3);
        assert!(registry.missing().is_empty());
    }
}
