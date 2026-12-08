-- Create Admin Announcements table
-- A mutable draft that becomes immutable when published.

CREATE TABLE admin_announcements (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),

    created_by_admin_id uuid NOT NULL
    REFERENCES admin_users (id)
    ON DELETE RESTRICT,

    title text NOT NULL,
    text_content text NOT NULL,
    html_content text NOT NULL,

    -- Optimistic version for concurrent updates
    ver smallint NOT NULL DEFAULT 1,

    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    -- NULL means draft; non-NULL means published and immutable.
    published_at timestamptz,

    CONSTRAINT admin_announcements_version_range_chk
    CHECK (ver BETWEEN 1 AND 255),

    CONSTRAINT admin_announcements_title_size_bytes_chk
    CHECK (octet_length(title) BETWEEN 1 AND 512),

    CONSTRAINT admin_announcements_title_not_whitespace_chk
    CHECK (btrim(title) <> ''),

    -- 1,048,576 bytes = 1 MiB
    CONSTRAINT admin_announcements_text_size_bytes_chk
    CHECK (octet_length(text_content) BETWEEN 1 AND 1048576),

    CONSTRAINT admin_announcements_text_not_whitespace_chk
    CHECK (btrim(text_content) <> ''),

    -- 1,048,576 bytes = 1 MiB
    CONSTRAINT admin_announcements_html_size_bytes_chk
    CHECK (octet_length(html_content) BETWEEN 1 AND 1048576),

    CONSTRAINT admin_announcements_html_not_whitespace_chk
    CHECK (btrim(html_content) <> '')
);

CREATE INDEX admin_announcements_drafts_idx -- noqa: PG01
ON admin_announcements (
    created_by_admin_id,
    updated_at DESC,
    id DESC
)
WHERE published_at IS NULL;

-- Published announcements are global to all administrators.
CREATE INDEX admin_announcements_published_idx -- noqa: PG01
ON admin_announcements (
    published_at DESC,
    id DESC
)
WHERE published_at IS NOT NULL;
