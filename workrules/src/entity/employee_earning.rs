//! Port of `com.unifocus.watson.server.hibernate.entity.EmployeeEarning`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/hibernate/entity/EmployeeEarning.java`.
//!
//! What an employee is owed for something, on a date, at a rate. Unlike the
//! bigger entities essentially all of this one is load-bearing — 16 of the 32
//! rule families read or write it, and the rate families exist to produce it.
//!
//! An earning a rule creates is stamped
//! [`EarningSource::Rule`](crate::common::enums::earning_source::EarningSource::Rule)
//! and records the rule item that made it, which is how later rules tell their
//! own output apart from hand-entered or imported earnings.
//!
//! # The money is recomputed on every write
//!
//! `setHours`, `setRate` and `setDollars` each end in
//! `calcAndSetTotalDollars()`, so `totalDollars` is never stale — the same
//! shape as `HoursDistribution.setHours` recomputing `totalCosts`. Only
//! `setTotalDollars` writes the field on its own.

use ids::{EarningTypeId, EmployeeEarningId, EmployeeId, EmployeeShiftId, JobId, RuleItemId};
use crate::common::enums::earning_source::EarningSource;
use crate::common::numbers::round_display_currency;
use crate::entity::rule_item::RuleItem;
use crate::rules::rule_class::RuleClass;
use joda_rs::LocalDate;

/// An amount owed to an employee. `EmployeeEarning`.
#[derive(Debug, Clone, PartialEq)]
pub struct EmployeeEarning {
    id: EmployeeEarningId,
    employee_id: EmployeeId,
    job_id: JobId,
    earning_type_id: EarningTypeId,
    earning_date: LocalDate,
    pay_date: Option<LocalDate>,
    hours: f64,
    rate: f64,
    dollars: f64,
    total_dollars: f64,
    source: EarningSource,
    rule_item_id: Option<RuleItemId>,
    /// The rule class of the rule item that wrote this earning, for the
    /// rules that count earlier output by class rather than by item.
    rule_class: Option<RuleClass>,
    shift_id: Option<EmployeeShiftId>,
    note: String,
}

impl EmployeeEarning {
    /// Build an earning.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: EmployeeEarningId,
        employee_id: EmployeeId,
        job_id: JobId,
        earning_type_id: EarningTypeId,
        earning_date: LocalDate,
        hours: f64,
        rate: f64,
        source: EarningSource,
    ) -> Self {
        Self {
            id,
            employee_id,
            job_id,
            earning_type_id,
            earning_date,
            pay_date: None,
            hours,
            rate,
            dollars: 0.0,
            total_dollars: 0.0,
            source,
            rule_item_id: None,
            rule_class: None,
            shift_id: None,
            note: String::new(),
        }
    }

    /// Record the whole rule item that produced this earning — its id **and**
    /// its rule class — and the shift it belongs to. Stamps the source `RULE`.
    ///
    /// Java keeps the `RuleItem` object, so both are always available;
    /// [`from_rule`](Self::from_rule) predates the rules that need the class.
    #[must_use]
    pub fn from_rule_item(mut self, rule_item: &RuleItem, shift_id: Option<EmployeeShiftId>) -> Self {
        self.rule_item_id = Some(rule_item.id());
        self.rule_class = Some(rule_item.rule_class());
        self.shift_id = shift_id;
        self.source = EarningSource::Rule;
        self
    }

    /// The rule class of the item that wrote it, if recorded.
    /// `getRuleItem().getRuleClass()`.
    pub fn rule_class(&self) -> Option<RuleClass> {
        self.rule_class
    }

    /// Record which rule item produced this earning, and against which shift.
    ///
    /// Java sets these through plain setters after construction; grouping them
    /// keeps the common "a rule made this" case to one call.
    #[must_use]
    pub fn from_rule(mut self, rule_item_id: RuleItemId, shift_id: Option<EmployeeShiftId>) -> Self {
        self.rule_item_id = Some(rule_item_id);
        self.shift_id = shift_id;
        self.source = EarningSource::Rule;
        self
    }

    /// Attach the earning to a shift. `setShift()`.
    ///
    /// An earning may stand on its own — a holiday or a bonus — or hang off the
    /// shift that produced it. `CaliforniaOTHrsRuleImpl` partitions the card's
    /// earnings on exactly this, so that each one reaches its arithmetic once.
    #[must_use]
    pub fn with_shift(mut self, shift_id: EmployeeShiftId) -> Self {
        self.shift_id = Some(shift_id);
        self
    }

    /// `getID()`.
    pub fn id(&self) -> EmployeeEarningId {
        self.id
    }

    /// `getEmployee().getID()`.
    pub fn employee_id(&self) -> EmployeeId {
        self.employee_id
    }

    /// `getJob().getID()`.
    pub fn job_id(&self) -> JobId {
        self.job_id
    }

    /// `getEarningType().getID()`.
    pub fn earning_type_id(&self) -> EarningTypeId {
        self.earning_type_id
    }

    /// The date the earning is *for*. `getEarningDate()`.
    pub fn earning_date(&self) -> LocalDate {
        self.earning_date
    }

    /// The date it is paid on, if that differs. `getPayDate()`.
    pub fn pay_date(&self) -> Option<LocalDate> {
        self.pay_date
    }

    /// `getHours()`.
    pub fn hours(&self) -> f64 {
        self.hours
    }

    /// `getRate()`.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// `getDollars()`.
    pub fn dollars(&self) -> f64 {
        self.dollars
    }

    /// `getTotalDollars()`.
    pub fn total_dollars(&self) -> f64 {
        self.total_dollars
    }

    /// Where this earning came from. `getSource()`.
    pub fn source(&self) -> EarningSource {
        self.source
    }

    /// The rule item that produced it, if a rule did. `getRuleItem().getID()`.
    pub fn rule_item_id(&self) -> Option<RuleItemId> {
        self.rule_item_id
    }

    /// The shift it belongs to, if any. `getShift().getID()`.
    pub fn shift_id(&self) -> Option<EmployeeShiftId> {
        self.shift_id
    }

    /// `getNote()`.
    pub fn note(&self) -> &str {
        &self.note
    }

    /// Move the earning to another date, setting both its earning and pay
    /// date. Rules that write on a period's last day build the earning from a
    /// shift (dated the shift's) and then re-date it.
    pub fn set_earning_date_and_pay_date(&mut self, date: LocalDate) {
        self.earning_date = date;
        self.pay_date = Some(date);
    }

    /// `setHours()`, which recomputes the total.
    pub fn set_hours(&mut self, hours: f64) {
        self.hours = hours;
        self.calc_and_set_total_dollars();
    }

    /// `setRate()`, which recomputes the total.
    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate;
        self.calc_and_set_total_dollars();
    }

    /// `setDollars()`, which recomputes the total.
    pub fn set_dollars(&mut self, dollars: f64) {
        self.dollars = dollars;
        self.calc_and_set_total_dollars();
    }

    /// `calcAndSetTotalDollars()`.
    ///
    /// ```java
    /// setTotalDollars(TDouble.roundDisplayCurrency(TDouble.roundDisplayCurrency(hours * rate) + dollars));
    /// ```
    ///
    /// Note the inner rounding: the hourly part is taken to cents *before* the
    /// flat dollars are added, so the two halves cannot compound a half-cent
    /// between them.
    pub fn calc_and_set_total_dollars(&mut self) {
        self.total_dollars =
            round_display_currency(round_display_currency(self.hours * self.rate) + self.dollars);
    }

    /// `setTotalDollars()`.
    pub fn set_total_dollars(&mut self, total_dollars: f64) {
        self.total_dollars = total_dollars;
    }

    /// `setPayDate()`.
    pub fn set_pay_date(&mut self, pay_date: Option<LocalDate>) {
        self.pay_date = pay_date;
    }

    /// `setNote()`.
    pub fn set_note(&mut self, note: impl Into<String>) {
        self.note = note.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn earning() -> EmployeeEarning {
        EmployeeEarning::new(
            EmployeeEarningId::from_u128(1),
            EmployeeId::from_u128(100),
            JobId::from_u128(200),
            EarningTypeId::from_u128(5),
            LocalDate::of(2010, 1, 2),
            8.0,
            12.50,
            EarningSource::Auto,
        )
    }

    #[test]
    fn an_earning_carries_its_hours_rate_and_source() {
        let e = earning();
        assert_eq!(e.employee_id(), EmployeeId::from_u128(100));
        assert_eq!(e.job_id(), JobId::from_u128(200));
        assert_eq!(e.earning_type_id(), EarningTypeId::from_u128(5));
        assert_eq!(e.hours(), 8.0);
        assert_eq!(e.rate(), 12.50);
        assert_eq!(e.source(), EarningSource::Auto);
    }

    #[test]
    fn a_rule_written_earning_records_the_rule_that_made_it() {
        let e = earning().from_rule(RuleItemId::from_u128(10), Some(EmployeeShiftId::from_u128(77)));

        assert_eq!(e.source(), EarningSource::Rule);
        assert_eq!(e.rule_item_id(), Some(RuleItemId::from_u128(10)));
        assert_eq!(e.shift_id(), Some(EmployeeShiftId::from_u128(77)));
    }

    #[test]
    fn an_earning_not_made_by_a_rule_has_no_rule_item() {
        assert_eq!(earning().rule_item_id(), None);
    }

    #[test]
    fn the_pay_date_is_separate_from_the_earning_date() {
        let mut e = earning();
        assert_eq!(e.pay_date(), None);

        e.set_pay_date(Some(LocalDate::of(2010, 1, 15)));

        assert_eq!(e.earning_date(), LocalDate::of(2010, 1, 2));
        assert_eq!(e.pay_date(), Some(LocalDate::of(2010, 1, 15)));
    }

    #[test]
    fn the_money_fields_can_be_written() {
        let mut e = earning();
        e.set_hours(4.0);
        e.set_rate(20.0);
        e.set_dollars(80.0);
        e.set_total_dollars(80.0);
        e.set_note("adjusted");

        assert_eq!(e.hours(), 4.0);
        assert_eq!(e.dollars(), 80.0);
        assert_eq!(
            e.total_dollars(),
            80.0,
            "the explicit write wins, as it is last"
        );
        assert_eq!(e.note(), "adjusted");
    }

    #[test]
    fn writing_hours_rate_or_dollars_recomputes_the_total() {
        let mut e = earning();
        assert_eq!(e.total_dollars(), 0.0, "new() does not compute it");

        e.set_hours(4.0);
        assert_eq!(e.total_dollars(), 50.0, "4 * 12.50");

        e.set_rate(20.0);
        assert_eq!(e.total_dollars(), 80.0);

        e.set_dollars(5.0);
        assert_eq!(e.total_dollars(), 85.0);
    }

    #[test]
    fn the_hourly_part_is_rounded_to_cents_before_the_dollars_are_added() {
        // roundDisplayCurrency(roundDisplayCurrency(hours * rate) + dollars):
        // 3 * 0.125 is 0.375, which becomes 0.38 and not 0.375 + 0.004.
        let mut e = earning();
        e.set_rate(0.125);
        e.set_hours(3.0);
        e.set_dollars(0.004);

        assert_eq!(e.total_dollars(), 0.38);
    }
}
