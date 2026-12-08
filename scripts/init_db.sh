#!/usr/bin/env bash

# THIS SCRIPT IS USED WHENEVER WE WANT TO RUN POSTGRES SEPARATELY FROM APP. 
# PRIMARILY, DURING LOCAL WORKS WITHOUT DOCKER COMPOSE USAGE.

# To print properties below use DEBUG=1 ./scripts/init_db.sh
if [[ "${DEBUG:-}" == "1" ]]; then
	set -x
fi
set -euo pipefail


if ! [ -x "$(command -v sqlx)" ]; then
	echo >&2 "Error: sqlx is not installed."
	echo >&2 "Use:"
	echo >&2 "cargo install sqlx-cli --no-default-features --features rustls,postgres"
	echo >&2 "to install it."
	exit 1
fi


# Check if custom params have been set, otherwise use default vals.
DB_PORT="${POSTGRES_PORT:-5432}"
SUPERUSER="${SUPERUSER:-postgres}"
SUPERUSER_PWD="${SUPERUSER_PWD:-password}"

APP_USER="${APP_USER:-appuser}"
APP_USER_PWD="${APP_USER_PWD:-secret}"
APP_DB_NAME="${APP_DB_NAME:-cats}"


# Allow to skip Docker if a dockerized Postgres database is already running
if [[ -z "${SKIP_DOCKER:-}" ]]
then
	# Launch PostgreSQL using docker
	CONTAINER_NAME="${CONTAINER_NAME:-cats-postgres-local}"
	docker run \
		--env "POSTGRES_USER=${SUPERUSER}" \
		--env "POSTGRES_PASSWORD=${SUPERUSER_PWD}" \
		--health-cmd="pg_isready -U ${SUPERUSER} || exit 1" \
		--health-interval=1s \
		--health-timeout=5s \
		--health-retries=5 \
		--publish "127.0.0.1:${DB_PORT}:5432" \
		--detach \
		--name "${CONTAINER_NAME}" \
		postgres:18.4-bookworm -N 1000
	# ^ Increased maximum number of connections for testing purposes

	# Wait for Postgres to be ready to accept connections
	until [ \
		"$(docker inspect -f "{{.State.Health.Status}}" "${CONTAINER_NAME}")" == \
		"healthy" \
	]; do
		>&2 echo "Postgres is still unavailable - sleeping"
		sleep 1
	done


	# Create the application user
	CREATE_QUERY="CREATE USER ${APP_USER} WITH PASSWORD '${APP_USER_PWD}';"
	docker exec -i "${CONTAINER_NAME}" psql -U "${SUPERUSER}" -c "${CREATE_QUERY}"

	# Grant create db privileges to the app user
	GRANT_QUERY="ALTER USER ${APP_USER} CREATEDB;"
	docker exec -i "${CONTAINER_NAME}" psql -U "${SUPERUSER}" -c "${GRANT_QUERY}"
fi

>&2 echo "Postgres is up and running on port ${DB_PORT}!"

# Create and migrate DB
export DATABASE_URL="postgres://${APP_USER}:${APP_USER_PWD}@127.0.0.1:${DB_PORT}/${APP_DB_NAME}"
sqlx database create
sqlx migrate run

>&2 echo "Postgres has been migrated, ready to go!"