use ids::{FlowPatternId, FlowPlanId, PropertyId};
use joda_rs::{DayOfWeek, LocalDate};
use std::collections::HashMap;

/// Which intraday curve applies on which day of the week.
///
/// Java holds seven discrete `sunFlowPattern..satFlowPattern` fields; a map
/// keyed by day of week says the same thing without the positional bookkeeping.
/// A day with no entry has no curve, and the flowed distributor plans nothing
/// for it rather than falling back to another day's shape.
///
/// `start_date` and `end_date` do not restrict which dates the plan applies to:
/// Java picks the curve by day of week alone.
pub struct FlowPlan {
    id: FlowPlanId,
    property_id: PropertyId,
    name: String,
    code: String,
    start_date: LocalDate,
    end_date: LocalDate,
    pattern_by_day: HashMap<DayOfWeek, FlowPatternId>,
}

impl FlowPlan {
    pub fn new(
        property_id: PropertyId,
        name: String,
        code: String,
        start_date: LocalDate,
        end_date: LocalDate,
        pattern_by_day: HashMap<DayOfWeek, FlowPatternId>,
    ) -> Self {
        Self {
            id: FlowPlanId::new(),
            property_id,
            name,
            code,
            start_date,
            end_date,
            pattern_by_day,
        }
    }

    pub fn id(&self) -> FlowPlanId {
        self.id
    }

    pub fn property_id(&self) -> PropertyId {
        self.property_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn start_date(&self) -> LocalDate {
        self.start_date
    }

    pub fn end_date(&self) -> LocalDate {
        self.end_date
    }

    /// The curve to use on `date`, if this plan covers that day of week.
    pub fn pattern_for_date(&self, date: LocalDate) -> Option<FlowPatternId> {
        self.pattern_for_day(date.day_of_week())
    }

    pub fn pattern_for_day(&self, day_of_week: DayOfWeek) -> Option<FlowPatternId> {
        self.pattern_by_day.get(&day_of_week).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow_plan_with(entries: Vec<(DayOfWeek, FlowPatternId)>) -> FlowPlan {
        FlowPlan::new(
            PropertyId::new(),
            "Standard".to_string(),
            "STD".to_string(),
            LocalDate::new(2013, 1, 1),
            LocalDate::new(2013, 12, 31),
            entries.into_iter().collect(),
        )
    }

    #[test]
    fn a_date_resolves_to_the_pattern_for_its_day_of_week() {
        let weekday_pattern = FlowPatternId::new();
        let weekend_pattern = FlowPatternId::new();
        let flow_plan = flow_plan_with(vec![
            (DayOfWeek::Thursday, weekday_pattern),
            (DayOfWeek::Saturday, weekend_pattern),
        ]);

        // 2013-07-25 is a Thursday, 2013-07-27 a Saturday.
        assert_eq!(
            flow_plan.pattern_for_date(LocalDate::new(2013, 7, 25)),
            Some(weekday_pattern)
        );
        assert_eq!(
            flow_plan.pattern_for_date(LocalDate::new(2013, 7, 27)),
            Some(weekend_pattern)
        );
    }

    #[test]
    fn a_day_the_flow_plan_does_not_cover_has_no_pattern() {
        let flow_plan = flow_plan_with(vec![(DayOfWeek::Thursday, FlowPatternId::new())]);

        // 2013-07-26 is a Friday.
        assert_eq!(flow_plan.pattern_for_date(LocalDate::new(2013, 7, 26)), None);
    }
}
