//! Port of `TipMakeUpRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/TipMakeUpRuleImpl.java`.
//!
//! Weekly. If the week's FLSA data shows a **positive** tip make-up (tips fell short
//! of the tip credit), writes one dollars-only RULE earning of that amount on the
//! week's end date, on the home job that day. Skipped when the week's end date is
//! closed for editing or the week has no FLSA data.
//!
//! Note is `"Rule: <rule set> - Tip Make Up"`. (Unlike `MinWageCompliance`, which
//! gets the same text from `RuleUtils.getRuleDescription`, this rule builds it
//! itself from its own config — the result is identical.)
//!
//! Java reads the earning id from `MinWageComplianceRuleConfig.EARNING_PROP`; both
//! constants are `"earning"`.

use super::PostCalcRule;
use super::config::{TIP_MAKE_UP_NAME, TipMakeUpRuleConfig};
use super::earning_for_week::add_week_dollars_earning;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::ports::{EarningTypePort, EmployeeEarningPort};
use crate::rules::rule_config::RuleConfig;
use date_range_rs::DateRange;
use std::cell::RefCell;

/// `TipMakeUpRuleImpl`.
pub struct TipMakeUpRule<T: EarningTypePort, E: EmployeeEarningPort> {
    earning_types: T,
    earnings: RefCell<E>,
}

impl<T: EarningTypePort, E: EmployeeEarningPort> TipMakeUpRule<T, E> {
    /// Build the rule over the ports it reads and writes through.
    pub fn new(earning_types: T, earnings: E) -> Self {
        Self {
            earning_types,
            earnings: RefCell::new(earnings),
        }
    }
}

impl<T: EarningTypePort, E: EmployeeEarningPort> PostCalcRule for TipMakeUpRule<T, E> {
    fn execute_weekly(
        &self,
        time_card: &mut dyn TimeCard,
        work_week: &DateRange,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) {
        let params = rule_item
            .params()
            .fixed(&TipMakeUpRuleConfig.default_values());
        let end = work_week.end_date();
        if !time_card.is_open_for_editing_on(end) {
            return;
        }
        let tip_make_up = match time_card.flsa_data_map().get(&end) {
            Some(flsa) if flsa.tip_make_up() > 0.0 => flsa.tip_make_up(),
            _ => return,
        };
        add_week_dollars_earning(
            time_card,
            work_week,
            rule_item,
            params.id_at(EARNING),
            &self.earning_types,
            &mut *self.earnings.borrow_mut(),
            tip_make_up,
            format!("Rule: {rule_set_name} - {TIP_MAKE_UP_NAME}"),
        );
    }
}

#[cfg(test)]
pub(super) mod tests {
    use ids::{EarningTypeId, EmployeeId, EmployeeJobStatusId, JobId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::earning_source::EarningSource;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::uom::UOM;
    use crate::entity::earning_type::EarningType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::flsa_data::FlsaData;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::dailyearning::fixtures::{FixedEarningType, SavedEarnings};
    use crate::rules::rule_class::RuleClass;
    use joda_rs::LocalDate;
    use std::collections::HashMap;

    pub fn d(y: i32, m: i32, day: i32) -> LocalDate {
        LocalDate::of(y, m, day)
    }
    pub fn week() -> DateRange {
        DateRange::new(d(2014, 5, 4), d(2014, 5, 10))
    }
    pub fn employee() -> Employee {
        Employee::test(
            EmployeeId::from_u128(27),
            PropertyId::from_u128(1),
            "Pat",
            vec![EmployeeJobStatus::test(
                EmployeeJobStatusId::from_u128(1),
                EmployeeId::from_u128(1),
                JobId::from_u128(19),
                d(2013, 1, 1),
                d(2015, 1, 1),
                EmployeePayType::Hourly,
                10.0,
                true,
            )],
        )
    }
    pub fn flsa(tip_make_up: f64, min_wage_make_up: f64) -> HashMap<LocalDate, FlsaData> {
        let end = week().end_date();
        HashMap::from([(
            end,
            FlsaData::new(
                end,
                0.0,
                tip_make_up,
                0.0,
                0.0,
                0.0,
                min_wage_make_up,
                0.0,
                0.0,
                0.0,
                0.0,
            ),
        )])
    }
    pub fn item(class: RuleClass, earning: &str) -> RuleItem {
        RuleItem::new(RuleItemId::from_u128(9), RuleSetId::from_u128(1), "RS item", class, rule_params! { EARNING => earning })
    }
    pub fn typed(id: EarningTypeId) -> FixedEarningType {
        FixedEarningType(EarningType::new(
            id,
            PropertyId::from_u128(1),
            "Tips",
            crate::common::enums::earn_type::EarnType::Earning,
            UOM::Dollars,
        ))
    }
    #[test]
    fn writes_the_positive_make_up_as_a_dollars_only_earning() {
        for amount in [0.01, 1.0, 55.34] {
            let saved = SavedEarnings::default();
            let rule = TipMakeUpRule::new(typed(EarningTypeId::from_u128(5)), saved.clone());
            let mut card = TimeCardData::new()
                .with_employee(employee())
                .with_flsa_data(flsa(amount, 0.0));
            let it = item(RuleClass::TipMakeUpPcr, "00000000-0000-0000-0000-000000000005");
            rule.execute_weekly(&mut card, &week(), &it, "RS");

            assert_eq!(saved.0.borrow().len(), 1);
            let e = &card.earnings()[0];
            assert_eq!(
                (e.dollars(), e.total_dollars(), e.hours(), e.rate()),
                (amount, amount, 0.0, 0.0)
            );
            assert_eq!(
                (e.earning_date(), e.pay_date()),
                (week().end_date(), Some(week().end_date()))
            );
            assert_eq!((e.earning_type_id(), e.job_id()), (EarningTypeId::from_u128(5), JobId::from_u128(19)));
            assert_eq!(e.source(), EarningSource::Rule);
            assert_eq!(e.rule_item_id(), Some(RuleItemId::from_u128(9)));
            assert_eq!(e.shift_id(), None);
            assert_eq!(e.note(), "Rule: RS - Tip Make Up");
        }
    }

    #[test]
    fn writes_nothing_for_zero_or_negative_make_up_or_no_data() {
        for amount in [0.0, -0.01, -1.0] {
            let saved = SavedEarnings::default();
            let rule = TipMakeUpRule::new(typed(EarningTypeId::from_u128(5)), saved.clone());
            let mut card = TimeCardData::new()
                .with_employee(employee())
                .with_flsa_data(flsa(amount, 0.0));
            rule.execute_weekly(
                &mut card,
                &week(),
                &item(RuleClass::TipMakeUpPcr, "00000000-0000-0000-0000-000000000005"),
                "RS",
            );
            assert!(saved.0.borrow().is_empty() && card.earnings().is_empty());
        }
        let saved = SavedEarnings::default();
        let rule = TipMakeUpRule::new(typed(EarningTypeId::from_u128(5)), saved.clone());
        let mut card = TimeCardData::new().with_employee(employee());
        rule.execute_weekly(
            &mut card,
            &week(),
            &item(RuleClass::TipMakeUpPcr, "00000000-0000-0000-0000-000000000005"),
            "RS",
        );
        assert!(saved.0.borrow().is_empty());
    }

    #[test]
    fn a_closed_week_end_writes_nothing() {
        let saved = SavedEarnings::default();
        let rule = TipMakeUpRule::new(typed(EarningTypeId::from_u128(5)), saved.clone());
        let mut card = TimeCardData::new()
            .with_employee(employee())
            .with_flsa_data(flsa(5.0, 0.0))
            .with_calculation_start_date(week().end_date().plus_days(1));
        rule.execute_weekly(
            &mut card,
            &week(),
            &item(RuleClass::TipMakeUpPcr, "00000000-0000-0000-0000-000000000005"),
            "RS",
        );
        assert!(saved.0.borrow().is_empty() && card.earnings().is_empty());
    }
}
