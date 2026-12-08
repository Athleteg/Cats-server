-- Transactional outbox for user registration confirmation emails.

CREATE TABLE user_confirmation_emails (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,

    -- Nullable so user deletion can redact 
    -- PII while preserving audit/metrics if needed,
    -- or cascade cleanly via trigger below.
    user_id UUID
    REFERENCES users (id)
    ON DELETE SET NULL,

    recipient_email TEXT,

    status TEXT NOT NULL DEFAULT 'pending',
    attempt_count SMALLINT NOT NULL DEFAULT 0,
    available_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    lease_token UUID,
    lease_expires_at TIMESTAMPTZ,

    finished_at TIMESTAMPTZ,
    last_error TEXT,

    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT user_confirmation_emails_recipient_email_size_chk
    CHECK (
        recipient_email IS NULL
        OR octet_length(recipient_email) BETWEEN 1 AND 320
    ),

    CONSTRAINT user_confirmation_emails_status_chk
    CHECK (status IN ('pending', 'processing', 'sent', 'skipped', 'dead')),

    CONSTRAINT user_confirmation_emails_attempts_chk
    CHECK (attempt_count BETWEEN 0 AND 255),

    CONSTRAINT user_confirmation_emails_lease_chk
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

    CONSTRAINT user_confirmation_emails_finished_chk
    CHECK (
        (status IN ('sent', 'skipped', 'dead') AND finished_at IS NOT NULL)
        OR
        (status IN ('pending', 'processing') AND finished_at IS NULL)
    ),

    CONSTRAINT user_confirmation_emails_error_size_bytes_chk
    CHECK (last_error IS NULL OR octet_length(last_error) <= 4096)
);

-- At most one active (pending/processing)
-- confirmation email per user at a time.
CREATE UNIQUE INDEX user_confirmation_emails_active_user_uq -- noqa: PG01
ON user_confirmation_emails (user_id)
WHERE user_id IS NOT NULL AND status IN ('pending', 'processing');

CREATE INDEX user_confirmation_emails_pending_idx -- noqa: PG01
ON user_confirmation_emails (available_at, id)
WHERE status = 'pending';

CREATE INDEX user_confirmation_emails_expired_leases_idx -- noqa: PG01
ON user_confirmation_emails (lease_expires_at, id)
WHERE status = 'processing';

CREATE INDEX user_confirmation_emails_user_created_idx -- noqa: PG01
ON user_confirmation_emails (user_id, created_at DESC)
WHERE user_id IS NOT NULL;

CREATE INDEX user_confirmation_emails_retention_idx -- noqa: PG01
ON user_confirmation_emails (finished_at, id)
WHERE status IN ('sent', 'skipped', 'dead');
