use super::{
    retention::{
        AdminIdempotencyRecords, AnnouncementDeliveries, ConfirmationEmails,
        EmailVerificationTokens, StalePendingUsers,
    },
    task::RetentionTask,
};
use sqlx::PgPool;
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// At most this many purges hit the database at once, regardless of task count.
const MAX_CONCURRENT_PURGES: usize = 1;
/// Budget exhausted: rows remain, continue soon.
const BACKLOG_DELAY: Duration = Duration::from_secs(60);
/// DB trouble: back off.
const FAILURE_DELAY: Duration = Duration::from_secs(15 * 60);
/// At most 10,000 rows are deleted during a normal cleanup run.
const MAX_BATCHES_PER_RUN: usize = 10;
const BATCH_PAUSE: Duration = Duration::from_millis(100);

enum Outcome {
    Complete,
    Backlog,
    Failed,
    Cancelled,
}

/// Runs all scheduled retention tasks (used directly by integration tests).
pub async fn run(pool: PgPool, token: CancellationToken) {
    let db_slots = Semaphore::new(MAX_CONCURRENT_PURGES);

    tokio::join!(
        run_loop::<AdminIdempotencyRecords>(&pool, &db_slots, &token),
        run_loop::<AnnouncementDeliveries>(&pool, &db_slots, &token),
        run_loop::<ConfirmationEmails>(&pool, &db_slots, &token),
        run_loop::<EmailVerificationTokens>(&pool, &db_slots, &token),
        run_loop::<StalePendingUsers>(&pool, &db_slots, &token)
    );
}

async fn run_loop<T: RetentionTask>(
    pool: &PgPool,
    db_slots: &Semaphore,
    token: &CancellationToken,
) {
    // Evaluated per monomorphization: a misconfigured task fails the build.
    const {
        assert!(T::BATCH_SIZE > 0, "BATCH_SIZE must be positive");
        assert!(!T::INTERVAL.is_zero(), "INTERVAL must be positive");
    }

    loop {
        let outcome = {
            let _slot = tokio::select! {
                slot = db_slots.acquire() => slot.expect("semaphore is never closed"),
                () = token.cancelled() => return,
            };
            run_once::<T>(pool, token).await
        };

        let delay = match outcome {
            Outcome::Complete => T::INTERVAL,
            Outcome::Backlog => BACKLOG_DELAY,
            Outcome::Failed => FAILURE_DELAY,
            Outcome::Cancelled => return,
        };

        if sleep_or_cancel(delay, token).await {
            return;
        }
    }
}

async fn run_once<T: RetentionTask>(pool: &PgPool, token: &CancellationToken) -> Outcome {
    let mut total = 0_u64;

    for _ in 0..MAX_BATCHES_PER_RUN {
        if token.is_cancelled() {
            return Outcome::Cancelled;
        }

        // Bounded server-side by the maintenance pool's statement_timeout.
        match T::purge_batch(pool, i64::from(T::BATCH_SIZE)).await {
            Ok(deleted) => {
                total = total.saturating_add(deleted);
                if deleted < u64::from(T::BATCH_SIZE) {
                    if total > 0 {
                        tracing::info!(task = T::NAME, deleted = total, "retention purge complete");
                    }
                    return Outcome::Complete;
                }
            }
            Err(error) => {
                tracing::error!(
                    task = T::NAME,
                    deleted = total,
                    error = ?error,
                    "retention purge failed"
                );
                return Outcome::Failed;
            }
        }

        if sleep_or_cancel(BATCH_PAUSE, token).await {
            return Outcome::Cancelled;
        }
    }

    tracing::warn!(
        task = T::NAME,
        deleted = total,
        "retention budget exhausted; rows remain"
    );
    Outcome::Backlog
}

async fn sleep_or_cancel(duration: Duration, token: &CancellationToken) -> bool {
    tokio::select! {
        () = tokio::time::sleep(duration) => false,
        () = token.cancelled() => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_names_are_unique() {
        let names = [
            AdminIdempotencyRecords::NAME,
            AnnouncementDeliveries::NAME,
            EmailVerificationTokens::NAME,
            ConfirmationEmails::NAME,
            StalePendingUsers::NAME,
        ];
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len());
    }
}
