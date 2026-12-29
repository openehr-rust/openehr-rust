# Run inside verify-store.sh's disposable primary container by restore_drill.rs.
# $1 is a new pg_basebackup directory. The source database has been dropped.
set -eu

# Wait for the archiver to finish the segment containing the later commit.
# Merely seeing the destination file is insufficient while cp is writing it.
last=$(psql -XAt -v ON_ERROR_STOP=1 -h 127.0.0.1 -U postgres -d openehr \
    -c 'SELECT pg_walfile_name(pg_switch_wal())')
attempts=0
until test -f "$PGDATA/pg_wal/archive_status/$last.done"; do
    attempts=$((attempts + 1))
    if [ "$attempts" -gt 60 ]; then
        echo "WAL segment $last did not finish archiving" >&2
        exit 1
    fi
    sleep 1
done
test -s "/var/lib/postgresql/archive/$last"

# Use the backed-up TLS settings and a separate port and data directory.
# Disable hot standby so pg_ctl waits until replay has reached the target.
cat >> "$1/postgresql.auto.conf" <<'EOF'
port = 5433
archive_mode = off
hot_standby = off
restore_command = 'cp /var/lib/postgresql/archive/%f %p'
recovery_target_name = 'openehr_drill'
recovery_target_action = 'promote'
EOF
touch "$1/recovery.signal"
pg_ctl -D "$1" -l "$1/recovery.log" -w start || {
    tail -40 "$1/recovery.log" >&2
    exit 1
}
