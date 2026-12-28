//! Port of `com.unifocus.watson.server.scheduler.engine.io.PlannedShiftLoader`.
//!
//! Ground truth: `taps/src/java/com/unifocus/watson/server/scheduler/engine/io/
//! PlannedShiftLoader.java`. Java's `jobList.getJobData(...)` calls are not null-checked here —
//! it assumes every loaded shift/hours row belongs to a job already in `jobList` (which was
//! loaded from the same property/date scope) and would NPE otherwise. Ported defensively instead
//! (skip rows whose job isn't in `jobList`, per the "don't default to `.unwrap()` without
//! checking the caller" rule — `PARITY_AUDIT.md` finding 7's methodology, applied here too).

use ids::{JobId, PropertyId};
use crate::engine::io::forecast_planned_shift_loader::ForecastPlannedShiftLoader;
use crate::engine::io::original_projected_hours_loader::OriginalProjectedHoursLoader;
use crate::engine::model::job_list::JobList;
use date_range_rs::DateRange;

/// `PlannedShiftLoader`.
pub struct PlannedShiftLoader<'a> {
    forecast_planned_shifts: ForecastPlannedShiftLoader<'a>,
    original_projected_hours: OriginalProjectedHoursLoader<'a>,
}

impl<'a> PlannedShiftLoader<'a> {
    pub fn new(
        forecast_planned_shifts: ForecastPlannedShiftLoader<'a>,
        original_projected_hours: OriginalProjectedHoursLoader<'a>,
    ) -> Self {
        Self {
            forecast_planned_shifts,
            original_projected_hours,
        }
    }

    /// `loadPlannedShifts(int, DateRange, JobList)`.
    pub fn load_planned_shifts(
        &self,
        property_id: PropertyId,
        date_range: &DateRange,
        job_list: &mut JobList,
    ) {
        self.load_forecast_planned_shifts(property_id, date_range, job_list);
        self.load_original_projected_hours(property_id, date_range, job_list);
    }

    fn load_forecast_planned_shifts(
        &self,
        property_id: PropertyId,
        date_range: &DateRange,
        job_list: &mut JobList,
    ) {
        let job_ids: Vec<JobId> = job_list.job_ids().collect();
        let planned_shifts = self
            .forecast_planned_shifts
            .load_forecast_planned_shifts_for_jobs_and_dates(property_id, &job_ids, date_range);

        for planned_shift in planned_shifts {
            if let Some(job_data) = job_list.job_data_mut(planned_shift.job_id()) {
                job_data.planned_shifts_mut().push(planned_shift);
            }
        }
    }

    fn load_original_projected_hours(
        &self,
        property_id: PropertyId,
        date_range: &DateRange,
        job_list: &mut JobList,
    ) {
        let job_ids: Vec<JobId> = job_list.job_ids().collect();
        let results = self
            .original_projected_hours
            .load_original_projected_hours_by_job_and_date(property_id, &job_ids, date_range);

        for result in results {
            if let Some(job_data) = job_list.job_data_mut(result.job_id()) {
                job_data
                    .projected_hours_mut()
                    .add_hours_to_date(result.shift_date(), result.hours());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ids::{LaborStructureId, PlannedShiftId};
    use super::*;
    use crate::engine::io::ports::{OriginalProjectedHoursResult, PlannedShiftQueryPort};
    use crate::engine::model::job_data::JobData;
    use crate::entity::labor_structure::LaborStructure;
    use crate::entity::labor_structure_sort_order::LaborStructureSortOrder;
    use crate::entity::planned_shift::PlannedShift;
    use joda_rs::{LocalDate, LocalDateTime};

    struct FakePlannedShiftQueryPort {
        shifts: Vec<PlannedShift>,
        hours: Vec<OriginalProjectedHoursResult>,
    }

    impl PlannedShiftQueryPort for FakePlannedShiftQueryPort {
        fn forecast_planned_shifts_for_jobs_and_dates(
            &self,
            _property_id: PropertyId,
            _job_ids: &[JobId],
            _date_range: &DateRange,
        ) -> Vec<PlannedShift> {
            self.shifts.clone()
        }

        fn original_projected_hours_by_job_and_date(
            &self,
            _property_id: PropertyId,
            _job_ids: &[JobId],
            _date_range: &DateRange,
        ) -> Vec<OriginalProjectedHoursResult> {
            self.hours.clone()
        }
    }

    fn job(id: u128) -> LaborStructure {
        LaborStructure::new(
            LaborStructureId::from_u128(id),
            format!("Job {id}"),
            false,
            None,
            None,
            None,
            false,
            Vec::<LaborStructureSortOrder>::new(),
            Vec::new(),
            None,
        )
    }

    #[test]
    fn routes_shifts_and_hours_to_the_matching_job_and_skips_unknown_jobs() {
        let date = LocalDate::of(2024, 1, 1);
        let port = FakePlannedShiftQueryPort {
            shifts: vec![
                PlannedShift::test(
                    PlannedShiftId::from_u128(1),
                    JobId::from_u128(1),
                    date,
                    LocalDateTime::of(2024, 1, 1, 9, 0, 0),
                    8.0,
                    None,
                ),
                PlannedShift::test(
                    PlannedShiftId::from_u128(2),
                    JobId::from_u128(99),
                    date,
                    LocalDateTime::of(2024, 1, 1, 9, 0, 0),
                    8.0,
                    None,
                ),
            ],
            hours: vec![
                OriginalProjectedHoursResult::new(JobId::from_u128(1), date, 6.0),
                OriginalProjectedHoursResult::new(JobId::from_u128(99), date, 6.0),
            ],
        };
        let loader = PlannedShiftLoader::new(
            ForecastPlannedShiftLoader::new(&port),
            OriginalProjectedHoursLoader::new(&port),
        );

        let mut job_list = JobList::new();
        job_list.add_job_data(JobData::new(job(1)));

        let date_range = DateRange::new(date, date);
        loader.load_planned_shifts(PropertyId::from_u128(1), &date_range, &mut job_list);

        let job_data = job_list.job_data(JobId::from_u128(1)).unwrap();
        assert_eq!(job_data.planned_shifts().len(), 1);
        assert_eq!(job_data.planned_shifts()[0].id(), PlannedShiftId::from_u128(1));
        assert_eq!(job_data.projected_hours().hours_for_date(date), 6.0);
    }
}
