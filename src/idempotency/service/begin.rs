use super::super::{
    advisory_lock, idempotency_error::DatabaseError, idempotency_key::IdempotencyKey,
    idempotency_work::IdempotencyWork, operation::OperationKey,
    request_error::IdempotencyRequestError, request_hash::RequestHash,
    saved_response::SavedResponse, store::IdempotencyStore,
};
use sqlx::PgConnection;

/// How long a duplicate request waits for the in-flight request with the same
/// key before giving up with `InProgress`.
///
/// Keep it well below the API pool `statement_timeout` (30s) and any proxy or
/// client timeout. A waiting request holds one API pool connection for up to
/// this long.
const LOCK_WAIT: &str = "5s";

/// SQLSTATE `lock_not_available`: raised when `lock_timeout` expires.
const LOCK_NOT_AVAILABLE: &str = "55P03";

pub(crate) enum BeginIdempotency<S>
where
    S: IdempotencyStore,
{
    /// No record exists: run the operation through the returned work.
    Execute(IdempotencyWork<S>),
    /// A record exists for the same request: return it without running anything.
    Replay(SavedResponse),
}

/// Starts an idempotent operation.
///
/// Flow: BEGIN -> advisory lock (bounded wait) -> find -> compare hash ->
/// Execute | Replay | RequestConflict.
///
/// # Isolation level: requires READ COMMITTED
///
/// This is correct ONLY under READ COMMITTED (the Postgres default; the pools in
/// `database::create` never change it).
///
/// A duplicate request blocks on the advisory lock. When the first request
/// commits, the lock is released, and the duplicate's next statement (`find`)
/// takes a NEW snapshot under READ COMMITTED. It therefore sees the record that
/// was just committed and replays it.
///
/// Under REPEATABLE READ or SERIALIZABLE, a single snapshot is taken by the
/// first statement of the transaction (`current_setting`, which runs BEFORE the
/// lock is taken). `find` would then NOT see the first request's record, and the
/// duplicate would run the operation again. Its INSERT would fail on the primary
/// key, or, for domain writes without a unique constraint, the effect would be duplicated.
pub(super) async fn begin<S>(
    pg_pool: &sqlx::PgPool,
    store: S,
    operation_key: OperationKey,
    idempotency_key: IdempotencyKey,
    request_hash: RequestHash,
) -> Result<BeginIdempotency<S>, IdempotencyRequestError>
where
    S: IdempotencyStore,
{
    // READ COMMITTED (the default). Do NOT add `SET TRANSACTION ISOLATION LEVEL`
    // here, and do not set `default_transaction_isolation` on the pool or role.
    // See the "Isolation level" section above.
    let mut tx = pg_pool.begin().await.map_err(|source| {
        IdempotencyRequestError::internal(DatabaseError::BeginTransaction(source))
    })?;

    let lock_id = advisory_lock::advisory_lock_id(&store, &operation_key, &idempotency_key);

    if let Err(err) = acquire_advisory_lock(&mut tx, lock_id).await {
        // A failed statement aborts the transaction, so nothing is worth keeping.
        discard(tx).await;
        return Err(err);
    }

    // Must run AFTER the lock is held. Under READ COMMITTED this statement gets
    // a fresh snapshot, so it sees a record committed by the request we just
    // waited for.
    let stored_record = match store
        .find(&mut tx, operation_key.as_ref(), idempotency_key.as_ref())
        .await
    {
        Ok(record) => record,
        Err(source) => {
            discard(tx).await;
            return Err(IdempotencyRequestError::internal(
                DatabaseError::LoadRecord(source),
            ));
        }
    };

    // First time we see this key: the caller runs the operation inside `tx`,
    // which still holds the advisory lock.
    let Some(stored_record) = stored_record else {
        return Ok(BeginIdempotency::Execute(IdempotencyWork::new(
            store,
            operation_key,
            idempotency_key,
            request_hash,
            tx,
        )));
    };

    // Same key, different request: the client reused the key incorrectly.
    if stored_record.request_hash.as_slice() != request_hash.as_ref() {
        discard(tx).await;
        return Err(IdempotencyRequestError::RequestConflict);
    }

    // Re-validated on read: a corrupted or hand-edited row becomes a 500,
    // never a malformed replay.
    let saved_response = match stored_record.into_saved_response() {
        Ok(response) => response,
        Err(source) => {
            discard(tx).await;
            return Err(IdempotencyRequestError::internal(source));
        }
    };

    // This transaction only read data. If the rollback fails, the stored
    // response is still valid, so replay it anyway.
    discard(tx).await;

    Ok(BeginIdempotency::Replay(saved_response))
}

/// Takes the transaction-scoped advisory lock, waiting at most `LOCK_WAIT`.
///
/// Returns `InProgress` if another request with the same key still holds the
/// lock when the wait ends. On success, `lock_timeout` is back at the pool profile's value.
async fn acquire_advisory_lock(
    connection: &mut PgConnection,
    lock_id: i64,
) -> Result<(), IdempotencyRequestError> {
    let lock_error =
        |source| IdempotencyRequestError::internal(DatabaseError::AcquireAdvisoryLock(source));

    // 1. Remember the pool's lock_timeout so the domain work afterwards runs
    // with the configured profile, not with LOCK_WAIT.
    let previous_lock_timeout: String = sqlx::query_scalar!(
        r#"
        SELECT current_setting('lock_timeout') AS "lock_timeout!"
        "#
    )
    .fetch_one(&mut *connection)
    .await
    .map_err(lock_error)?;

    // 2. Limit the wait. is_local = true: equivalent to SET LOCAL, reverted at COMMIT/ROLLBACK.
    sqlx::query_scalar!(
        r#"
        SELECT set_config('lock_timeout', $1, true) AS "lock_timeout!"
        "#,
        LOCK_WAIT
    )
    .fetch_one(&mut *connection)
    .await
    .map_err(lock_error)?;

    // 3. Take the lock and restore the timeout in ONE statement.
    //
    // - Static query: the void-returning function sits in FROM, and only the
    //   text result of set_config is selected, so the macros never see `void`.
    // - Ordering: the SELECT list is computed from the row the FROM function
    //   produces, so the lock is acquired (waiting up to LOCK_WAIT) BEFORE
    //   set_config restores the previous timeout. If the wait times out, the
    //   statement fails with 55P03 and the restore never runs; the transaction
    //   is aborted and discarded anyway.
    // - Blocking variant (not pg_try_*): a double-submit waits for the first
    //   request and then replays its response instead of getting a blank 409.
    match sqlx::query_scalar!(
        r#"
        SELECT set_config('lock_timeout', $2, true) AS "lock_timeout!"
        FROM pg_advisory_xact_lock($1)
        "#,
        lock_id,
        previous_lock_timeout
    )
    .fetch_one(connection)
    .await
    {
        Ok(_) => Ok(()),
        Err(source) if is_lock_timeout(&source) => Err(IdempotencyRequestError::InProgress),
        Err(source) => Err(lock_error(source)),
    }
}

fn is_lock_timeout(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|db| db.code())
        .is_some_and(|code| code == LOCK_NOT_AVAILABLE)
}

/// Best-effort rollback. If it fails, the connection is broken: sqlx closes it
/// instead of returning it to the pool, which releases the advisory lock.
async fn discard(tx: sqlx::Transaction<'static, sqlx::Postgres>) {
    if let Err(error) = tx.rollback().await {
        tracing::warn!(?error, "idempotency transaction rollback failed");
    }
}
