use super::super::announcement::Announcement;
use sqlx::PgConnection;

pub(crate) async fn get(
    connection: &mut PgConnection,
    announcement_id: uuid::Uuid,
    admin_id: uuid::Uuid,
) -> Result<Option<Announcement>, sqlx::Error> {
    sqlx::query_as!(
        Announcement,
        r#"
        SELECT
            id,
            title,
            text_content,
            html_content,
            ver,
            created_at,
            updated_at,
            published_at
        FROM admin_announcements
        WHERE id = $1
            AND (
                created_by_admin_id = $2
                OR published_at IS NOT NULL
            )
        "#,
        announcement_id,
        admin_id
    )
    .fetch_optional(connection)
    .await
}
