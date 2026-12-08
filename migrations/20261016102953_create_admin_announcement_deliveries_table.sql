-- Create Admin Announcement Deliveries table
-- One row represents delivery of one announcement to one recipient.

CREATE TABLE admin_announcement_deliveries (
    -- Generates automatically 1-2-3-4 etc
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,

    announcement_id UUID NOT NULL
    REFERENCES admin_announcements (id)
    ON DELETE RESTRICT,

    -- Nullable because deleting/anonymising a user may set it to NULL.
    recipient_user_id UUID
    REFERENCES users (id)
    ON DELETE SET NULL,

    -- Snapshot at publication time. It may later be redacted.
    -- Snapshot captured at publication time.
    -- Not a foreign key because it intentionally may differ from
    -- the user's future email address.
    recipient_email TEXT,

    status TEXT NOT NULL DEFAULT 'pending',
    attempt_count SMALLINT NOT NULL DEFAULT 0,

    available_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    -- Non-null only while a worker owns the task.
    lease_token UUID,
    lease_expires_at TIMESTAMPTZ,

    finished_at TIMESTAMPTZ,
    last_error TEXT,

    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT admin_announcement_delivery_recipient_uq
    UNIQUE (announcement_id, recipient_user_id),

    CONSTRAINT admin_announcement_delivery_recipient_email_size_bytes_chk
    CHECK (
        recipient_email IS NULL
        OR octet_length(recipient_email) BETWEEN 1 AND 320
    ),

    CONSTRAINT admin_announcement_delivery_status_chk
    CHECK (
        status IN (
            'pending',
            'processing',
            'sent',
            'skipped',
            'dead'
        )
    ),

    CONSTRAINT admin_announcement_delivery_attempts_chk
    CHECK (attempt_count BETWEEN 0 AND 255),

    CONSTRAINT admin_announcement_delivery_lease_chk
    CHECK (
        (
            status = 'processing'
            AND lease_token IS NOT NULL
            AND lease_expires_at IS NOT NULL
        )
        OR
        (
            status <> 'processing'
            AND lease_token IS NULL
            AND lease_expires_at IS NULL
        )
    ),

    CONSTRAINT admin_announcement_delivery_finished_chk
    CHECK (
        (
            status IN ('sent', 'skipped', 'dead')
            AND finished_at IS NOT NULL
        )
        OR
        (
            status IN ('pending', 'processing')
            AND finished_at IS NULL
        )
    ),

    -- 4 KiB
    CONSTRAINT admin_announcement_delivery_error_size_bytes_chk
    CHECK (
        last_error IS NULL
        OR octet_length(last_error) <= 4096
    )
);

CREATE INDEX admin_announcement_deliveries_pending_idx -- noqa: PG01
ON admin_announcement_deliveries (available_at, id)
WHERE status = 'pending';

CREATE INDEX admin_announcement_deliveries_expired_leases_idx -- noqa: PG01
ON admin_announcement_deliveries (lease_expires_at, id)
WHERE status = 'processing';

-- CREATE INDEX admin_announcement_deliveries_progress_idx -- noqa: PG01
-- ON admin_announcement_deliveries (announcement_id, status);

CREATE INDEX admin_announcement_deliveries_recipient_idx -- noqa: PG01
ON admin_announcement_deliveries (recipient_user_id)
WHERE recipient_user_id IS NOT NULL;

-- Supports bounded retention cleanup for terminal deliveries.
-- Pending and processing deliveries remain part of the active queue.
CREATE INDEX admin_announcement_deliveries_retention_idx -- noqa: PG01
ON admin_announcement_deliveries (
    finished_at,
    id
)
WHERE status IN ('sent', 'skipped', 'dead');
