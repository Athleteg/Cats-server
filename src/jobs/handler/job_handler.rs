use super::{
    claimed_job::ClaimedJob, handler_error::JobHandlerError, handler_result::HandleResult,
};
use std::fmt::Display;

pub(crate) trait JobHandler<J>: Send + Sync
where
    J: Send + Sync,
{
    type Success: Send + Sync;
    type SkipReason: Display + Send + Sync;
    type Error: JobHandlerError;

    async fn handle(
        &self,
        claimed_job: &ClaimedJob<J>,
    ) -> Result<HandleResult<Self::Success, Self::SkipReason>, Self::Error>;
}
