# Cats demo server

A small web server written in Rust with actix-web and PostgreSQL. It covers the basics of a user sign-up flow: people register, get a confirmation email, and confirm their address. There is also an admin area for writing and publishing announcements, changing the admin password, and a few background workers that send emails and clean up old data.

It is a demo project, so expect rough edges.

## What's inside

- `src/`: the server, the background workers (`src/bin/`), and the shared code.
- `migrations/`: SQL migrations for PostgreSQL.
- `tests/`: integration tests for the API and the admin area.
- `configs/`: environment files and Docker/Postgres settings.
- `scripts/init_db.sh`: starts a local PostgreSQL in Docker and creates the app database and user.
- `docs/delivery-semantics.md`: how email delivery and retries are meant to behave.

## Requirements

- Rust (edition 2024 or newer)
- Docker, for the local database and the compose setup
- `sqlx-cli` for migrations: `cargo install sqlx-cli --no-default-features --features rustls,postgres`

## Running it locally

1. Copy the example env files and fill in your own values:

   ```sh
   cp configs/local_dev.env.example configs/local_dev.env
   cp .env.example .env
   ```

2. Generate the two secret keys (they must be different and at least 64 bytes):

   ```sh
   openssl rand -base64 64 | tr -d '\n'
   ```

   Put one value in `APP_SESSION_SECRET_KEY` and another in `APP_CSRF_SECRET_KEY`.

3. Start PostgreSQL and create the database and user:

   ```sh
   ./scripts/init_db.sh
   ```

4. Run the migrations:

   ```sh
   sqlx migrate run
   ```

5. Start the server with the local settings:

   ```sh
   set -a; source configs/local_dev.env; set +a
   cargo run --bin cats
   ```

The server listens on `http://localhost:8000` by default.

To create an admin user, run `cargo run --bin create_admin` and follow the prompts.

## Running with Docker Compose

Copy the `*.example` files in `configs/docker/` and `configs/postgres/` to their names without `.example`, fill in the values, then run:

```sh
docker compose -f compose.dev.yml up --build
```

## Tests

```sh
cargo test --workspace --all-features
```

The tests need a running PostgreSQL. The CI workflow in `.github/workflows/` shows the environment they expect.

## Configuration

All settings come from environment variables. The `*.example` files list every variable with a short note. Real `.env` and `*.env` files are ignored by git and should never be committed.
