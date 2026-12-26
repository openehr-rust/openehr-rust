#!/bin/sh
# Minimal non-root entrypoint for the shared MySQL 8.4 test image.
# Initializes `$MYSQL_DATADIR` on first start, configures root and
# `$MYSQL_DATABASE` against a local-socket-only temporary server so TCP
# readiness probes cannot race initialization (`db:C0.12`), and execs mysqld.

set -eu

MYSQL_DATADIR="${MYSQL_DATADIR:-/var/lib/mysql}"
SOCKET="/run/mysqld/mysql.sock"
PIDFILE="/run/mysqld/mysqld.pid"

sql_escape() {
    printf '%s' "$1" | sed "s/'/''/g"
}

if [ "${1:-mysqld}" = "mysqld" ] && [ ! -d "$MYSQL_DATADIR/mysql" ]; then
    if [ -z "${MYSQL_ROOT_PASSWORD:-}" ]; then
        printf '%s\n' "MYSQL_ROOT_PASSWORD must be set to initialize MySQL" >&2
        exit 1
    fi

    mysqld --no-defaults --datadir="$MYSQL_DATADIR" --initialize-insecure >/dev/null

    # Start temporarily on Unix socket only (--skip-networking) so external TCP
    # probes never answer before initialization finishes (`db:C0.12`).
    mysqld --no-defaults \
        --datadir="$MYSQL_DATADIR" \
        --socket="$SOCKET" \
        --pid-file="$PIDFILE" \
        --skip-networking \
        --skip-mysqlx &
    tmp_pid=$!

    i=0
    until mysql --no-defaults --protocol=SOCKET --socket="$SOCKET" -uroot -e 'SELECT 1' >/dev/null 2>&1; do
        if ! kill -0 "$tmp_pid" 2>/dev/null; then
            wait "$tmp_pid" || true
            printf '%s\n' "temporary mysqld exited during initialization" >&2
            exit 1
        fi
        i=$((i + 1))
        if [ "$i" -gt 150 ]; then
            kill "$tmp_pid" 2>/dev/null || true
            wait "$tmp_pid" || true
            printf '%s\n' "temporary mysqld did not become ready within 150s" >&2
            exit 1
        fi
        sleep 1
    done

    escaped_pass=$(sql_escape "$MYSQL_ROOT_PASSWORD")
    {
        printf "ALTER USER 'root'@'localhost' IDENTIFIED BY '%s';\n" "$escaped_pass"
        printf "CREATE USER IF NOT EXISTS 'root'@'%%' IDENTIFIED BY '%s';\n" "$escaped_pass"
        printf "GRANT ALL PRIVILEGES ON *.* TO 'root'@'%%' WITH GRANT OPTION;\n"
        if [ -n "${MYSQL_DATABASE:-}" ]; then
            escaped_db=$(printf '%s' "$MYSQL_DATABASE" | sed 's/`/``/g')
            printf "CREATE DATABASE IF NOT EXISTS \`%s\` CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;\n" "$escaped_db"
        fi
        printf "FLUSH PRIVILEGES;\n"
        printf "SHUTDOWN;\n"
    } | mysql --no-defaults --protocol=SOCKET --socket="$SOCKET" -uroot >/dev/null

    wait "$tmp_pid"
fi

exec "$@" --no-defaults \
    --datadir="$MYSQL_DATADIR" \
    --socket="$SOCKET" \
    --pid-file="$PIDFILE" \
    --bind-address=0.0.0.0 \
    --port=3306 \
    --skip-mysqlx
