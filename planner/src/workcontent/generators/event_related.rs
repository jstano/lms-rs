use crate::workcontent::domain::job::Job;
use crate::workcontent::domain::planner_model::PlannerModel;
use crate::workcontent::generators::error::GenerationError;
use crate::workcontent::generators::work_generators::{WorkGenerator, WorkResults};
use std::any::Any;

/// Stands in for Java's `EventRelatedGenerator`, which is not ported: fails rather than
/// planning no work.
pub struct EventRelatedWorkGenerator;

impl WorkGenerator for EventRelatedWorkGenerator {
    fn generate_work(
        &self,
        _planner_model: &PlannerModel,
        _job: &Job,
    ) -> Result<WorkResults, GenerationError> {
        Err(GenerationError::EventRelatedNotSupported)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
