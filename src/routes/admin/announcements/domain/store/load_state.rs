use sqlx::PgConnection;

pub(super) async fn load_state(
    connection: &mut PgConnection,
    announcement_id: uuid::Uuid,
    admin_id: uuid::Uuid,
) -> Result<Option<(i16, bool)>, sqlx::Error> {
    Ok(sqlx::query!(
        r#"
        SELECT
            ver,
            published_at IS NOT NULL AS "published!"
        FROM admin_announcements
        WHERE id = $1
            AND created_by_admin_id = $2
        "#,
        announcement_id,
        admin_id
    )
    .fetch_optional(connection)
    .await?
    .map(|row| (row.ver, row.published)))
}
