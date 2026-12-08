-- migrations/{timestamp}_create_users_table.sql
-- Create Users table

-- CREATE INFRA extensions, infra extensions to use once for whole DB.
CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS citext;

CREATE TABLE users (
    id uuid NOT NULL PRIMARY KEY DEFAULT gen_random_uuid(),
    email citext NOT NULL UNIQUE,
    username text NOT NULL UNIQUE,
    status text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),

    -- Must match admin_announcement_deliveries.recipient_email (<= 320 bytes):
    -- the publish fan-out copies users.email there, and one longer address
    -- would fail the whole publish transaction for every recipient.
    CONSTRAINT users_email_size_bytes_chk
    CHECK (octet_length(email::text) BETWEEN 1 AND 320),

    CONSTRAINT users_email_not_blank_chk
    CHECK (char_length(btrim(email::text)) > 0),

    -- Must match domain::UserName (MAX_USERNAME_CHAR_COUNT = 256, inclusive).
    CONSTRAINT users_username_chk
    CHECK (
        char_length(btrim(username)) > 0
        AND char_length(username) <= 256
    ),

    CONSTRAINT users_status_is_appropriate_chk
    CHECK (status IN ('pending_confirmation', 'confirmed'))
);

-- Supports retention of never-confirmed users
-- (partial: confirmed rows excluded).
CREATE INDEX users_pending_created_at_idx -- noqa: PG01
ON users (created_at)
WHERE status = 'pending_confirmation';
