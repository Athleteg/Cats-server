# Outbox Queue & Email Delivery Semantics

## Guarantee: At-Least-Once Delivery

Both `announcement_worker` (`admin_announcement_deliveries`) and `confirmation_emails_worker`
(`user_confirmation_emails`) provide **at-least-once** delivery, **not** exactly-once delivery.

## Why Duplicate Emails Can Occur

Sending an email crosses a network boundary into an external HTTP provider (Postmark) that does not
share a distributed transaction (2PC) with PostgreSQL and does not accept per-message idempotency keys
on `/email`.

Each job executes in three distinct phases:
1. **Claim (`status = 'processing'`)**: Worker acquires a time-bounded lease (`lease_token`, `lease_expires_at = now() + 90s`) and increments `attempt_count`.
2. **External Side Effect**: Handler sends `POST /email` inside a `30s` `execution_timeout` (`reqwest` timeout `10s`).
3. **Settlement (`mark_succeeded`)**: Worker updates `status = 'sent'` guarded by `WHERE lease_token = $2 AND lease_expires_at > now()`.

### The Duplicate Window
A recipient will receive a duplicate email if Postmark accepts and queues the HTTP request in Phase 2,
**and** Phase 3 does not commit—specifically when:
- The worker process crashes (`SIGKILL`, OOM, host reboot) after Postmark accepts the payload but before `mark_succeeded` commits.
- A network drop or slow TLS teardown causes `reqwest` or `execution_timeout` (`30s`) to time out after Postmark's server already accepted the request.
- PostgreSQL failsover or drops the settlement connection, leaving the row in `processing` until `recover_expired` re-queues it after `lease_expires_at` (`90s`).

## Domain-Specific Impact & Mitigations

- **Announcements (`admin_announcement_deliveries`)**:
  - Only the specific delivery row whose settlement failed is retried; already-settled (`sent`) rows are never re-claimed.
  - Before sending on retry, the handler re-checks `users.status = 'confirmed'` and `users.email = delivery.recipient_email`.
- **Registration Confirmation (`user_confirmation_emails`)**:
  - A retry mints a new verification token and inserts its SHA-256 hash into `user_email_verification_tokens`.
  - Because `token_hash` is the primary key, **both** the original and the retried confirmation links remain valid until *either* link is clicked. Once confirmed, `users.status = 'confirmed'` prevents reuse of any remaining token.
  - On a definite provider refusal (HTTP 4xx) the unused token hash is deleted. On 5xx,
    transport errors or timeouts it is kept, because the email may have been accepted;
    it expires after 24h and is purged by retention.

## Operational Tunables
To keep the duplicate window narrow:
- `EMAIL_CLIENT_RESPONSE_TIMEOUT_MILISEC` (`10s`) < `EXECUTION_TIMEOUT` (`30s`) < `LEASE_DURATION` (`90s`).
- Container `stop_grace_period` (`60s`) > `SHUTDOWN_GRACE` (`55s`) > `EXECUTION_TIMEOUT` (`30s`), allowing in-flight sends to settle cleanly during rolling deploys.