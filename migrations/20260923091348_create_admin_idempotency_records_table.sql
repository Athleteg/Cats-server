-- Create Admin Idempotency Records table

CREATE TABLE admin_idempotency_records (
    admin_id uuid NOT NULL
    REFERENCES admin_users (id)
    ON DELETE CASCADE,

    operation_key text NOT NULL,
    idempotency_key text NOT NULL,
    request_hash bytea NOT NULL,

    response_status_code smallint NOT NULL,

    response_headers jsonb NOT NULL,
    response_body bytea NOT NULL,

    created_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT admin_idempotency_operation_key_length_chk
    CHECK (octet_length(operation_key) BETWEEN 1 AND 100),

    CONSTRAINT admin_idempotency_idempotency_key_length_chk
    CHECK (octet_length(idempotency_key) BETWEEN 1 AND 255),

    CONSTRAINT admin_idempotency_request_hash_length_bytes_chk
    CHECK (octet_length(request_hash) = 32),

    CONSTRAINT admin_idempotency_response_status_code_range_chk
    CHECK (response_status_code BETWEEN 200 AND 599),

    CONSTRAINT admin_idempotency_response_headers_chk
    CHECK (
        CASE
            WHEN jsonb_typeof(response_headers) = 'array'
                THEN jsonb_array_length(response_headers) <= 16
            ELSE false
        END
    ),

    CONSTRAINT admin_idempotency_response_body_size_chk
    CHECK (octet_length(response_body) <= 65536),

    PRIMARY KEY (admin_id, operation_key, idempotency_key)
);

-- Supports retention cleanup of old idempotency records.
CREATE INDEX admin_idempotency_records_created_at_idx -- noqa: PG01
ON admin_idempotency_records (created_at);
