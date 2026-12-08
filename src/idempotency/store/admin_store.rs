use super::super::saved_response::SavedResponse;
use super::shared::{HeaderRow, IdempotencyStore, StoredRecord, header_rows};

pub(crate) struct AdminStore(uuid::Uuid);

impl AdminStore {
    pub(crate) fn new(id: uuid::Uuid) -> Self {
        Self(id)
    }
}

impl IdempotencyStore for AdminStore {
    const LOCK_NAMESPACE: &'static str = "admin";

    fn owner_id(&self) -> uuid::Uuid {
        self.0
    }

    async fn find(
        &self,
        connection: &mut sqlx::PgConnection,
        operation_key: &str,
        idempotency_key: &str,
    ) -> Result<Option<StoredRecord>, sqlx::Error> {
        sqlx::query_as!(
            StoredRecord,
            r#"
            SELECT
                request_hash,
                response_status_code,
                response_headers
                    AS "response_headers: sqlx::types::Json<Vec<HeaderRow>>",
                response_body
            FROM admin_idempotency_records
            WHERE admin_id = $1
                AND operation_key = $2
                AND idempotency_key = $3
            "#,
            self.0,
            operation_key,
            idempotency_key
        )
        .fetch_optional(connection)
        .await
    }

    async fn insert(
        &self,
        connection: &mut sqlx::PgConnection,
        operation_key: &str,
        idempotency_key: &str,
        request_hash: &[u8],
        response: &SavedResponse,
    ) -> Result<(), sqlx::Error> {
        // smallint is a storage detail; the domain type speaks u16.
        let status_code = i16::try_from(response.status_code())
            .map_err(|_| sqlx::Error::Encode("status code does not fit smallint".into()))?;

        sqlx::query!(
            r#"
            INSERT INTO admin_idempotency_records (
                admin_id,
                operation_key,
                idempotency_key,
                request_hash,
                response_status_code,
                response_headers,
                response_body
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
            self.0,
            operation_key,
            idempotency_key,
            request_hash,
            status_code,
            sqlx::types::Json(header_rows(response)) as _,
            response.body(),
        )
        .execute(connection)
        .await?;

        Ok(())
    }
}
