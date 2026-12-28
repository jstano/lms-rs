//! Port of `MinWageComplianceRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/MinWageComplianceRuleImpl.java`.
//!
//! Weekly. If the week's FLSA data carries a **non-zero** minimum-wage make-up
//! (positive or negative), writes one dollars-only RULE earning of that amount on
//! the week's end date, on the home job that day. Skipped when the end date is
//! closed for editing or the week has no FLSA data.
//!
//! Note is `RuleUtils.getRuleDescription`: `"Rule: <rule set> - Minimum Wage Compliance"`.
//!
//! Differs from [`TipMakeUpRule`](super::tip_make_up::TipMakeUpRule) in the
//! trigger: tip make-up must be `> 0`, this is `!= 0`, so a negative figure is
//! written here as a negative earning.

use super::PostCalcRule;
use super::config::{MIN_WAGE_COMPLIANCE_NAME, MinWageComplianceRuleConfig};
use super::earning_for_week::add_week_dollars_earning;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::ports::{EarningTypePort, EmployeeEarningPort};
use crate::rules::rule_config::RuleConfig;
use date_range_rs::DateRange;
use std::cell::RefCell;

/// `MinWageComplianceRuleImpl`.
pub struct MinWageComplianceRule<T: EarningTypePort, E: EmployeeEarningPort> {
    earning_types: T,
    earnings: RefCell<E>,
}

impl<T: EarningTypePort, E: EmployeeEarningPort> MinWageComplianceRule<T, E> {
    /// Build the rule over the ports it reads and writes through.
    pub fn new(earning_types: T, earnings: E) -> Self {
        Self {
            earning_types,
            earnings: RefCell::new(earnings),
        }
    }
}

impl<T: EarningTypePort, E: EmployeeEarningPort> PostCalcRule for MinWageComplianceRule<T, E> {
    fn execute_weekly(
        &self,
        time_card: &mut dyn TimeCard,
        work_week: &DateRange,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) {
        let params = rule_item
            .params()
            .fixed(&MinWageComplianceRuleConfig.default_values());
        let end = work_week.end_date();
        if !time_card.is_open_for_editing_on(end) {
            return;
        }
        let owed = time_card
            .flsa_data_map()
            .get(&end)
            .map_or(0.0, |flsa| flsa.min_wage_make_up());
        if owed == 0.0 {
            return;
        }
        add_week_dollars_earning(
            time_card,
            work_week,
            rule_item,
            params.id_at(EARNING),
            &self.earning_types,
            &mut *self.earnings.borrow_mut(),
            owed,
            format!("Rule: {rule_set_name} - {MIN_WAGE_COMPLIANCE_NAME}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, JobId, RuleItemId};
    use super::super::tip_make_up::tests::{employee, flsa, item, typed, week};
    use super::*;
    use crate::common::enums::earning_source::EarningSource;
    use crate::entity::time_card::TimeCardData;
    use crate::rules::algorithm::dailyearning::fixtures::SavedEarnings;
    use crate::rules::rule_class::RuleClass;

    fn run(make_up: f64, card: TimeCardData) -> (TimeCardData, SavedEarnings) {
        let saved = SavedEarnings::default();
        let rule = MinWageComplianceRule::new(typed(EarningTypeId::from_u128(5)), saved.clone());
        let mut card = card
            .with_employee(employee())
            .with_flsa_data(flsa(0.0, make_up));
        rule.execute_weekly(
            &mut card,
            &week(),
            &item(RuleClass::MinWageCompliancePcr, "00000000-0000-0000-0000-000000000005"),
            "RS",
        );
        (card, saved)
    }

    // ---- java_parity_tests: MinWageComplianceRuleImplTest.groovy ----

    #[test]
    fn should_not_create_if_there_is_no_flsa_data() {
        let saved = SavedEarnings::default();
        let rule = MinWageComplianceRule::new(typed(EarningTypeId::from_u128(5)), saved.clone());
        let mut card = TimeCardData::new().with_employee(employee());
        rule.execute_weekly(
            &mut card,
            &week(),
            &item(RuleClass::MinWageCompliancePcr, "00000000-0000-0000-0000-000000000005"),
            "RS",
        );
        assert!(saved.0.borrow().is_empty() && card.earnings().is_empty());
    }

    #[test]
    fn should_not_create_if_min_wage_makeup_is_zero() {
        let (card, saved) = run(0.0, TimeCardData::new());
        assert!(saved.0.borrow().is_empty() && card.earnings().is_empty());
    }

    #[test]
    fn should_not_create_if_period_end_date_is_closed() {
        let closed =
            TimeCardData::new().with_calculation_start_date(week().end_date().plus_days(1));
        let (card, saved) = run(55.56, closed);
        assert!(saved.0.borrow().is_empty() && card.earnings().is_empty());
    }

    #[test]
    fn should_create_the_proper_earning_if_there_is_min_wage_makeup() {
        for amount in [55.34, 121.8] {
            let (card, saved) = run(amount, TimeCardData::new());
            assert_eq!(saved.0.borrow().len(), 1);
            assert_eq!(card.earnings().len(), 1);
            let e = &card.earnings()[0];
            assert_eq!(
                (e.total_dollars(), e.dollars(), e.hours(), e.rate()),
                (amount, amount, 0.0, 0.0)
            );
            assert_eq!(
                (e.earning_date(), e.pay_date()),
                (week().end_date(), Some(week().end_date()))
            );
            assert_eq!((e.earning_type_id(), e.job_id()), (EarningTypeId::from_u128(5), JobId::from_u128(19)));
            assert_eq!(e.source(), EarningSource::Rule);
            assert_eq!((e.rule_item_id(), e.shift_id()), (Some(RuleItemId::from_u128(9)), None));
            assert_eq!(e.note(), "Rule: RS - Minimum Wage Compliance");
        }
    }

    // ---- behaviour from the Java ----

    /// `!= 0.0`, not `> 0.0`: a negative make-up is written as a negative earning.
    #[test]
    fn a_negative_make_up_is_written_as_a_negative_earning() {
        let (card, _) = run(-12.5, TimeCardData::new());
        assert_eq!(card.earnings()[0].total_dollars(), -12.5);
    }
}
