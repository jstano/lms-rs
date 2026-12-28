//! Port of `ContractGuaranteePostCalcRuleImpl`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/server/labor/rules/algorithm/postcalc/ContractGuaranteePostCalcRuleImpl.java`.
//!
//! Pay-period stage. The pay-period sibling of the shift-stage
//! `shiftearning::contract_guarantee`: a contracted employee lent to a
//! **lower-paying** job in another department is paid the rate gap, up to their
//! contract hours, but computed once over the whole period and written as one
//! earning per (job, gap, secondary rate) instead of one per shift.
//!
//! 1. Start with the hours of the period's earnings whose type is in
//!    `earningTypes`.
//! 2. Take the period's shifts without errors, ordered by start time. A shift in
//!    the **home department** (parent labor structure of the home job on the shift's
//!    date) adds its net hours straight away; the others are set aside.
//! 3. Walk the set-aside shifts in order. If the shift's rate (the job's effective
//!    rate with `defaultRate`, else the employee's own status rate for it) is below
//!    the home rate **and** the hours so far are under the employee's contract
//!    hours for that date, accumulate `min(net hours, shortfall)` against the key
//!    (job, home − secondary, secondary). Either way the shift's whole net hours
//!    then count toward the running total.
//! 4. One earning per key, dated and paid on the period's end date, on that job,
//!    in hours at the gap rate (or `round(gap × hours, 2)` dollars for a `DOLLARS`
//!    type). The note is `"Rule: <rule set> - Contract Guarantee Rule rate=<secondary rate>"`.

use ids::{EmployeeEarningId, JobId, LaborStructureId};
use super::PostCalcRule;
use super::config::{CONTRACT_GUARANTEE_NAME, ContractGuaranteePostCalcRuleConfig};
use crate::common::enums::earning_source::EarningSource;
use crate::common::enums::uom::UOM;
use crate::common::json_ids::ids_for_key;
use crate::common::numbers::round_to;
use crate::entity::employee_earning::EmployeeEarning;
use crate::entity::rule_item::RuleItem;
use crate::entity::time_card::TimeCard;
use crate::rules::algorithm::dailyearning::config::EARNING;
use crate::rules::algorithm::shiftearning::config::{DEFAULT_RATE, EARNING_TYPES};
use crate::rules::algorithm::shiftearning::contract_guarantee::employee_contract_hours;
use crate::rules::ports::{LaborStructurePort, EarningTypePort, EmployeeEarningPort};
use crate::rules::rule_config::RuleConfig;
use date_range_rs::DateRange;
use std::cell::RefCell;

/// `ContractGuaranteePostCalcRuleImpl`.
pub struct ContractGuaranteePostCalcRule<
    T: EarningTypePort,
    E: EmployeeEarningPort,
    A: LaborStructurePort,
> {
    earning_types: T,
    earnings: RefCell<E>,
    labor_structures: A,
}

impl<T: EarningTypePort, E: EmployeeEarningPort, A: LaborStructurePort>
    ContractGuaranteePostCalcRule<T, E, A>
{
    /// Build the rule over the ports it reads and writes through.
    pub fn new(earning_types: T, earnings: E, labor_structures: A) -> Self {
        Self {
            earning_types,
            earnings: RefCell::new(earnings),
            labor_structures,
        }
    }

    fn parent_of(&self, job_id: JobId) -> Option<LaborStructureId> {
        self.labor_structures
            .find_by_id(job_id.into())
            .and_then(|job| job.parent_labor_structure_id())
    }
}

/// One group of lent-out hours: the job, the gap and the shift rate that produced it.
struct Group {
    job_id: JobId,
    gap: f64,
    secondary_rate: f64,
    hours: f64,
}

impl<T: EarningTypePort, E: EmployeeEarningPort, A: LaborStructurePort> PostCalcRule
    for ContractGuaranteePostCalcRule<T, E, A>
{
    fn execute_pay_period(
        &self,
        time_card: &mut dyn TimeCard,
        pay_period: &DateRange,
        rule_item: &RuleItem,
        rule_set_name: &str,
    ) {
        let params = rule_item
            .params()
            .fixed(&ContractGuaranteePostCalcRuleConfig.default_values());
        let type_ids = ids_for_key(EARNING_TYPES, &params);
        let use_default_rate = params.bool_at(DEFAULT_RATE);
        let Some(employee) = time_card.employee() else {
            return;
        };

        let mut actual_hours: f64 = time_card
            .earnings()
            .iter()
            .filter(|e| {
                pay_period.contains_date(e.earning_date())
                    && type_ids.contains(&e.earning_type_id())
            })
            .map(|e| e.hours())
            .sum();

        let mut shifts = time_card.shifts_for_period(pay_period);
        shifts.sort_by_key(|s| s.start_time_for_ordering());

        let mut secondary = Vec::new();
        for shift in shifts {
            if shift.has_errors() {
                continue;
            }
            // Divergence 138: no home job that day is a null dereference in Java.
            let Some(home) = employee.home_employee_job_status(shift.shift_date()) else {
                continue;
            };
            if self.parent_of(home.job_id()) == self.parent_of(shift.job_id()) {
                actual_hours += shift.net_hours();
            } else {
                secondary.push(shift);
            }
        }

        let mut groups: Vec<Group> = Vec::new();
        for shift in secondary {
            let date = shift.shift_date();
            let Some(home) = employee.home_employee_job_status(date) else {
                continue;
            };
            let home_rate = home.hourly_rate();
            let secondary_rate = if use_default_rate {
                match self.labor_structures.find_by_id(shift.job_id().into()) {
                    Some(job) => job.effective_hourly_pay_rate(date, &self.labor_structures),
                    None => continue,
                }
            } else {
                match time_card.employee_job_status_for_shift(shift) {
                    Some(status) => status.hourly_rate(),
                    None => continue,
                }
            };
            let contract_hours = employee_contract_hours(employee, time_card, date);
            if secondary_rate < home_rate && actual_hours < contract_hours {
                let hours = shift.net_hours().min(contract_hours - actual_hours);
                let gap = home_rate - secondary_rate;
                match groups.iter_mut().find(|g| {
                    g.job_id == shift.job_id() && g.gap == gap && g.secondary_rate == secondary_rate
                }) {
                    Some(group) => group.hours += hours,
                    None => groups.push(Group {
                        job_id: shift.job_id(),
                        gap,
                        secondary_rate,
                        hours,
                    }),
                }
            }
            actual_hours += shift.net_hours();
        }

        let Some(employee_id) = time_card.employee().map(|e| e.id()) else {
            return;
        };
        let end = pay_period.end_date();
        for group in groups {
            let Some(earning_type) = params.id_at(EARNING).and_then(|id| self.earning_types.find_by_id(id)) else {
                return;
            };
            let mut earning = EmployeeEarning::new(
                EmployeeEarningId::new(),
                employee_id,
                group.job_id,
                earning_type.id(),
                end,
                0.0,
                0.0,
                EarningSource::Rule,
            )
            .from_rule_item(rule_item, None);
            if earning_type.uom() == UOM::Dollars {
                earning.set_dollars(round_to(group.gap * group.hours, 2));
            } else {
                earning.set_rate(group.gap);
                earning.set_hours(group.hours);
            }
            earning.set_pay_date(Some(end));
            earning.calc_and_set_total_dollars();
            earning.set_note(format!(
                "Rule: {} - {CONTRACT_GUARANTEE_NAME} rate={:?}",
                rule_set_name, group.secondary_rate
            ));
            time_card.earnings_mut().push(earning.clone());
            self.earnings.borrow_mut().save(earning);
        }
    }
}

#[cfg(test)]
mod tests {
    use ids::{EarningTypeId, EmployeeId, EmployeeJobStatusId, EmployeeShiftId, PropertyId, RuleItemId, RuleSetId};
    use super::*;
    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::common::enums::pay_period_type::PayPeriodType;
    use crate::common::enums::schedule_mode::ScheduleMode;
    use crate::common::enums::shift_error_type::ShiftErrorType;
    use crate::common::enums::shift_type::ShiftType;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::labor_structure_pay_rate::LaborStructurePayRate;
    use crate::entity::employee::Employee;
    use crate::entity::employee_job_status::EmployeeJobStatus;
    use crate::entity::employee_shift::EmployeeShift;
    use crate::entity::time_card::TimeCardData;
    use crate::rule_params;
    use crate::rules::algorithm::dailyearning::fixtures::{
        FixedEarningType, SavedEarnings, earning_type,
    };
    use crate::rules::params::RuleParams;
    use crate::rules::rule_class::RuleClass;
    use joda_rs::{LocalDate, LocalDateTime};

    const HOME_JOB: JobId = JobId::from_u128(1);
    const OTHER_JOB: JobId = JobId::from_u128(2);
    const SAME_DEPT_JOB: LaborStructureId = LaborStructureId::from_u128(3);
    const THIRD_JOB: JobId = JobId::from_u128(4);

    struct Jobs;
    impl LaborStructurePort for Jobs {
        fn find_by_id(&self, id: LaborStructureId) -> Option<LaborStructure> {
            let (parent, rate) = match id {
                id if id == HOME_JOB.into() || id == SAME_DEPT_JOB => (Some(LaborStructureId::from_u128(100)), 20.0),
                id if id == OTHER_JOB.into() => (Some(LaborStructureId::from_u128(200)), 12.0),
                id if id == THIRD_JOB.into() => (Some(LaborStructureId::from_u128(300)), 8.0),
                _ => return None,
            };
            Some(
                LaborStructure::new(id, PropertyId::from_u128(1), "job", "J", parent).with_pay_rates(vec![
                    LaborStructurePayRate::new(LocalDate::of(2000, 1, 1), rate),
                ]),
            )
        }
    }

    fn day(n: i32) -> LocalDate {
        LocalDate::of(2013, 3, n)
    }
    fn period() -> DateRange {
        DateRange::new(day(1), day(14))
    }
    fn employee() -> Employee {
        let status = |id, job, rate, home| {
            EmployeeJobStatus::new(
                id,
                EmployeeId::from_u128(1),
                job,
                day(1).minus_years(1),
                day(1).plus_years(1),
                EmployeePayType::Contract,
                rate,
                home,
            )
        };
        Employee::new(
            EmployeeId::from_u128(1),
            PropertyId::from_u128(1),
            "Pat",
            vec![
                status(EmployeeJobStatusId::from_u128(1), HOME_JOB, 20.0, true).with_salaried_fields(0.0, 0.0, Some(10.0), None),
                status(EmployeeJobStatusId::from_u128(2), OTHER_JOB, 15.0, false),
                status(EmployeeJobStatusId::from_u128(3), THIRD_JOB, 9.0, false),
            ],
        )
        .with_dates(Some(day(1).minus_years(2)), None, None)
    }
    fn shift(id: EmployeeShiftId, job: JobId, d: i32, hour: i32, hours: f64) -> EmployeeShift {
        let start = LocalDateTime::of(2013, 3, d, hour, 0, 0);
        EmployeeShift::new(id, EmployeeId::from_u128(1), job, day(d), ShiftType::Actual, Vec::new())
            .with_times(Some(start), Some(start.plus_hours(4)))
            .with_net_hours(hours)
    }
    fn item(extra: RuleParams) -> RuleItem {
        let mut p = rule_params! { EARNING => "00000000-0000-0000-0000-000000000001" };
        for (k, v) in extra.iter() {
            p.set(k, v);
        }
        RuleItem::new(RuleItemId::from_u128(1), RuleSetId::from_u128(1), "cg", RuleClass::ContractGuaranteePcr, p)
    }
    fn run(
        shifts: Vec<EmployeeShift>,
        earnings: Vec<EmployeeEarning>,
        uom: UOM,
        extra: RuleParams,
    ) -> (TimeCardData, SavedEarnings) {
        let mut card = TimeCardData::new()
            .with_employee(employee())
            .with_shifts(shifts)
            .with_earnings(earnings)
            .with_current_pay_period(period())
            .with_contract_periods(PayPeriodType::BiWeekly, ScheduleMode::Monthly)
            .with_calculation_start_date(day(1));
        let saved = SavedEarnings::default();
        ContractGuaranteePostCalcRule::new(
            FixedEarningType(earning_type(uom)),
            saved.clone(),
            Jobs,
        )
        .execute_pay_period(&mut card, &period(), &item(extra), "RS");
        (card, saved)
    }

    // Contract: 10 h/week x 2 weeks = 20 hours; home rate 20, OTHER rate 15, THIRD rate 9.

    #[test]
    fn the_rate_gap_is_paid_on_the_hours_the_contract_is_short() {
        let (card, saved) = run(
            vec![shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 4.0)],
            vec![],
            UOM::Hours,
            RuleParams::new(),
        );
        assert_eq!(saved.0.borrow().len(), 1);
        let e = &card.earnings()[0];
        assert_eq!((e.hours(), e.rate(), e.dollars()), (4.0, 5.0, 0.0));
        assert_eq!(
            (e.job_id(), e.earning_date(), e.pay_date()),
            (OTHER_JOB, day(14), Some(day(14)))
        );
        assert_eq!((e.rule_item_id(), e.shift_id()), (Some(RuleItemId::from_u128(1)), None));
        assert_eq!(e.note(), "Rule: RS - Contract Guarantee Rule rate=15.0");
    }

    #[test]
    fn shifts_in_the_same_job_group_into_one_earning() {
        let shifts = vec![
            shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 4.0),
            shift(EmployeeShiftId::from_u128(2), OTHER_JOB, 5, 8, 3.0),
        ];
        let (card, _) = run(shifts, vec![], UOM::Hours, RuleParams::new());
        assert_eq!(card.earnings().len(), 1);
        assert_eq!(card.earnings()[0].hours(), 7.0);
    }

    #[test]
    fn different_jobs_write_separate_earnings() {
        let shifts = vec![
            shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 4.0),
            shift(EmployeeShiftId::from_u128(2), THIRD_JOB, 5, 8, 3.0),
        ];
        let (card, _) = run(shifts, vec![], UOM::Hours, RuleParams::new());
        let mut by_job: Vec<(JobId, f64, f64)> = card
            .earnings()
            .iter()
            .map(|e| (e.job_id(), e.rate(), e.hours()))
            .collect();
        by_job.sort_by_key(|t| t.0);
        assert_eq!(by_job, vec![(OTHER_JOB, 5.0, 4.0), (THIRD_JOB, 11.0, 3.0)]);
    }

    #[test]
    fn home_department_hours_count_first_whatever_their_order() {
        // 18 home-department hours later in the period still count before the
        // earlier secondary shift: contract 20 - 18 = 2 hours short -> min(4, 2).
        let shifts = vec![
            shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 4.0),
            shift(EmployeeShiftId::from_u128(2), SAME_DEPT_JOB.as_job_id(), 10, 8, 18.0),
        ];
        let (card, _) = run(shifts, vec![], UOM::Hours, RuleParams::new());
        assert_eq!(card.earnings()[0].hours(), 2.0);
    }

    #[test]
    fn the_secondary_shifts_whole_hours_count_toward_the_total_even_when_paid_partly() {
        // First secondary shift 15h: short by 20 -> paid 15, total 15. Second: short by 5 -> paid 5.
        let shifts = vec![
            shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 15.0),
            shift(EmployeeShiftId::from_u128(2), OTHER_JOB, 5, 8, 15.0),
        ];
        let (card, _) = run(shifts, vec![], UOM::Hours, RuleParams::new());
        assert_eq!(card.earnings()[0].hours(), 20.0);
    }

    #[test]
    fn earnings_of_the_configured_types_count_toward_the_contract() {
        let mut worked =
            EmployeeEarning::new(EmployeeEarningId::from_u128(0), EmployeeId::from_u128(1), HOME_JOB, EarningTypeId::from_u128(1), day(3), 18.0, 0.0, EarningSource::Manual);
        worked.calc_and_set_total_dollars();
        let (card, _) = run(
            vec![shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 4.0)],
            vec![worked],
            UOM::Hours,
            rule_params! { EARNING_TYPES => "[\"00000000-0000-0000-0000-000000000001\"]" },
        );
        let written: Vec<_> = card
            .earnings()
            .iter()
            .filter(|e| e.rule_item_id() == Some(RuleItemId::from_u128(1)))
            .collect();
        assert_eq!(written[0].hours(), 2.0);
    }

    #[test]
    fn nothing_when_the_contract_is_already_met() {
        let shifts = vec![
            shift(EmployeeShiftId::from_u128(1), SAME_DEPT_JOB.as_job_id(), 3, 8, 20.0),
            shift(EmployeeShiftId::from_u128(2), OTHER_JOB, 4, 8, 4.0),
        ];
        let (card, saved) = run(shifts, vec![], UOM::Hours, RuleParams::new());
        assert!(card.earnings().is_empty() && saved.0.borrow().is_empty());
    }

    #[test]
    fn a_shift_in_the_home_department_earns_no_gap() {
        let (card, _) = run(
            vec![shift(EmployeeShiftId::from_u128(1), SAME_DEPT_JOB.as_job_id(), 4, 8, 4.0)],
            vec![],
            UOM::Hours,
            RuleParams::new(),
        );
        assert!(card.earnings().is_empty());
    }

    #[test]
    fn default_rate_uses_the_jobs_effective_rate() {
        let (card, _) = run(
            vec![shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 4.0)],
            vec![],
            UOM::Hours,
            rule_params! { DEFAULT_RATE => "true" },
        );
        assert_eq!(card.earnings()[0].rate(), 8.0);
        assert!(card.earnings()[0].note().ends_with("rate=12.0"));
    }

    #[test]
    fn shifts_with_errors_are_ignored() {
        let bad = shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 4.0).with_errors(vec![ShiftErrorType::MissingOut]);
        let (card, _) = run(vec![bad], vec![], UOM::Hours, RuleParams::new());
        assert!(card.earnings().is_empty());
    }

    #[test]
    fn a_dollars_earning_pays_the_rounded_gap_times_hours() {
        let (card, _) = run(
            vec![shift(EmployeeShiftId::from_u128(1), OTHER_JOB, 4, 8, 3.0)],
            vec![],
            UOM::Dollars,
            RuleParams::new(),
        );
        let e = &card.earnings()[0];
        assert_eq!(
            (e.hours(), e.rate(), e.dollars(), e.total_dollars()),
            (0.0, 0.0, 15.0, 15.0)
        );
    }
}
