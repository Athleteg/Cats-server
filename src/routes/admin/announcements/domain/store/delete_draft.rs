use super::load_state::load_state;
use sqlx::PgConnection;

pub(crate) enum DeleteOutcome {
    Deleted,
    NotFound,
    Published,
    Stale { current_ver: i16 },
}

pub(crate) async fn delete_draft(
    connection: &mut PgConnection,
    announcement_id: uuid::Uuid,
    admin_id: uuid::Uuid,
    expected_ver: i16,
) -> Result<DeleteOutcome, sqlx::Error> {
    let deleted_row = sqlx::query!(
        r#"
        DELETE FROM admin_announcements
        WHERE id = $1
            AND created_by_admin_id = $2
            AND ver = $3
            AND published_at IS NULL
        "#,
        announcement_id,
        admin_id,
        expected_ver
    )
    .execute(&mut *connection)
    .await?;

    if deleted_row.rows_affected() == 1 {
        return Ok(DeleteOutcome::Deleted);
    }

    match load_state(connection, announcement_id, admin_id).await? {
        None => Ok(DeleteOutcome::NotFound),
        Some((_, true)) => Ok(DeleteOutcome::Published),
        Some((current_ver, false)) => Ok(DeleteOutcome::Stale { current_ver }),
    }
}
