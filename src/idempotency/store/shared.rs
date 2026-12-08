use super::super::saved_response::{HeaderText, SavedResponse, SavedResponseError};

const LOCATION: &str = "location";
const CONTENT_TYPE: &str = "content-type";

/// JSONB shape of one stored header. This is a persistence format: changing it
/// requires a data migration, so it is deliberately not the domain type.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct HeaderRow {
    name: String,
    value: String,
}

pub(crate) struct StoredRecord {
    pub(crate) request_hash: Vec<u8>,
    pub(crate) response_status_code: i16,
    pub(crate) response_headers: sqlx::types::Json<Vec<HeaderRow>>,
    pub(crate) response_body: Vec<u8>,
}

impl StoredRecord {
    /// Re-validates on read: a corrupted or manually edited row is an internal
    /// error, never a malformed replay.
    pub(crate) fn into_saved_response(self) -> Result<SavedResponse, SavedResponseError> {
        let status = u16::try_from(self.response_status_code)
            .map_err(|_| SavedResponseError::NegativeStatusCode(self.response_status_code))?;

        let mut location = None;
        let mut content_type = None;

        for row in self.response_headers.0 {
            let slot = match row.name.to_ascii_lowercase().as_str() {
                LOCATION => &mut location,
                CONTENT_TYPE => &mut content_type,
                _ => return Err(SavedResponseError::UnknownHeader),
            };
            if slot.replace(HeaderText::parse(row.value)?).is_some() {
                return Err(SavedResponseError::DuplicateHeader);
            }
        }

        SavedResponse::restore(status, location, content_type, self.response_body)
    }
}

pub(crate) fn header_rows(response: &SavedResponse) -> Vec<HeaderRow> {
    [
        (LOCATION, response.location()),
        (CONTENT_TYPE, response.content_type()),
    ]
    .into_iter()
    .filter_map(|(name, value)| {
        value.map(|v| HeaderRow {
            name: name.to_owned(),
            value: v.as_str().to_owned(),
        })
    })
    .collect()
}

pub(crate) trait IdempotencyStore {
    const LOCK_NAMESPACE: &'static str;

    fn owner_id(&self) -> uuid::Uuid;

    async fn find(
        &self,
        connection: &mut sqlx::PgConnection,
        operation_key: &str,
        idempotency_key: &str,
    ) -> Result<Option<StoredRecord>, sqlx::Error>;

    async fn insert(
        &self,
        connection: &mut sqlx::PgConnection,
        operation_key: &str,
        idempotency_key: &str,
        request_hash: &[u8],
        response: &SavedResponse,
    ) -> Result<(), sqlx::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_rows_round_trip() {
        let original = SavedResponse::redirect_to_path("/admin/announcements").unwrap();
        let record = StoredRecord {
            request_hash: vec![0; 32],
            response_status_code: 303,
            response_headers: sqlx::types::Json(header_rows(&original)),
            response_body: Vec::new(),
        };
        let restored = record.into_saved_response().unwrap();
        assert_eq!(restored.status_code(), 303);
        assert_eq!(restored.location(), original.location());
    }

    #[test]
    fn unknown_stored_header_is_rejected() {
        let record = StoredRecord {
            request_hash: vec![0; 32],
            response_status_code: 200,
            response_headers: sqlx::types::Json(vec![HeaderRow {
                name: "set-cookie".to_owned(),
                value: "x=1".to_owned(),
            }]),
            response_body: Vec::new(),
        };
        assert!(matches!(
            record.into_saved_response(),
            Err(SavedResponseError::UnknownHeader)
        ));
    }

    #[test]
    fn content_type_round_trips_through_storage() {
        let record = StoredRecord {
            request_hash: vec![0; 32],
            response_status_code: 200,
            response_headers: sqlx::types::Json(vec![HeaderRow {
                name: "content-type".to_owned(),
                value: "application/json".to_owned(),
            }]),
            response_body: b"{}".to_vec(),
        };

        let restored = record.into_saved_response().unwrap();
        assert_eq!(
            restored.content_type().unwrap().as_str(),
            "application/json"
        );

        let rows = header_rows(&restored);
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn duplicate_stored_header_is_rejected() {
        let row = || HeaderRow {
            name: "location".to_owned(),
            value: "/a".to_owned(),
        };
        let record = StoredRecord {
            request_hash: vec![0; 32],
            response_status_code: 303,
            response_headers: sqlx::types::Json(vec![row(), row()]),
            response_body: Vec::new(),
        };
        assert!(matches!(
            record.into_saved_response(),
            Err(SavedResponseError::DuplicateHeader)
        ));
    }
}
