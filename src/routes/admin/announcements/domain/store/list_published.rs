use super::super::announcement_summary::PublishedSummary;
use sqlx::PgConnection;

const LIST_PUBLISHED_LIMIT: i64 = 20;

pub(crate) async fn list_published(
    connection: &mut PgConnection,
) -> Result<Vec<PublishedSummary>, sqlx::Error> {
    sqlx::query_as!(
        PublishedSummary,
        r#"
        SELECT
            id,
            title,
            published_at AS "published_at!"
        FROM admin_announcements
        WHERE published_at IS NOT NULL
        ORDER BY published_at DESC, id DESC
        LIMIT $1
        "#,
        LIST_PUBLISHED_LIMIT
    )
    .fetch_all(connection)
    .await
}
