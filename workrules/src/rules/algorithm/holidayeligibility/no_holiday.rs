//! `NoHolidayRuleImpl`: records the figures and pays nothing.

use super::config::NoHolidayRuleConfig;
use super::{HolidayEligibilityRule, HolidayEligibilityServices, employee_of, record_hours};
use crate::entity::employee_holiday_eligibility::EmployeeHolidayEligibility;
use crate::entity::holiday::Holiday;
use crate::entity::time_card::TimeCard;
use crate::rules::params::RuleParams;
use crate::rules::rule_config::RuleConfig;

/// `NoHolidayRuleImpl`.
pub struct NoHolidayRule;

impl HolidayEligibilityRule for NoHolidayRule {
    fn execute(
        &self,
        services: &HolidayEligibilityServices<'_>,
        eligibility: &mut EmployeeHolidayEligibility,
        dataset: &dyn TimeCard,
        holiday: &Holiday,
        params: &RuleParams,
    ) {
        let params = params.fixed(&NoHolidayRuleConfig.default_values());
        let employee = employee_of(dataset);
        eligibility.earning_type_id = None;
        eligibility.eligible_hours = 0.0;
        eligibility.eligible_not_worked = false;
        eligibility.eligible_worked = false;
        record_hours(services, eligibility, dataset, employee, holiday, &params);
        // Unscaled home-job rate: no factor, no minimum rate, no minimum wage.
        eligibility.rate = employee
            .home_employee_job_status(holiday.holiday_date())
            .map_or(0.0, |status| status.hourly_rate());
    }
}

#[cfg(test)]
pub(super) mod test_support {
    use super::super::HolidayEligibilityServices;
    use super::super::hours::HolidayEligibilityHours;
    use super::super::period::HolidayCalendar;
    use crate::entity::earning_type::EarningType;
    use crate::rules::ports::*;
    use date_range_rs::{DateRange, WeeklyDateRange};
    use joda_rs::{LocalDate, LocalDateTime};

    use crate::common::enums::employee_pay_type::EmployeePayType;
    use crate::entity::employee::Employee;
    use crate::entity::employee_job_status::EmployeeJobStatus;

    /// An employee hired in 2020 with one home job at `rate`.
    pub fn worker(rate: f64) -> Employee {
        let status = EmployeeJobStatus::new(
            1,
            7,
            3,
            LocalDate::of(2000, 1, 1),
            LocalDate::of(3000, 1, 1),
            EmployeePayType::Hourly,
            rate,
            true,
        );
        Employee::new(7, 1, "e", vec![status]).with_dates(
            Some(LocalDate::of(2020, 1, 1)),
            None,
            None,
        )
    }

    pub struct Fakes {
        pub calendar: HolidayCalendar,
        pub hours: Vec<HolidayEligibilityHours>,
        /// Hours the other-earnings overload adds: (earning type id, hours).
        pub other_hours: Vec<(i32, HolidayEligibilityHours)>,
        pub earning_type: Option<EarningType>,
        pub min_wage: f64,
        /// What `numberDatesOfHolidayEligibility` answers.
        pub eligible_dates: i32,
        pub call_in: bool,
        pub today: LocalDate,
    }

    impl Fakes {
        /// Weeks end Sunday 2024-03-17; pay period 3/4-3/17; "today" well after.
        pub fn new() -> Self {
            Self {
                calendar: HolidayCalendar::new(
                    DateRange::new(LocalDate::of(2024, 3, 4), LocalDate::of(2024, 3, 17)),
                    WeeklyDateRange::with_end_date(LocalDate::of(2024, 3, 17)),
                ),
                hours: Vec::new(),
                other_hours: Vec::new(),
                earning_type: None,
                min_wage: 0.0,
                eligible_dates: 0,
                call_in: false,
                today: LocalDate::of(2024, 6, 1),
            }
        }
        pub fn services(&self) -> HolidayEligibilityServices<'_> {
            HolidayEligibilityServices {
                calendar: &self.calendar,
                holiday_data: self,
                earning_types: self,
                min_wage: self,
                call_ins: self,
                clock: self,
                property_ids: &[1],
            }
        }
    }

    impl HolidayDataPort for Fakes {
        fn week_start_of_nth_past_worked_week(
            &self,
            _: i32,
            _: i32,
            _: LocalDate,
        ) -> Option<LocalDate> {
            None
        }
        fn eligible_hours(&self, _: i32, _: &DateRange) -> Option<EligibleHours> {
            None
        }
        fn load_holiday_eligibility_hours(
            &self,
            _: i32,
            _: &DateRange,
            _: &[i32],
        ) -> Vec<HolidayEligibilityHours> {
            self.hours.clone()
        }
        fn number_dates_of_holiday_eligibility(&self, _: i32, _: &DateRange) -> i32 {
            self.eligible_dates
        }
        fn load_holiday_eligibility_hours_with_other_earnings(
            &self,
            _: i32,
            _: &DateRange,
            o: &[i32],
            _: &[i32],
        ) -> Vec<HolidayEligibilityHours> {
            let mut all = self.hours.clone();
            all.extend(
                self.other_hours
                    .iter()
                    .filter(|(id, _)| o.contains(id))
                    .map(|(_, h)| *h),
            );
            all
        }
    }
    impl EarningTypePort for Fakes {
        fn find_by_id(&self, id: i32) -> Option<EarningType> {
            self.earning_type.clone().filter(|t| t.id() == id)
        }
    }
    impl MinWagePort for Fakes {
        fn min_wage(&self, _: i32, _: Option<i32>, _: LocalDate) -> f64 {
            self.min_wage
        }
    }
    impl CallInAbsencePort for Fakes {
        fn has_approved_absence_call_in(&self, _: i32, _: LocalDate) -> bool {
            self.call_in
        }
    }
    impl CurrentDateTimePort for Fakes {
        fn current_date_time_for_current_property(&self) -> LocalDateTime {
            self.today.at_start_of_day()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{Fakes, worker};
    use super::*;
    use crate::entity::time_card::TimeCardData;
    use joda_rs::LocalDate;

    #[test]
    fn pays_nothing_but_records_the_rate_and_hours() {
        let fakes = Fakes::new();
        let holiday = Holiday::new(1, 1, LocalDate::of(2024, 3, 20), "h", 1);
        let card = TimeCardData::new().with_employee(worker(15.0));
        let mut out = EmployeeHolidayEligibility {
            earning_type_id: Some(9),
            eligible_hours: 4.0,
            eligible_worked: true,
            ..Default::default()
        };
        NoHolidayRule.execute(
            &fakes.services(),
            &mut out,
            &card,
            &holiday,
            &RuleParams::new(),
        );
        assert_eq!(out.earning_type_id, None);
        assert_eq!(out.eligible_hours, 0.0);
        assert!(!out.eligible_worked && !out.eligible_not_worked);
        assert_eq!(out.rate, 15.0);
        assert_eq!(out.avg_day, 0.0);
    }
}
