use super::super::signal_handling::shutdown_signal;
use crate::common;
use sqlx::PgPool;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// One in-flight batch is bounded by statement_timeout (30s).
const SHUTDOWN_GRACE: Duration = Duration::from_secs(35);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

pub async fn run_maintenance_process(pool: PgPool) {
    let token = CancellationToken::new();
    let runner = async {
        tokio::join!(
            super::runner::run(pool.clone(), token.clone()),
            heartbeat_loop(&pool, &token),
        );
    };

    tokio::pin!(runner);

    tokio::select! {
        () = &mut runner => {}
        () = shutdown_signal() => {
            tracing::info!("shutdown signal received; stopping maintenance");
            token.cancel();
            if tokio::time::timeout(SHUTDOWN_GRACE, &mut runner).await.is_err() {
                tracing::warn!("maintenance shutdown grace expired");
            }
        }
    }
}

async fn heartbeat_loop(pool: &PgPool, token: &CancellationToken) {
    loop {
        if !pool.is_closed() {
            common::liveness::beat("maintenance_worker");
        }
        tokio::select! {
            () = tokio::time::sleep(HEARTBEAT_INTERVAL) => {}
            () = token.cancelled() => return,
        }
    }
}
