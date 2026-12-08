use super::handler::ClaimedJob;
use std::time::Duration;

pub(crate) trait DurableQueue: Send + Sync {
    type Job: std::fmt::Debug + Send + Sync;
    type Success: Send + Sync;
    type Error: std::error::Error + Send + Sync + 'static;

    async fn claim(
        &self,
        limit: usize,
        lease_duration: Duration,
        max_attempts: u8,
    ) -> Result<Vec<ClaimedJob<Self::Job>>, Self::Error>;

    async fn mark_succeeded(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        success: &Self::Success,
    ) -> Result<bool, Self::Error>;

    async fn mark_skipped(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        reason: &str,
    ) -> Result<bool, Self::Error>;

    async fn reschedule(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        delay: Duration,
        error: &str,
    ) -> Result<bool, Self::Error>;

    async fn mark_dead(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        error: &str,
    ) -> Result<bool, Self::Error>;

    async fn recover_expired(&self, limit: usize, max_attempts: u8) -> Result<u64, Self::Error>;
}
