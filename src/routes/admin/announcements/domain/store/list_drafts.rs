use super::super::announcement_summary::DraftSummary;
use sqlx::PgConnection;

const LIST_DRAFTS_LIMIT: i64 = 20;

pub(crate) async fn list_drafts(
    connection: &mut PgConnection,
    admin_id: uuid::Uuid,
) -> Result<Vec<DraftSummary>, sqlx::Error> {
    sqlx::query_as!(
        DraftSummary,
        r#"
        SELECT
            id,
            title,
            ver,
            updated_at
        FROM admin_announcements
        WHERE created_by_admin_id = $1
            AND published_at IS NULL
        ORDER BY updated_at DESC, id DESC
        LIMIT $2
        "#,
        admin_id,
        LIST_DRAFTS_LIMIT
    )
    .fetch_all(connection)
    .await
}
