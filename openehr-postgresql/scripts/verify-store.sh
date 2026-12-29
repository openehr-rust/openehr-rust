#!/bin/sh
# Runs the shared conformance suite — the same one `openehr-sqlite` runs on
# every `cargo test` — against a real PostgreSQL server, via the `Store`
# trait rather than raw SQL. This is what separates conformance level *Store*
# from *Schema* (openehr-store/spec/conformance.md): *Schema* is
# `openehr-store/scripts/verify-schema.sh postgresql`, the generated DDL
# executed and its append-only tables observed refusing a mutation, both
# checked with `psql` and no Rust code involved; *Store* is this script,
# `openehr-postgresql`'s own `PostgresqlStore` committing, reading, and
# refusing exactly what `conformance::run`/`run_ehr_status`/
# `run_is_modifiable_gate` assert of every engine that claims it.
#
#   usage: sh openehr-postgresql/scripts/verify-store.sh [command...]
#
# With no arguments it runs the ignored suite. With arguments it runs that
# command instead, with the same servers up and the same variables exported:
# `bin/test-coverage` and CI's `mutants` job use this, so there is one place
# that knows how these servers are provisioned (`W-25`).
#
# Requires podman and the `openssl` command used to
# create a short-lived private CA and server certificate. Provisions the server
# itself and tears it down after — a server somebody else prepared is a server
# whose state is not evidence, the same reason `verify-schema.sh` gives.
#
# Unlike `verify-schema.sh`'s own container, reached only through
# `podman exec psql` from inside the container's own network namespace, this
# one publishes its port to the host: `PostgresqlStore` is a real
# `postgres`-crate client making a real TCP connection from the *test
# process*, not a shell issuing commands inside the container.

set -eu

CONTAINER="${CONTAINER:-podman}"
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
# Single source of truth for pinned non-Docker, non-Google test images (W0.43).
# shellcheck source=../../containers/images.sh
. "$ROOT/containers/images.sh"
PASS="openehr_Passw0rd"
TLS_DIR=$(mktemp -d)
# Two runs must never share a name, even during cleanup after a failed start.
NAME="openehr-verify-store-postgresql-${TLS_DIR##*/}"
PLAIN_NAME="${NAME}-plain"
CLASSICAL_NAME="${NAME}-classical"

cleanup() {
    $CONTAINER rm -f "$NAME" "$PLAIN_NAME" "$CLASSICAL_NAME" >/dev/null 2>&1 || true
    rm -rf "$TLS_DIR"
}
trap cleanup EXIT

fail() {
    printf '\n  FAIL: %s\n' "$1" >&2
    printf '  --- last 40 lines of the postgresql container log ---\n' >&2
    $CONTAINER logs --tail 40 "$NAME" 2>&1 | sed 's/^/  | /' >&2 || true
    exit 1
}

# Mirrors `verify-schema.sh`'s own `await`: generous on purpose, and a
# real query against the target database rather than a liveness probe that
# can pass against the image's own temporary initialization server (see that
# script's own comment on the postgresql branch for the CI failure this
# guards against).
await() {
    i=0
    until "$@" >/dev/null 2>&1; do
        i=$((i + 1))
        if [ "$i" -gt 150 ]; then
            fail "PostgreSQL did not become ready within 300s"
        fi
        sleep 2
    done
}

IMAGE=$(ensure_postgresql_test_image "$CONTAINER" "$ROOT")

# A private CA and a server certificate for exactly `localhost`. The live
# negative cases use the same address with a different verification name, an
# unrelated CA, and a second server with TLS disabled. No test succeeds by
# disabling verification (`db:O10.18`).
openssl req -x509 -newkey rsa:2048 -sha256 -nodes -days 2 \
    -subj '/CN=openEHR PostgreSQL test CA' \
    -addext 'basicConstraints=critical,CA:TRUE' \
    -keyout "$TLS_DIR/ca.key" -out "$TLS_DIR/ca.crt" >/dev/null 2>&1
openssl req -newkey rsa:2048 -sha256 -nodes -subj '/CN=localhost' \
    -keyout "$TLS_DIR/server.key" -out "$TLS_DIR/server.csr" >/dev/null 2>&1
printf '%s\n' 'subjectAltName=DNS:localhost' 'extendedKeyUsage=serverAuth' \
    >"$TLS_DIR/server.ext"
openssl x509 -req -sha256 -days 2 -in "$TLS_DIR/server.csr" \
    -CA "$TLS_DIR/ca.crt" -CAkey "$TLS_DIR/ca.key" -CAcreateserial \
    -extfile "$TLS_DIR/server.ext" -out "$TLS_DIR/server.crt" >/dev/null 2>&1
openssl req -x509 -newkey rsa:2048 -sha256 -nodes -days 2 \
    -subj '/CN=unrelated test CA' \
    -addext 'basicConstraints=critical,CA:TRUE' \
    -keyout "$TLS_DIR/wrong-ca.key" -out "$TLS_DIR/wrong-ca.crt" >/dev/null 2>&1

$CONTAINER run -d --rm --name "$NAME" -e POSTGRES_PASSWORD="$PASS" \
    -e POSTGRES_DB=openehr -p "127.0.0.1::5432" \
    -p "127.0.0.1::5433" "$IMAGE" >/dev/null

pg() { $CONTAINER exec -e PGPASSWORD="$PASS" "$NAME" psql -h 127.0.0.1 -U postgres -d openehr "$@"; }
await pg -c 'SELECT 1'

# PostgreSQL requires its private key to be owned by the server user and not
# readable by anyone else. Stream via stdin as the container's own non-root
# `postgres` user (26:26) with restrictive umask, then restart under TLS.
$CONTAINER exec -i "$NAME" sh -c 'cat > /var/lib/postgresql/server.crt && chmod 644 /var/lib/postgresql/server.crt' <"$TLS_DIR/server.crt"
$CONTAINER exec -i "$NAME" sh -c 'umask 077 && cat > /var/lib/postgresql/server.key && chmod 600 /var/lib/postgresql/server.key' <"$TLS_DIR/server.key"
pg -c "ALTER SYSTEM SET ssl = 'on'"
pg -c "ALTER SYSTEM SET ssl_cert_file = '/var/lib/postgresql/server.crt'"
pg -c "ALTER SYSTEM SET ssl_key_file = '/var/lib/postgresql/server.key'"
# The main server offers the hybrid group and nothing else (`db:O10.22`), so
# every connection the suite makes is evidence that the client negotiates it.
# PostgreSQL 18's own default (`X25519:prime256v1`) does not offer it at all.
pg -c "ALTER SYSTEM SET ssl_groups = 'X25519MLKEM768'"
# The recovery drill starts a second cluster on 5433 from a base backup
# and the primary's completed WAL segments. Both live only in this container.
$CONTAINER exec "$NAME" mkdir -m 700 /var/lib/postgresql/archive
# pg_basebackup uses the replication protocol. Allow it only on the
# disposable primary's Unix socket, with the same SCRAM requirement.
$CONTAINER exec "$NAME" sh -c 'echo "local replication postgres scram-sha-256" >> "$PGDATA/pg_hba.conf"'
pg -c "ALTER SYSTEM SET archive_mode = 'on'"
pg -c "ALTER SYSTEM SET archive_command = 'test ! -f /var/lib/postgresql/archive/%f && cp %p /var/lib/postgresql/archive/%f'"
$CONTAINER restart "$NAME" >/dev/null
await pg -c 'SELECT 1'

# A second TLS server left on PostgreSQL's default groups: an older peer must
# still be reachable (`db:O10.22`).
$CONTAINER run -d --rm --name "$CLASSICAL_NAME" -e POSTGRES_PASSWORD="$PASS" \
    -e POSTGRES_DB=openehr -p "127.0.0.1::5432" "$IMAGE" >/dev/null
pg_classical() { $CONTAINER exec -e PGPASSWORD="$PASS" "$CLASSICAL_NAME" psql -h 127.0.0.1 -U postgres -d openehr "$@"; }
await pg_classical -c 'SELECT 1'
$CONTAINER exec -i "$CLASSICAL_NAME" sh -c 'cat > /var/lib/postgresql/server.crt && chmod 644 /var/lib/postgresql/server.crt' <"$TLS_DIR/server.crt"
$CONTAINER exec -i "$CLASSICAL_NAME" sh -c 'umask 077 && cat > /var/lib/postgresql/server.key && chmod 600 /var/lib/postgresql/server.key' <"$TLS_DIR/server.key"
pg_classical -c "ALTER SYSTEM SET ssl = 'on'"
pg_classical -c "ALTER SYSTEM SET ssl_cert_file = '/var/lib/postgresql/server.crt'"
pg_classical -c "ALTER SYSTEM SET ssl_key_file = '/var/lib/postgresql/server.key'"
$CONTAINER restart "$CLASSICAL_NAME" >/dev/null
await pg_classical -c 'SELECT 1'

$CONTAINER run -d --rm --name "$PLAIN_NAME" -e POSTGRES_PASSWORD="$PASS" \
    -e POSTGRES_DB=openehr -p "127.0.0.1::5432" "$IMAGE" >/dev/null
pg_plain() { $CONTAINER exec -e PGPASSWORD="$PASS" "$PLAIN_NAME" psql -h 127.0.0.1 -U postgres -d openehr "$@"; }
await pg_plain -c 'SELECT 1'

# Ask the runtime to allocate loopback ports and read them after the TLS
# restarts. Fixed host ports collided with other local test servers.
published_port() {
    binding=$($CONTAINER port "$1" "$2/tcp")
    number=${binding#127.0.0.1:}
    case "$number" in
        ''|*[!0-9]*) fail "unexpected loopback binding for $1: $binding" ;;
    esac
    printf '%s\n' "$number"
}
PORT=$(published_port "$NAME" 5432)
RECOVERY_PORT=$(published_port "$NAME" 5433)
PLAIN_PORT=$(published_port "$PLAIN_NAME" 5432)
CLASSICAL_PORT=$(published_port "$CLASSICAL_NAME" 5432)

export OPENEHR_POSTGRESQL_URL="host=localhost hostaddr=127.0.0.1 port=${PORT} user=postgres password=${PASS} dbname=openehr"
export OPENEHR_POSTGRESQL_WRONG_HOST_URL="host=wrong.example hostaddr=127.0.0.1 port=${PORT} user=postgres password=${PASS} dbname=openehr"
export OPENEHR_POSTGRESQL_PLAINTEXT_URL="host=localhost hostaddr=127.0.0.1 port=${PLAIN_PORT} user=postgres password=${PASS} dbname=openehr sslmode=disable"
export OPENEHR_POSTGRESQL_CA="$TLS_DIR/ca.crt"
export OPENEHR_POSTGRESQL_CLASSICAL_URL="host=localhost hostaddr=127.0.0.1 port=${CLASSICAL_PORT} user=postgres password=${PASS} dbname=openehr"
# For tests/restore_drill.rs, including the recovered cluster's TLS endpoint.
export OPENEHR_POSTGRESQL_RECOVERY_URL="host=localhost hostaddr=127.0.0.1 port=${RECOVERY_PORT} user=postgres password=${PASS} dbname=openehr"
export OPENEHR_POSTGRESQL_CONTAINER="$NAME"
export OPENEHR_POSTGRESQL_PASSWORD="$PASS"
export OPENEHR_POSTGRESQL_WRONG_CA="$TLS_DIR/wrong-ca.crt"

# `--test-threads=1`: every test in `tests/store.rs` and `tests/
# concurrency.rs` drops and recreates the whole schema against this one
# shared server (`reset`, `tests/store.rs`'s own doc) rather than opening a
# throwaway database the way `SqliteStore::in_memory` lets `openehr-sqlite`'s
# own suite do per test. Running them concurrently would have one test's
# `DROP TABLE` firing while another is mid-commit. `tests/concurrency.rs`'s
# own within-one-test thread pools are unaffected — this flag limits how many
# *test functions* the harness runs at once, not threads a test spawns
# itself.
if [ "$#" -gt 0 ]; then
    "$@"
else
    cargo test --manifest-path "$ROOT/openehr-postgresql/Cargo.toml" \
        --test main -- \
        --ignored --test-threads=1
fi
