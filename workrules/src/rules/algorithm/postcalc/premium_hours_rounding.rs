//! Port of `PremiumHoursRoundingRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/PremiumHoursRoundingRuleImpl.java`.
//!
//! Shift stage. Rounds each of the shift's **overtime** (type 2) and **double-time**
//! (type 3) hours distributions to a configured interval — 15, 30 or 60 minutes,
//! `0` meaning "leave alone" — either to the nearest interval or, with "round up
//! only", strictly up. Regular hours and any other type are untouched. Does nothing
//! for a shift with no distributions.
//!
//! The rounding is done by converting the hours to a time of day (midnight +
//! whole hours + rounded minutes), rounding that time with
//! `round_date_time_to_threshold_minutes`, and reading hour + minute/60 back.
//! That makes the result a time of day, so see the findings in the audit for what
//! happens at 24 hours.

use super::PostCalcRule;
use super::config::{
    DT_HOURS, OT_HOURS, PremiumHoursRoundingRuleConfig, ROUND_UP_ONLY_DT, ROUND_UP_ONLY_OT,
};
use crate::common::dates::round_date_time_to_threshold_minutes;
use crate::common::rounding::RoundingOption;
use crate::entity::employee_shift::EmployeeShift;
use crate::entity::hours_distribution::HoursDistribution;
use crate::entity::hours_distribution_type::HoursDistributionType;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::rule_config::RuleConfig;
use joda_rs::LocalDate;

/// `PremiumHoursRoundingRuleImpl`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PremiumHoursRoundingRule;

/// `roundPremiumHours(roundHours, roundUp, roundConfig, hoursDistribution)`.
///
/// `round_config` is in minutes; zero returns without touching the distribution.
pub fn round_premium_hours(
    round_hours: f64,
    round_up: bool,
    round_config: i32,
    distribution: &mut HoursDistribution,
) {
    if round_config == 0 {
        return;
    }
    let whole = round_hours as i64;
    let minutes = ((round_hours - whole as f64) * 60.0).round() as i64;
    // Java starts from today's midnight; only the time of day survives, so any
    // date gives the same answer.
    let time = LocalDate::of(2010, 1, 1)
        .at_start_of_day()
        .plus_hours(whole)
        .plus_minutes(minutes);
    let option = if round_up {
        RoundingOption::Up
    } else {
        RoundingOption::Nearest
    };
    let rounded = round_date_time_to_threshold_minutes(time, round_config, option);
    distribution.set_hours(f64::from(rounded.hour()) + f64::from(rounded.minute()) / 60.0);
}

impl PostCalcRule for PremiumHoursRoundingRule {
    fn execute_shift(
        &self,
        shift: &mut EmployeeShift,
        _time_card: &mut dyn TimeCard,
        rule_item: &RuleItem,
        _rule_set_name: &str,
    ) {
        let params = rule_item
            .params()
            .fixed(&PremiumHoursRoundingRuleConfig.default_values());
        let ot_minutes =
            PremiumHoursRoundingRuleConfig::rounding_option_minutes(params.int_at(OT_HOURS));
        let dt_minutes =
            PremiumHoursRoundingRuleConfig::rounding_option_minutes(params.int_at(DT_HOURS));
        let round_ot = params.bool_at(ROUND_UP_ONLY_OT);
        let round_dt = params.bool_at(ROUND_UP_ONLY_DT);

        for distribution in shift.hours_distributions_mut() {
            let hours = distribution.hours();
            match distribution.hours_distribution_type_id() {
                Some(HoursDistributionType::OVERTIME_ID) => {
                    round_premium_hours(hours, round_ot, ot_minutes, distribution)
                }
                Some(HoursDistributionType::DT_ID) => {
                    round_premium_hours(hours, round_dt, dt_minutes, distribution)
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ids::{EmployeeId, EmployeeShiftId, HoursDistributionTypeId, JobId, PropertyId, RuleItemId, RuleSetId};
    use crate::entity::hours_distribution_type::HoursDistributionType;
    use super::*;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::rule_class::RuleClass;

    fn dist(hours: f64) -> HoursDistribution {
        HoursDistribution::new(PropertyId::from_u128(1), LocalDate::of(2010, 11, 21), Some(HoursDistributionType::OVERTIME_ID), hours, 0.0)
    }

    // ---- java_parity_tests: PremiumHoursRoundingRuleImplTest.groovy ----

    #[test]
    fn round_employee_premium_hours() {
        // (hours, round up, config minutes, expected)
        let table: [(f64, bool, i32, f64); 24] = [
            (0.12, true, 0, 0.12),
            (0.12, true, 15, 0.25),
            (0.12, true, 30, 0.50),
            (0.12, true, 60, 1.00),
            (0.12, false, 0, 0.12),
            (0.12, false, 15, 0.00),
            (0.12, false, 30, 0.00),
            (0.12, false, 60, 0.00),
            (0.18, true, 0, 0.18),
            (0.18, true, 15, 0.25),
            (0.18, true, 30, 0.50),
            (0.18, true, 60, 1.00),
            (0.18, false, 0, 0.18),
            (0.18, false, 15, 0.25),
            (0.18, false, 30, 0.00),
            (0.18, false, 60, 0.00),
            (0.52, true, 0, 0.52),
            (0.52, true, 15, 0.75),
            (0.52, true, 30, 1.00),
            (0.52, true, 60, 1.00),
            (0.52, false, 0, 0.52),
            (0.52, false, 15, 0.50),
            (0.52, false, 30, 0.50),
            (0.52, false, 60, 1.00),
        ];
        for (hours, up, config, expected) in table {
            let mut d = dist(hours);
            round_premium_hours(hours, up, config, &mut d);
            assert_eq!(d.hours(), expected, "{hours} up={up} config={config}");
        }
    }

    // ---- behaviour from the Java ----

    fn shift_with(distributions: Vec<HoursDistribution>) -> EmployeeShift {
        EmployeeShift::test(
            EmployeeShiftId::from_u128(1),
            EmployeeId::from_u128(1),
            JobId::from_u128(1),
            LocalDate::of(2010, 11, 21),
            ShiftType::Actual,
            vec![],
        )
        .with_hours_distributions(distributions)
    }
    fn typed(type_id: HoursDistributionTypeId, hours: f64) -> HoursDistribution {
        HoursDistribution::new(PropertyId::from_u128(1), LocalDate::of(2010, 11, 21), Some(type_id), hours, 0.0)
    }
    fn item(ot: &str, up_ot: &str, dt: &str, up_dt: &str) -> RuleItem {
        RuleItem::new(
            RuleItemId::from_u128(3),
            RuleSetId::from_u128(1),
            "round",
            RuleClass::PremiumHoursRounding,
            rule_params! { OT_HOURS => ot, ROUND_UP_ONLY_OT => up_ot, DT_HOURS => dt, ROUND_UP_ONLY_DT => up_dt },
        )
    }

    #[test]
    fn overtime_and_double_time_use_their_own_interval_and_direction_regular_is_untouched() {
        let mut shift = shift_with(vec![typed(HoursDistributionType::REGULAR_ID, 0.12), typed(HoursDistributionType::OVERTIME_ID, 0.12), typed(HoursDistributionType::DT_ID, 0.52)]);
        // OT: option 1 = 15 min, round up; DT: option 2 = 30 min, nearest.
        PremiumHoursRoundingRule.execute_shift(
            &mut shift,
            &mut TimeCardData::new(),
            &item("1", "true", "2", "false"),
            "RS",
        );
        let hours: Vec<f64> = shift
            .hours_distributions()
            .iter()
            .map(|d| d.hours())
            .collect();
        assert_eq!(hours, vec![0.12, 0.25, 0.5]);
    }

    #[test]
    fn default_parameters_round_nothing() {
        let mut shift = shift_with(vec![typed(HoursDistributionType::OVERTIME_ID, 0.12), typed(HoursDistributionType::DT_ID, 0.52)]);
        let bare = RuleItem::new(
            RuleItemId::from_u128(3),
            RuleSetId::from_u128(1),
            "round",
            RuleClass::PremiumHoursRounding,
            Default::default(),
        );
        PremiumHoursRoundingRule.execute_shift(&mut shift, &mut TimeCardData::new(), &bare, "RS");
        let hours: Vec<f64> = shift
            .hours_distributions()
            .iter()
            .map(|d| d.hours())
            .collect();
        assert_eq!(hours, vec![0.12, 0.52]);
    }

    #[test]
    fn a_shift_without_distributions_is_left_alone() {
        let mut shift = shift_with(vec![]);
        PremiumHoursRoundingRule.execute_shift(
            &mut shift,
            &mut TimeCardData::new(),
            &item("3", "true", "3", "true"),
            "RS",
        );
        assert!(shift.hours_distributions().is_empty());
    }

    /// The hours go through a time of day, so a round-up past midnight wraps:
    /// 23.99 h rounded up to an hour is 24:00, which reads back as zero.
    #[test]
    fn rounding_up_past_24_hours_wraps_to_zero() {
        let mut d = typed(HoursDistributionType::OVERTIME_ID, 23.99);
        round_premium_hours(23.99, true, 60, &mut d);
        assert_eq!(d.hours(), 0.0);
    }
}
