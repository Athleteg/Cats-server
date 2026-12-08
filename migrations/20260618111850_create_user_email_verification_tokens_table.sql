-- Create User Email Verification Tokens table

CREATE TABLE user_email_verification_tokens (
    token_hash bytea NOT NULL PRIMARY KEY,

    user_id uuid NOT NULL
    REFERENCES users (id)
    ON DELETE CASCADE,

    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,

    CONSTRAINT user_status_tokens_token_hash_len_chk
    CHECK (octet_length(token_hash) = 32),

    CONSTRAINT user_status_tokens_expires_at_chk
    CHECK (expires_at > created_at)
);

-- Supports ON DELETE CASCADE from users,
-- (otherwise a full table scan per deleted user).
CREATE INDEX user_email_verification_tokens_user_id_idx -- noqa: PG01
ON user_email_verification_tokens (user_id);

-- Supports retention cleanup of expired tokens.
CREATE INDEX user_email_verification_tokens_expires_at_idx -- noqa: PG01
ON user_email_verification_tokens (expires_at);
