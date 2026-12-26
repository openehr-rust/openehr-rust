#!/bin/sh
# Minimal non-root entrypoint for the shared PostgreSQL 18 test image.
# Initializes `$PGDATA` on first start with SCRAM-SHA-256 authentication,
# creates `$POSTGRES_DB` against a local-socket-only temporary server so TCP
# readiness probes cannot race initialization (`db:C0.12`), and execs postgres.

set -eu

PGDATA="${PGDATA:-/var/lib/pgsql/data}"

if [ "${1:-postgres}" = "postgres" ] && [ ! -s "$PGDATA/PG_VERSION" ]; then
    if [ -z "${POSTGRES_PASSWORD:-}" ]; then
        printf '%s\n' "POSTGRES_PASSWORD must be set to initialize PostgreSQL" >&2
        exit 1
    fi
    POSTGRES_USER="${POSTGRES_USER:-postgres}"
    POSTGRES_DB="${POSTGRES_DB:-postgres}"

    pwfile=$(mktemp)
    trap 'rm -f "$pwfile"' EXIT
    umask 077
    printf '%s' "$POSTGRES_PASSWORD" >"$pwfile"

    initdb \
        --pgdata="$PGDATA" \
        --username="$POSTGRES_USER" \
        --pwfile="$pwfile" \
        --encoding=UTF8 \
        --locale=en_US.UTF-8 \
        --auth-local=scram-sha-256 \
        --auth-host=scram-sha-256 >/dev/null
    rm -f "$pwfile"
    trap - EXIT

    cat >>"$PGDATA/postgresql.conf" <<'EOF'
listen_addresses = '*'
password_encryption = 'scram-sha-256'
EOF

    cat >"$PGDATA/pg_hba.conf" <<'EOF'
local   all   all                 scram-sha-256
host    all   all   127.0.0.1/32  scram-sha-256
host    all   all   ::1/128       scram-sha-256
host    all   all   0.0.0.0/0     scram-sha-256
host    all   all   ::/0          scram-sha-256
EOF

    # Start temporarily on Unix socket only (TCP disabled) so external TCP
    # probes never answer before initialization finishes (`db:C0.12`).
    pg_ctl -D "$PGDATA" -o "-c listen_addresses=''" -w start >/dev/null
    if [ "$POSTGRES_DB" != "postgres" ]; then
        PGPASSWORD="$POSTGRES_PASSWORD" psql \
            -h /run/postgresql \
            -U "$POSTGRES_USER" \
            -d postgres \
            -v ON_ERROR_STOP=1 \
            -c "CREATE DATABASE \"$POSTGRES_DB\"" >/dev/null
    fi
    pg_ctl -D "$PGDATA" -m fast -w stop >/dev/null
fi

exec "$@" -D "$PGDATA"
