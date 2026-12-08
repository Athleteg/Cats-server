//! The single boundary between the framework-independent `idempotency` module
//! and actix-web. Nothing in `crate::idempotency` depends on actix.

use crate::idempotency::{
    self, BeginIdempotency, IdempotencyKey, IdempotencyRequestError, OperationKey, RequestHash,
    SavedResponse,
};
use actix_web::{
    HttpResponse, ResponseError,
    http::{StatusCode, header},
};

/// Runs an admin operation idempotently and returns the HTTP response.
///
/// - First request: runs `execute` inside the idempotency transaction, then
///   stores and commits its `SavedResponse` together with the domain writes.
/// - Repeated request (same key, same request hash): replays the stored
///   response without running `execute`.
/// - Concurrent duplicate: waits for the first request (bounded), then replays.
///   Requires READ COMMITTED; see `idempotency::service::begin`.
/// - `execute` returns `Err`: rolls back and stores nothing, so a retry with
///   the same key runs again.
///
/// Logs inside `execute` happen BEFORE commit. The "completed" event below is
/// the only proof that the operation is durable.
pub(crate) async fn run_admin<E, F>(
    pg_pool: &sqlx::PgPool,
    admin_id: uuid::Uuid,
    operation: OperationKey,
    key: IdempotencyKey,
    hash: RequestHash,
    execute: F,
) -> Result<HttpResponse, E>
where
    E: From<IdempotencyRequestError>,
    F: AsyncFnOnce(&mut sqlx::PgConnection) -> Result<SavedResponse, E>,
{
    let operation_name = operation.as_str();

    let (saved, replayed) =
        match idempotency::begin_admin(pg_pool, admin_id, operation, key, hash).await? {
            BeginIdempotency::Replay(saved) => (saved, true),
            BeginIdempotency::Execute(mut work) => match execute(work.connection()).await {
                Ok(saved) => (work.complete(saved).await?, false),
                Err(err) => {
                    work.abort().await;
                    return Err(err);
                }
            },
        };

    // Emitted only after COMMIT, or when replaying an already-committed result.
    tracing::info!(
        operation = operation_name,
        replayed,
        "idempotent admin operation completed"
    );

    Ok(replay(saved))
}

/// Converts a stored response into an actix response.
///
/// Infallible by contract: `SavedResponse` guarantees status 200..=599 (a subset
/// of what `StatusCode::from_u16` accepts, 100..=999), and `HeaderText`
/// guarantees a strict subset of `HeaderValue::from_str`'s alphabet. The
/// fallback below exists only so that a future invariant violation is logged
/// as a 500 instead of panicking. A panic would kill the actix worker thread
/// and drop its other in-flight connections.
fn replay(saved: SavedResponse) -> HttpResponse {
    match build(saved) {
        Ok(response) => response,
        Err(reason) => {
            tracing::error!(
                reason,
                "stored idempotent response cannot be converted to HTTP"
            );
            HttpResponse::InternalServerError().finish()
        }
    }
}

fn build(saved: SavedResponse) -> Result<HttpResponse, &'static str> {
    let status = StatusCode::from_u16(saved.status_code()).map_err(|_| "invalid status code")?;
    let mut builder = HttpResponse::build(status);

    // Convert explicitly. Otherwise actix's builder would store an invalid
    // value as a hidden error and return an error response later.
    if let Some(location) = saved.location() {
        builder.insert_header((header::LOCATION, header_value(location.as_str())?));
    }
    if let Some(content_type) = saved.content_type() {
        builder.insert_header((header::CONTENT_TYPE, header_value(content_type.as_str())?));
    }

    // The borrows above have ended, so the body can be moved out without copying.
    Ok(builder.body(saved.into_body()))
}

fn header_value(value: &str) -> Result<header::HeaderValue, &'static str> {
    header::HeaderValue::from_str(value).map_err(|_| "invalid header value")
}

/// Status codes follow draft-ietf-httpapi-idempotency-key-header:
/// 400 malformed key, 422 key reused with a different payload,
/// 409 still in progress (retry the same request later).
///
/// Bodies are empty on purpose: no internal detail reaches the client.
impl ResponseError for IdempotencyRequestError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::InvalidKey(_) => StatusCode::BAD_REQUEST,
            Self::RequestConflict => StatusCode::UNPROCESSABLE_ENTITY,
            Self::InProgress => StatusCode::CONFLICT,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let mut builder = HttpResponse::build(self.status_code());

        match self {
            Self::Internal(source) => {
                // Logged once here, so individual routes don't need to.
                tracing::error!(error = ?source, "internal idempotency failure");
            }
            Self::InProgress => {
                builder.insert_header((
                    header::RETRY_AFTER,
                    Self::IN_PROGRESS_RETRY_AFTER.as_secs().to_string(),
                ));
            }
            Self::InvalidKey(_) | Self::RequestConflict => {}
        }

        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_replays_as_303_with_location() {
        let saved = SavedResponse::redirect_to_path("/admin/announcements").unwrap();
        let res = replay(saved);
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            res.headers().get(header::LOCATION).unwrap(),
            "/admin/announcements"
        );
    }

    /// Pins the invariant `replay` relies on: every byte `HeaderText` accepts is
    /// accepted by actix. If someone widens `HeaderText`, this test fails.
    #[test]
    fn every_byte_allowed_by_header_text_converts() {
        let allowed: String = std::iter::once('\t')
            .chain((b' '..=b'~').map(char::from))
            .collect();
        let saved = SavedResponse::redirect_to_path(&format!("/a{allowed}")).unwrap();
        assert_eq!(replay(saved).status(), StatusCode::SEE_OTHER);
    }

    #[test]
    fn in_progress_maps_to_409_with_retry_after() {
        let res = IdempotencyRequestError::InProgress.error_response();
        assert_eq!(res.status(), StatusCode::CONFLICT);
        assert_eq!(res.headers().get(header::RETRY_AFTER).unwrap(), "5");
    }

    #[test]
    fn request_conflict_maps_to_422() {
        let res = IdempotencyRequestError::RequestConflict.error_response();
        assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert!(res.headers().get(header::RETRY_AFTER).is_none());
    }
}
