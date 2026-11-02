//! `HolidayEligibilityHours` and `HolidayEligibilityDatesToTotalsMapper`.

use crate::common::numbers::{round_currency, round_hours};
use joda_rs::LocalDate;
use std::collections::HashMap;

/// One day's worked hours and dollars, as `HolidayDataDAO.loadHolidayEligibilityHours`
/// returns them. Every figure is a nullable `Double` in Java; a missing one is
/// `None` here (Java unboxes it and throws when a rule then adds it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HolidayEligibilityHours {
    /// `getHrsDate()`.
    pub hrs_date: LocalDate,
    /// `getNetHours()`.
    pub net_hours: Option<f64>,
    /// `getRegHours()`.
    pub reg_hours: Option<f64>,
    /// `getRegDollars()`.
    pub reg_dollars: Option<f64>,
    /// `getNetDollars()`.
    pub net_dollars: Option<f64>,
}

impl HolidayEligibilityHours {
    /// A day with all four figures present.
    pub fn new(
        hrs_date: LocalDate,
        net_hours: f64,
        reg_hours: f64,
        net_dollars: f64,
        reg_dollars: f64,
    ) -> Self {
        Self {
            hrs_date,
            net_hours: Some(net_hours),
            reg_hours: Some(reg_hours),
            reg_dollars: Some(reg_dollars),
            net_dollars: Some(net_dollars),
        }
    }
}

/// `mapDatesToTotalCosts`: per-date dollar totals, rounded as currency.
/// Net dollars when `include_overtime`, else regular dollars. A null figure
/// contributes zero (Java's `summingDouble` would NPE; divergence recorded in
/// the audit).
pub fn map_dates_to_total_costs(
    include_overtime: bool,
    hours: &[HolidayEligibilityHours],
) -> HashMap<LocalDate, f64> {
    map_dates_to_totals(
        hours,
        |h| {
            if include_overtime {
                h.net_dollars
            } else {
                h.reg_dollars
            }
        },
        round_currency,
    )
}

/// `mapDatesToTotalHours`: per-date hour totals, rounded as hours.
pub fn map_dates_to_total_hours(
    include_overtime: bool,
    hours: &[HolidayEligibilityHours],
) -> HashMap<LocalDate, f64> {
    map_dates_to_totals(
        hours,
        |h| {
            if include_overtime {
                h.net_hours
            } else {
                h.reg_hours
            }
        },
        round_hours,
    )
}

fn map_dates_to_totals(
    hours: &[HolidayEligibilityHours],
    pick: impl Fn(&HolidayEligibilityHours) -> Option<f64>,
    rounder: impl Fn(f64) -> f64,
) -> HashMap<LocalDate, f64> {
    let mut sums: HashMap<LocalDate, f64> = HashMap::new();
    for h in hours {
        *sums.entry(h.hrs_date).or_insert(0.0) += pick(h).unwrap_or(0.0);
    }
    sums.into_iter().map(|(d, v)| (d, rounder(v))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: i32) -> LocalDate {
        LocalDate::of(2024, 3, day)
    }

    #[test]
    fn totals_group_by_date_and_pick_the_overtime_column() {
        let list = [
            HolidayEligibilityHours::new(d(1), 9.0, 8.0, 90.0, 80.0),
            HolidayEligibilityHours::new(d(1), 2.0, 1.5, 20.0, 15.0),
            HolidayEligibilityHours::new(d(2), 4.0, 4.0, 40.0, 40.0),
        ];
        let net = map_dates_to_total_hours(true, &list);
        assert_eq!(net[&d(1)], 11.0);
        assert_eq!(net[&d(2)], 4.0);
        let reg = map_dates_to_total_hours(false, &list);
        assert_eq!(reg[&d(1)], 9.5);
        assert_eq!(map_dates_to_total_costs(true, &list)[&d(1)], 110.0);
        assert_eq!(map_dates_to_total_costs(false, &list)[&d(1)], 95.0);
    }
}
