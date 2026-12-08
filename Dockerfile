### 1. CHEF STAGE:
# We use the latest Rust stable release as base image.
FROM rust:1.95.0-bookworm AS chef
# Use cargo-chef to speed the cargo build by caching the dependencies: https://github.com/LukeMathWalker/cargo-chef
RUN cargo install --version 0.1.77 --locked cargo-chef
# Let's switch our working directory to `app` (equivalent to `cd app`)
# The `app` folder will be created for us by Docker in case it does not exist already.
WORKDIR /app


### 2. PLANNER STAGE:
FROM chef AS planner
# Copy all files from our working environment to our Docker image.
COPY . .
# Compute a lock-like file for our project.
RUN cargo chef prepare --recipe-path recipe.json


### 3. BUILDER STAGE:
FROM chef AS builder
# Copy the recipe of dependencies.
COPY --from=planner /app/recipe.json recipe.json
# Build our project dependencies, not our application! In case recipe has not been changed - it will reuse the cached cook artifact.
RUN cargo chef cook --release --locked --recipe-path recipe.json
# Up to this point, if our dependency tree stays the same, all layers should be cached.

COPY . .
# Set sqlx to offline mode to not depend on external DB
# Requires a committed .sqlx/ generated with: cargo sqlx prepare -- --all-targets
ENV SQLX_OFFLINE=true
# Let's build our binaries!
RUN cargo build --locked --release --bins


### 4. SQLX-CLI (built once, cached)
FROM chef AS sqlx-cli
RUN cargo install sqlx-cli --version 0.8.6 --locked --no-default-features --features rustls,postgres


### 5. MIGRATE (small image: sqlx binary + migrations only)
FROM debian:bookworm-slim AS migrate
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=sqlx-cli /usr/local/cargo/bin/sqlx /usr/local/bin/sqlx
COPY migrations ./migrations
RUN useradd --uid 10001 --shell /usr/sbin/nologin appuser
USER appuser
CMD ["sqlx", "migrate", "run"]


### 6. RUNTIME STAGE (API + worker + admin CLI):
FROM debian:bookworm-slim AS runtime
WORKDIR /app
# ca-certificates: needed to verify TLS certificates for outbound HTTPS (email provider).
# rm -rf lists: removes the apt package index (~20 MB) downloaded by `apt-get update`.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/*
# Create an appuser to restrict from root access.
# Run as an unprivileged user instead of root.
RUN useradd --create-home --uid 10001 --shell /usr/sbin/nologin appuser
# Copy the compiled binary from the builder environment to our runtime environment.
# Relative destinations resolve against WORKDIR (/app).
COPY --from=builder /app/target/release/cats ./cats
COPY --from=builder /app/target/release/announcement_worker ./announcement_worker
COPY --from=builder /app/target/release/confirmation_emails_worker ./confirmation_emails_worker
COPY --from=builder /app/target/release/create_admin ./create_admin
COPY --from=builder /app/target/release/maintenance_worker ./maintenance_worker

# Set the user for image.
USER appuser
# Documentation only; publishing still requires -p / `ports:`.
EXPOSE 8000
# When `docker run` is executed, launch the binary!
# Absolute path: keeps working even if someone overrides `working_dir`.
ENTRYPOINT ["/app/cats"]