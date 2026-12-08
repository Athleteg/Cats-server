use super::load_state::load_state;
use sqlx::PgConnection;

pub(crate) enum PublishOutcome {
    Published { queued_recipients: u64 },
    AlreadyPublished,
    NotFound,
    Stale { current_ver: i16 },
}

pub(crate) async fn publish_draft(
    connection: &mut PgConnection,
    announcement_id: uuid::Uuid,
    admin_id: uuid::Uuid,
    expected_ver: i16,
) -> Result<PublishOutcome, sqlx::Error> {
    // Publication deduplication boundary
    let published_row = sqlx::query!(
        r#"
        UPDATE admin_announcements
        SET published_at = now()
        WHERE id = $1
            AND created_by_admin_id = $2
            AND ver = $3
            AND published_at IS NULL
        RETURNING id
        "#,
        announcement_id,
        admin_id,
        expected_ver
    )
    .fetch_optional(&mut *connection)
    .await?;

    if published_row.is_none() {
        return match load_state(connection, announcement_id, admin_id).await? {
            None => Ok(PublishOutcome::NotFound),
            Some((_, true)) => Ok(PublishOutcome::AlreadyPublished),
            Some((current_ver, false)) => Ok(PublishOutcome::Stale { current_ver }),
        };
    }

    // Set-based fan-out:
    // - does not load all users into application memory;
    // - snapshots recipient email addresses;
    // - is committed atomically with publication;
    // - deduplicates through the unique constraint.
    //
    // Keep this predicate synchronized with the current eligibility
    // check in queue handler
    let inserted_queue_deliveries = sqlx::query!(
        r#"
        INSERT INTO admin_announcement_deliveries (
            announcement_id,
            recipient_user_id,
            recipient_email
        )
        SELECT
            $1,
            users.id,
            users.email
        FROM users
        WHERE users.status = 'confirmed'
        ON CONFLICT (announcement_id, recipient_user_id)
        DO NOTHING
        "#,
        announcement_id
    )
    .execute(connection)
    .await?;

    Ok(PublishOutcome::Published {
        queued_recipients: inserted_queue_deliveries.rows_affected(),
    })
}
