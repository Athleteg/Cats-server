use super::super::draft::DraftContent;
use sqlx::PgConnection;

pub(crate) async fn create_draft(
    connection: &mut PgConnection,
    admin_id: uuid::Uuid,
    content: &DraftContent,
) -> Result<uuid::Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO admin_announcements (
            created_by_admin_id,
            title,
            text_content,
            html_content
        )
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
        admin_id,
        content.title(),
        content.text_content(),
        content.html_content()
    )
    .fetch_one(connection)
    .await
}
