use super::{
    idempotency_error::DatabaseError, idempotency_key::IdempotencyKey, operation::OperationKey,
    request_error::IdempotencyRequestError, request_hash::RequestHash,
    saved_response::SavedResponse, store,
};

/// An open idempotency transaction that holds the advisory lock for one key.
///
/// It must end in exactly one of two ways:
/// - [`complete`](Self::complete): stores the response and commits it together
///   with the domain writes;
/// - [`abort`](Self::abort): rolls back the domain writes; nothing is stored, so
///   a retry with the same key runs the operation again.
///
/// If it is dropped without either call (for example because the client
/// disconnected and actix cancelled the handler), sqlx queues a rollback.
/// That is safe, but the advisory lock is only released when the connection is
/// reused or closed.
#[must_use = "idempotency work must be completed or aborted"]
pub(crate) struct IdempotencyWork<S>
where
    S: store::IdempotencyStore,
{
    store: S,
    operation_key: OperationKey,
    idempotency_key: IdempotencyKey,
    request_hash: RequestHash,
    transaction: sqlx::Transaction<'static, sqlx::Postgres>,
}

impl<S> IdempotencyWork<S>
where
    S: store::IdempotencyStore,
{
    pub(super) fn new(
        store: S,
        operation_key: OperationKey,
        idempotency_key: IdempotencyKey,
        request_hash: RequestHash,
        transaction: sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Self {
        Self {
            store,
            operation_key,
            idempotency_key,
            request_hash,
            transaction,
        }
    }
}

impl<S> IdempotencyWork<S>
where
    S: store::IdempotencyStore,
{
    /// The connection to run domain writes on. Everything written through it
    /// commits or rolls back together with the idempotency record.
    pub(crate) fn connection(&mut self) -> &mut sqlx::PgConnection {
        &mut self.transaction
    }

    /// Stores the response and commits it together with the domain writes.
    ///
    /// If the commit fails in an ambiguous way (the server may have committed),
    /// the caller returns 500. A retry with the same key then either replays the
    /// committed record or runs the operation again. Either result is correct.
    pub(crate) async fn complete(
        mut self,
        response: SavedResponse,
    ) -> Result<SavedResponse, IdempotencyRequestError> {
        self.store
            .insert(
                &mut self.transaction,
                self.operation_key.as_ref(),
                self.idempotency_key.as_ref(),
                self.request_hash.as_ref().as_slice(),
                &response,
            )
            .await
            .map_err(|source| {
                IdempotencyRequestError::internal(DatabaseError::SaveResponse(source))
            })?;

        self.transaction
            .commit()
            .await
            .map_err(|source| IdempotencyRequestError::internal(DatabaseError::Commit(source)))?;

        Ok(response)
    }

    /// Rolls back the domain writes and releases the advisory lock right away.
    ///
    /// Failures are not cached on purpose: a retry re-checks the current state
    /// (for example, a stale version may have been fixed in the meantime).
    pub(crate) async fn abort(self) {
        if let Err(error) = self.transaction.rollback().await {
            // The connection is probably broken. sqlx closes it instead of
            // returning it to the pool, which also releases the lock.
            tracing::warn!(
                ?error,
                "idempotency rollback failed; connection will be discarded"
            );
        }
    }
}
