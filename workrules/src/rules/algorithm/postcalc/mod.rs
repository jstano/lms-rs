//! `RuleType::PostCalc` — rules that run after the calculation has finished.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/`,
//! configs at `.../watson/common/labor/rules/algorithm/postcalc/`, runner at
//! `.../server/labor/calcshift/rules/PostCalcRunner.java`.
//!
//! # Four stages, one marker
//!
//! Java's `PostCalcRuleImpl` is an empty marker; each rule implements exactly one
//! of four sub-interfaces — `ShiftPostCalcRuleImpl`, `DailyPostCalcRuleImpl`,
//! `WeeklyPostCalcRuleImpl`, `PayPeriodPostCalcRuleImpl` — and the runner picks
//! rules per stage with `instanceof`. Here [`PostCalcRule`] carries one method per
//! stage, each defaulting to "do nothing"; a rule overrides the one it is. The
//! runner calls only the stage it is on, which is the same filter.
//!
//! # Slices
//!
//! Slice 1: the two weekly rules that turn FLSA make-up figures into earnings —
//! [`tip_make_up`] and [`min_wage_compliance`].
//!
//! Slice 2: the pay-period stage and [`guaranteed_hours_in_pay_period`].
//!
//! Slice 3: the shift stage and [`premium_hours_rounding`].
//!
//! Slice 4: [`contract_guarantee`] (pay-period stage).
//!
//! Slice 5: the daily stage and the two break-period-penalty rules,
//! [`break_period_penalty`] (per shift) and [`break_period_penalty_group_by_day`].

pub mod approve_by_schedule;
pub mod break_penalty_common;
pub mod break_period_penalty;
pub mod break_period_penalty_group_by_day;
pub mod config;
pub mod contract_guarantee;
pub mod earning_for_week;
pub mod guaranteed_hours_in_pay_period;
pub mod min_wage_compliance;
pub mod premium_hours_rounding;
pub mod tip_make_up;

use crate::entity::employee_shift::EmployeeShift;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::dispatch::RuleRegistry;
use crate::rules::ports::{
    LaborStructurePort, CurrentDateTimePort, CurrentUserPort, EarningTypePort, EmployeeEarningPort,
    MinWagePort, PropertyDataPort, PropertyPort,
};
use crate::rules::rule_class::RuleClass;
use crate::rules::rule_type::RuleType;
use date_range_rs::DateRange;
use joda_rs::LocalDate;

/// `PostCalcRuleImpl` and its four stage interfaces.
pub trait PostCalcRule {
    /// `ShiftPostCalcRuleImpl.execute(shift, timeCard, ruleItem)`.
    ///
    /// Both the shift and the card are mutable: rounding changes the shift, the
    /// penalty rules add earnings to the card. Java hands the same live shift to
    /// both, so the runner (slice 6) takes the shift out of the card, runs the
    /// rule on it and puts it back; rules must therefore identify "this shift"
    /// by id, never by position in the card's list. `rule_set_name` is
    /// `ruleItem.getRuleSet().getName()`, for the note.
    fn execute_shift(
        &self,
        _shift: &mut EmployeeShift,
        _time_card: &mut dyn TimeCard,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) {
    }

    /// `DailyPostCalcRuleImpl.execute(date, timeCard, ruleItem)`.
    fn execute_daily(
        &self,
        _date: LocalDate,
        _time_card: &mut dyn TimeCard,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) {
    }

    /// `WeeklyPostCalcRuleImpl.execute(timeCard, workWeek, ruleItem)`.
    /// `rule_set_name` is `ruleItem.getRuleSet().getName()`, for the note.
    fn execute_weekly(
        &self,
        _time_card: &mut dyn TimeCard,
        _work_week: &DateRange,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) {
    }

    /// `PayPeriodPostCalcRuleImpl.execute(timeCard, payPeriod, ruleItem)`.
    /// `rule_set_name` is `ruleItem.getRuleSet().getName()`, for the note.
    fn execute_pay_period(
        &self,
        _time_card: &mut dyn TimeCard,
        _pay_period: &DateRange,
        _rule_item: &RuleItem,
        _rule_set_name: &str,
    ) {
    }
}

/// Dispatch for the eight post-calc rules. `RuleImplFactory`, narrowed to this family.
///
/// Every rule owns its ports, so the ones several rules share — earning types and
/// the earning writer (six rules each), minimum wage and the property (two each) —
/// must be `Clone`, in practice a cheap handle onto the same store.
pub struct PostCalcRegistry<T, E, M, A, P, D, C, U>
where
    T: EarningTypePort,
    E: EmployeeEarningPort,
    M: MinWagePort,
    A: LaborStructurePort,
    P: PropertyPort,
    D: PropertyDataPort,
    C: CurrentDateTimePort,
    U: CurrentUserPort,
{
    approve_by_schedule: approve_by_schedule::ApproveByScheduleRule<U>,
    min_wage_compliance: min_wage_compliance::MinWageComplianceRule<T, E>,
    tip_make_up: tip_make_up::TipMakeUpRule<T, E>,
    contract_guarantee: contract_guarantee::ContractGuaranteePostCalcRule<T, E, A>,
    break_period_penalty: break_period_penalty::BreakPeriodPenaltyPostCalcRule<T, E, M, P, D>,
    break_period_penalty_group_by_day:
        break_period_penalty_group_by_day::BreakPeriodPenaltyGroupByDayPostCalcRule<T, E, M, P, C>,
    guaranteed_hours: guaranteed_hours_in_pay_period::GuaranteedHoursInPayPeriodRule<T, E>,
    premium_hours_rounding: premium_hours_rounding::PremiumHoursRoundingRule,
}

impl<T, E, M, A, P, D, C, U> PostCalcRegistry<T, E, M, A, P, D, C, U>
where
    T: EarningTypePort + Clone,
    E: EmployeeEarningPort + Clone,
    M: MinWagePort + Clone,
    A: LaborStructurePort,
    P: PropertyPort + Clone,
    D: PropertyDataPort,
    C: CurrentDateTimePort,
    U: CurrentUserPort,
{
    /// Build every rule over the shared ports.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        earning_types: T,
        earnings: E,
        min_wage: M,
        labor_structures: A,
        property: P,
        property_data: D,
        clock: C,
        user: U,
    ) -> Self {
        Self {
            approve_by_schedule: approve_by_schedule::ApproveByScheduleRule::new(user),
            min_wage_compliance: min_wage_compliance::MinWageComplianceRule::new(
                earning_types.clone(),
                earnings.clone(),
            ),
            tip_make_up: tip_make_up::TipMakeUpRule::new(earning_types.clone(), earnings.clone()),
            contract_guarantee: contract_guarantee::ContractGuaranteePostCalcRule::new(
                earning_types.clone(),
                earnings.clone(),
                labor_structures,
            ),
            break_period_penalty: break_period_penalty::BreakPeriodPenaltyPostCalcRule::new(
                earning_types.clone(),
                earnings.clone(),
                min_wage.clone(),
                property.clone(),
                property_data,
            ),
            break_period_penalty_group_by_day:
                break_period_penalty_group_by_day::BreakPeriodPenaltyGroupByDayPostCalcRule::new(
                    earning_types.clone(),
                    earnings.clone(),
                    min_wage,
                    property,
                    clock,
                ),
            guaranteed_hours: guaranteed_hours_in_pay_period::GuaranteedHoursInPayPeriodRule::new(
                earning_types,
                earnings,
            ),
            premium_hours_rounding: premium_hours_rounding::PremiumHoursRoundingRule,
        }
    }
}

impl<T, E, M, A, P, D, C, U> RuleRegistry<dyn PostCalcRule>
    for PostCalcRegistry<T, E, M, A, P, D, C, U>
where
    T: EarningTypePort + 'static,
    E: EmployeeEarningPort + 'static,
    M: MinWagePort + 'static,
    A: LaborStructurePort + 'static,
    P: PropertyPort + 'static,
    D: PropertyDataPort + 'static,
    C: CurrentDateTimePort + 'static,
    U: CurrentUserPort + 'static,
{
    fn rule_type(&self) -> RuleType {
        RuleType::PostCalc
    }

    fn rule_for(&self, rule_class: RuleClass) -> Option<&(dyn PostCalcRule + 'static)> {
        match rule_class {
            RuleClass::ApproveBySchedPcr => Some(&self.approve_by_schedule),
            RuleClass::MinWageCompliancePcr => Some(&self.min_wage_compliance),
            RuleClass::TipMakeUpPcr => Some(&self.tip_make_up),
            RuleClass::ContractGuaranteePcr => Some(&self.contract_guarantee),
            RuleClass::BreakPeriodPenaltyPcr => Some(&self.break_period_penalty),
            RuleClass::BreakPeriodPenaltyGroupByDayPcr => {
                Some(&self.break_period_penalty_group_by_day)
            }
            RuleClass::GtdHoursInPayPeriod => Some(&self.guaranteed_hours),
            RuleClass::PremiumHoursRounding => Some(&self.premium_hours_rounding),
            _ => None,
        }
    }
}

#[cfg(test)]
mod registry_tests {
    use ids::{LaborStructureId, PropertyId, UserId};
    use super::*;
    use crate::common::enums::uom::UOM;
    use crate::entity::labor_structure::LaborStructure;
    use crate::rules::algorithm::dailyearning::fixtures::{
        FixedEarningType, FixedMinWage, SavedEarnings, earning_type,
    };
    use crate::rules::ports::PropertyDataKey;
    use joda_rs::{LocalDate, LocalDateTime};

    struct Jobs;
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, _id: LaborStructureId) -> Option<LaborStructure> {
            None
        }
    }
    #[derive(Clone)]
    struct Property;
    impl PropertyPort for Property {
        fn period_end_date(&self, _p: PropertyId) -> LocalDate {
            LocalDate::of(2014, 5, 10)
        }
    }
    struct Data;
    impl PropertyDataPort for Data {
        fn value(&self, _p: PropertyId, _k: PropertyDataKey) -> Option<String> {
            None
        }
        fn value_as_double(&self, _p: PropertyId, _k: PropertyDataKey) -> Option<f64> {
            None
        }
        fn value_as_boolean(&self, _p: PropertyId, _k: PropertyDataKey) -> Option<bool> {
            None
        }
    }
    struct Clock;
    impl CurrentDateTimePort for Clock {
        fn current_date_time_for_current_property(&self) -> LocalDateTime {
            LocalDateTime::of(2014, 5, 6, 0, 0, 0)
        }
    }
    struct User;
    impl CurrentUserPort for User {
        fn watson_user_id(&self) -> UserId {
            UserId::from_u128(1)
        }
        fn client_local_date_time(&self) -> LocalDateTime {
            LocalDateTime::of(2014, 5, 6, 0, 0, 0)
        }
    }

    /// All eight catalogue entries dispatch, none is missing.
    #[test]
    fn every_post_calc_rule_class_dispatches() {
        let registry = PostCalcRegistry::new(
            FixedEarningType(earning_type(UOM::Hours)),
            SavedEarnings::default(),
            FixedMinWage(0.0),
            Jobs,
            Property,
            Data,
            Clock,
            User,
        );
        assert_eq!(registry.dispatchable().len(), 8);
        assert!(registry.missing().is_empty());
    }
}
