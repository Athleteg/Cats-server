use super::super::{
    idempotency_key::IdempotencyKey, operation::OperationKey,
    request_error::IdempotencyRequestError, request_hash::RequestHash, store::AdminStore,
};
use super::{begin::BeginIdempotency, begin::begin};

pub(crate) async fn begin_admin(
    pg_pool: &sqlx::PgPool,
    admin_id: uuid::Uuid,
    operation_key: OperationKey,
    idempotency_key: IdempotencyKey,
    request_hash: RequestHash,
) -> Result<BeginIdempotency<AdminStore>, IdempotencyRequestError> {
    begin(
        pg_pool,
        AdminStore::new(admin_id),
        operation_key,
        idempotency_key,
        request_hash,
    )
    .await
}
