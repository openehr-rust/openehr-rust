#!/bin/sh
# Non-root entrypoint for the shared MariaDB 11.4 test image.
#
# First start only: create the system tables, then set the root password and
# create `$MARIADB_DATABASE` with `mariadbd --bootstrap`, which reads SQL from
# standard input and exits. No server listens until both exist, so a readiness
# probe has nothing early to reach (`db:C0.12`).

set -eu

DATADIR=/var/lib/mysql
: "${MARIADB_ROOT_PASSWORD:?must be set to initialize MariaDB}"
: "${MARIADB_DATABASE:?must be set to initialize MariaDB}"

if [ ! -d "$DATADIR/mysql" ]; then
    # Quoted into SQL below; this image runs tests, so refuse what would need
    # escaping and do not guess at it.
    case "$MARIADB_ROOT_PASSWORD$MARIADB_DATABASE" in
    *[!A-Za-z0-9_.-]*)
        echo "the password and database name may hold only A-Z a-z 0-9 _ . -" >&2
        exit 1
        ;;
    esac

    mariadb-install-db --no-defaults --datadir="$DATADIR" \
        --auth-root-authentication-method=normal --skip-test-db >/dev/null

    # `--bootstrap` starts without the grant tables; the first FLUSH loads them,
    # and account statements are refused before it. One statement a line.
    mariadbd --no-defaults --datadir="$DATADIR" --bootstrap <<SQL
FLUSH PRIVILEGES;
ALTER USER 'root'@'localhost' IDENTIFIED BY '$MARIADB_ROOT_PASSWORD';
CREATE USER 'root'@'%' IDENTIFIED BY '$MARIADB_ROOT_PASSWORD';
GRANT ALL PRIVILEGES ON *.* TO 'root'@'%' WITH GRANT OPTION;
CREATE DATABASE \`$MARIADB_DATABASE\`;
SQL
fi

exec mariadbd --no-defaults \
    --datadir="$DATADIR" \
    --socket=/run/mariadb/mariadb.sock \
    --bind-address=0.0.0.0 \
    --port=3306
