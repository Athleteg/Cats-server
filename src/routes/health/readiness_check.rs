use actix_web::HttpResponse;
use actix_web::web;
use sqlx::PgPool;
use std::time::Duration;

const READINESS_TIMEOUT: Duration = Duration::from_secs(2);

/// Readiness probe: confirms PostgreSQL is reachable within `READINESS_TIMEOUT`.
pub(crate) async fn readiness_check(pg_pool: web::Data<PgPool>) -> HttpResponse {
    match tokio::time::timeout(
        READINESS_TIMEOUT,
        sqlx::query_scalar!("SELECT 1::int4 AS \"one!\"").fetch_one(pg_pool.as_ref()),
    )
    .await
    {
        Ok(Ok(1)) => HttpResponse::Ok().finish(),
        Ok(Ok(_)) => HttpResponse::ServiceUnavailable().finish(),
        Ok(Err(error)) => {
            tracing::warn!(%error, "readiness database check failed");
            HttpResponse::ServiceUnavailable().finish()
        }
        Err(_) => {
            tracing::warn!("readiness database check timed out");
            HttpResponse::ServiceUnavailable().finish()
        }
    }
}
