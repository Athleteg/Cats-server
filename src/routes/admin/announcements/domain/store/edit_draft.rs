use super::super::draft::DraftContent;
use super::load_state::load_state;
use sqlx::PgConnection;

const MAX_EDIT_VERSION: i16 = 255;

pub(crate) enum EditOutcome {
    Updated { ver: i16 },
    NotFound,
    Published,
    Stale { current_ver: i16 },
    VersionExhausted,
}

pub(crate) async fn edit_draft(
    connection: &mut PgConnection,
    announcement_id: uuid::Uuid,
    admin_id: uuid::Uuid,
    expected_ver: i16,
    content: &DraftContent,
) -> Result<EditOutcome, sqlx::Error> {
    let updated_row = sqlx::query!(
        r#"
        UPDATE admin_announcements
        SET
            title = $4,
            text_content = $5,
            html_content = $6,
            ver = ver + 1
        WHERE id = $1
            AND created_by_admin_id = $2
            AND ver = $3
            AND ver < $7
            AND published_at IS NULL
        RETURNING ver
        "#,
        announcement_id,
        admin_id,
        expected_ver,
        content.title(),
        content.text_content(),
        content.html_content(),
        MAX_EDIT_VERSION
    )
    .fetch_optional(&mut *connection)
    .await?;

    if let Some(row) = updated_row {
        return Ok(EditOutcome::Updated { ver: row.ver });
    }

    match load_state(&mut *connection, announcement_id, admin_id).await? {
        None => Ok(EditOutcome::NotFound),
        Some((_, true)) => Ok(EditOutcome::Published),
        Some((current_ver, false)) if current_ver >= MAX_EDIT_VERSION => {
            Ok(EditOutcome::VersionExhausted)
        }
        Some((current_ver, false)) => Ok(EditOutcome::Stale { current_ver }),
    }
}
