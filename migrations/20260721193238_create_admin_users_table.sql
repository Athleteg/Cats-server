-- Create Admin Users table

CREATE TABLE admin_users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    username text NOT NULL UNIQUE,
    password_hash text NOT NULL,
    session_epoch integer NOT NULL DEFAULT 1,

    CONSTRAINT admin_users_username_chk
    CHECK (
        char_length(btrim(username)) > 0
        AND char_length(username) <= 256
    ),

    CONSTRAINT admin_users_password_hash_not_blank_chk
    CHECK (char_length(btrim(password_hash)) > 0),

    CONSTRAINT admin_users_session_epoch_positive_chk
    CHECK (session_epoch >= 1)
);
