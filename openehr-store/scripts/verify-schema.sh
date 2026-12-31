#!/bin/sh
# Runs a dialect's generated DDL against the engine it names, and checks the
# three things a golden test cannot: that the engine parses it, that running it
# twice is a no-op, and that the append-only tables actually refuse.
#
# This is what separates conformance level *Schema* from *Dialect*
# (openehr-store/spec/conformance.md). It found A-13, A-14, and A-15.
#
#   usage: verify-schema.sh postgresql|mysql|mariadb|mssql|oracle
#
# Requires podman. Provisions the engine itself and
# tears it down after; it does not use an existing database, because a database
# somebody else prepared is a database whose state is not evidence.
#
# `mariadb` is a separate branch from `mysql` and must stay one. The MariaDB
# crate previously claimed Schema level citing this script, which at the time
# rejected the argument outright — so the documented reproducer could never have
# been run by anyone, and the DDL it would have run was MySQL's byte for byte.

set -eu

ENGINE="${1:?usage: verify-schema.sh postgresql|mysql|mariadb|mssql|oracle}"
CONTAINER="${CONTAINER:-podman}"
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
# Single source of truth for pinned non-Docker, non-Google test images (W0.43).
# shellcheck source=../../containers/images.sh
. "$ROOT/containers/images.sh"
NAME="openehr-verify-$ENGINE-$$"
PASS="openehr_Passw0rd"

sql=
cleanup() { rm -f "${sql:-}"; $CONTAINER rm -f "$NAME" >/dev/null 2>&1 || true; }
trap cleanup EXIT

# Every failure dumps the engine's own log. Without this the script reports
# *that* it failed and not *why*, which on a machine you cannot log into means
# the next step is a guess. Two CI failures were diagnosed by guessing before
# this was added; the second guess was wrong.
fail() {
    printf '\n  FAIL: %s\n' "$1" >&2
    printf '  --- last 40 lines of the %s container log ---\n' "$ENGINE" >&2
    $CONTAINER logs --tail 40 "$NAME" 2>&1 | sed 's/^/  | /' >&2 || true
    printf '  --- container state ---\n' >&2
    $CONTAINER ps -a --filter "name=$NAME" 2>&1 | sed 's/^/  | /' >&2 || true
    exit 1
}

# Waits for a command to succeed, then returns. Fails with the engine's log
# attached rather than a bare timeout.
#
# The budget is generous on purpose: a first-boot MySQL initializes far more
# slowly than MariaDB or PostgreSQL, and slowly again on a cold runner. A
# too-short wait and a genuinely broken engine look identical from here, so the
# wait is long enough that a timeout means something is actually wrong.
await() {
    what="$1"
    shift
    i=0
    until "$@" >/dev/null 2>&1; do
        state=$($CONTAINER inspect -f '{{.State.Status}}' "$NAME" 2>/dev/null || printf 'missing')
        case "$state" in
        running|created) ;;
        *) fail "$what container exited prematurely (state: $state)" ;;
        esac
        i=$((i + 1))
        if [ "$i" -gt 150 ]; then
            # Run the probe once more with its output kept. Without this the
            # timeout says only that the probe never succeeded, never why --
            # and "why" was, twice, something no amount of staring at the
            # script would have revealed.
            printf '\n  the last probe said:\n' >&2
            "$@" 2>&1 | sed 's/^/  | /' >&2 || true
            fail "$what did not become ready within 300s"
        fi
        sleep 2
    done
}

sql=$(mktemp) || exit 1
cargo run -q --manifest-path "$ROOT/openehr-$ENGINE/Cargo.toml" --example ddl >"$sql"

check_rows="SELECT count(*) FROM openehr_version v CROSS JOIN openehr_contribution c WHERE v.uid='vo1::sys::1' AND v.lifecycle_state_code='532' AND c.uid IN ('c1','c2') AND c.audit_committer_name='Committer'"

case "$ENGINE" in
postgresql)
  IMAGE=$(ensure_postgresql_test_image "$CONTAINER" "$ROOT")
  $CONTAINER run -d --name "$NAME" -e POSTGRES_PASSWORD="$PASS" \
    -e POSTGRES_DB=openehr "$IMAGE" >/dev/null
  # Readiness is a successful query against the *target database*, not
  # `pg_isready`. The official images run a temporary server during
  # initialization, and a liveness probe answers for it — before the real server
  # is up and before POSTGRES_DB exists. A probe that can pass while its subject
  # is absent is the same defect the schema check itself guards against
  # (`C0.12`), and it is what made the MySQL job fail in CI while passing
  # locally: the DDL ran against a database that did not exist yet.
  # Every connection is TCP, never the local socket. Two reasons, both learned
  # the hard way in CI:
  #
  #   * The socket path is not stable across images. The runner's MySQL served
  #     `/var/lib/mysql/mysql.sock` while the client defaulted elsewhere, so the
  #     probe never connected and the job burned its whole budget.
  #   * These images run a *temporary* server during initialization, and it is
  #     started with networking disabled. A socket probe can therefore answer
  #     from the temp server; a TCP probe cannot. That is the readiness race
  #     stated exactly (`C0.12`).
  pg() { $CONTAINER exec -e PGPASSWORD="$PASS" "$NAME" psql -h 127.0.0.1 -U postgres -d openehr "$@"; }
  await PostgreSQL pg -c 'SELECT 1'
  apply() {
    $CONTAINER exec -i -e PGPASSWORD="$PASS" "$NAME" \
      psql -h 127.0.0.1 -U postgres -d openehr -v ON_ERROR_STOP=1 -f - <"$sql"
  }
  # A row must exist before the mutations: a FOR EACH ROW trigger on zero rows
  # never fires, so an empty table reports refusal it never performed.
  seed() {
    $CONTAINER exec -i -e PGPASSWORD="$PASS" "$NAME" \
      psql -h 127.0.0.1 -U postgres -d openehr -v ON_ERROR_STOP=1 -q >/dev/null <<'SEED'
INSERT INTO openehr_ehr VALUES ('e1','sys','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z','st1','ac1');
INSERT INTO openehr_versioned_object VALUES ('vo1','e1','VERSIONED_COMPOSITION','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z');
INSERT INTO openehr_contribution (uid, ehr_id, audit_change_type_code, audit_system_id,
  audit_committer_name, audit_committer_json, audit_time_committed_text, audit_time_committed_utc, versions_json)
VALUES ('c1','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z','["vo1::sys::1"]');
INSERT INTO openehr_contribution (uid, ehr_id, audit_change_type_code, audit_system_id,
  audit_committer_name, audit_committer_json, audit_time_committed_text, audit_time_committed_utc, versions_json)
VALUES ('c2','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z','[]');
INSERT INTO openehr_version (uid, versioned_object_uid, creating_system_id, trunk_version, branch_number, branch_version,
  lifecycle_state_code, is_deleted, contribution_uid, audit_system_id,
  audit_change_type_code, audit_committer_json, audit_time_committed_text, data_json,
  chain_previous, chain_content, chain_digest)
VALUES ('vo1::sys::1','vo1','sys',1,0,0,'532',false,'c1','sys','249','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z',
  '{"z":1,"a":2,"magnitude":1.10,"dup":"first"}',
  decode(repeat('00',32),'hex'), decode(repeat('11',32),'hex'), decode(repeat('22',32),'hex'));
SEED
  }
  rows() { pg -Atc "$check_rows"; }
  json_out() { pg -Atc "SELECT data_json FROM openehr_version WHERE uid = 'vo1::sys::1'"; }
  refuse() { pg -c "$1" 2>&1 | grep -c 'append-only' || true; }
  ;;
mysql)
  IMAGE=$(ensure_mysql_test_image "$CONTAINER" "$ROOT")
  # Bounding `nofile` prevents `mysqld` on Linux runners with high descriptor
  # limits from stalling during startup.
  $CONTAINER run -d --name "$NAME" \
    --ulimit nofile=65536:65536 \
    -e MYSQL_ROOT_PASSWORD="$PASS" \
    -e MYSQL_DATABASE=openehr "$IMAGE" >/dev/null
  # Not `mysqladmin ping`: see the note in the postgresql branch. MySQL's
  # entrypoint starts a temporary server to run initialization, and ping answers
  # for it while MYSQL_DATABASE does not yet exist. This loop waits for a real
  # query against the real database.
  # TCP, not the socket: see the note in the postgresql branch. This is the
  # difference that made this job, and only this job, fail in CI.
  await MySQL "$CONTAINER" exec "$NAME" \
    mysql -h 127.0.0.1 --protocol=TCP -uroot -p"$PASS" openehr -e 'SELECT 1'
  my() {
    $CONTAINER exec -i "$NAME" \
      mysql -h 127.0.0.1 --protocol=TCP -uroot -p"$PASS" openehr "$@"
  }
  apply() { my <"$sql"; }
  seed() {
    my >/dev/null 2>&1 <<'SEED'
INSERT INTO openehr_ehr VALUES ('e1','sys','2026-01-01T00:00:00Z','2026-01-01 00:00:00','st1','ac1');
INSERT INTO openehr_versioned_object VALUES ('vo1','e1','VERSIONED_COMPOSITION','2026-01-01T00:00:00Z','2026-01-01 00:00:00');
INSERT INTO openehr_contribution (uid, ehr_id, audit_change_type_code, audit_system_id,
  audit_committer_name, audit_committer_json, audit_time_committed_text, audit_time_committed_utc, versions_json)
VALUES ('c1','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','2026-01-01 00:00:00','["vo1::sys::1"]');
INSERT INTO openehr_contribution (uid, ehr_id, audit_change_type_code, audit_system_id,
  audit_committer_name, audit_committer_json, audit_time_committed_text, audit_time_committed_utc, versions_json)
VALUES ('c2','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','2026-01-01 00:00:00','[]');
INSERT INTO openehr_version (uid, versioned_object_uid, creating_system_id, trunk_version, branch_number, branch_version,
  lifecycle_state_code, is_deleted, contribution_uid, audit_system_id,
  audit_change_type_code, audit_committer_json, audit_time_committed_text, data_json,
  chain_previous, chain_content, chain_digest)
VALUES ('vo1::sys::1','vo1','sys',1,0,0,'532',0,'c1','sys','249','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z',
  '{"z":1,"a":2,"magnitude":1.10,"dup":"first"}',
  UNHEX(REPEAT('00',32)), UNHEX(REPEAT('11',32)), UNHEX(REPEAT('22',32)));
SEED
  }
  rows() { my -Nse "$check_rows"; }
  json_out() { my -Nse "SELECT data_json FROM openehr_version WHERE uid = 'vo1::sys::1'"; }
  refuse() { my -e "$1" 2>&1 | grep -c 'append-only' || true; }
  ;;
mariadb)
  IMAGE=$(ensure_mariadb_test_image "$CONTAINER" "$ROOT")
  $CONTAINER run -d --name "$NAME" -e MARIADB_ROOT_PASSWORD="$PASS" \
    -e MARIADB_DATABASE=openehr "$IMAGE" >/dev/null
  # A real query against the real database, not `mariadb-admin ping`: see the
  # note in the postgresql branch. This branch happened to pass in CI, which is
  # luck rather than a difference — the same race is present.
  # TCP, not the socket: see the note in the postgresql branch.
  await MariaDB "$CONTAINER" exec "$NAME" \
    mariadb -h 127.0.0.1 --protocol=TCP -uroot -p"$PASS" openehr -e 'SELECT 1'
  # The client is `mariadb`, not `mysql`: MariaDB 11 renamed every binary and
  # the compatibility symlinks are deprecated. Using `mysql` here would work
  # today and break on the release that drops them, which is the sort of
  # difference this branch exists to keep visible.
  my() {
    $CONTAINER exec -i "$NAME" \
      mariadb -h 127.0.0.1 --protocol=TCP -uroot -p"$PASS" openehr "$@"
  }
  apply() { my <"$sql"; }
  seed() {
    my >/dev/null 2>&1 <<'SEED'
INSERT INTO openehr_ehr VALUES ('e1','sys','2026-01-01T00:00:00Z','2026-01-01 00:00:00','st1','ac1');
INSERT INTO openehr_versioned_object VALUES ('vo1','e1','VERSIONED_COMPOSITION','2026-01-01T00:00:00Z','2026-01-01 00:00:00');
INSERT INTO openehr_contribution (uid, ehr_id, audit_change_type_code, audit_system_id,
  audit_committer_name, audit_committer_json, audit_time_committed_text, audit_time_committed_utc, versions_json)
VALUES ('c1','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','2026-01-01 00:00:00','["vo1::sys::1"]');
INSERT INTO openehr_contribution (uid, ehr_id, audit_change_type_code, audit_system_id,
  audit_committer_name, audit_committer_json, audit_time_committed_text, audit_time_committed_utc, versions_json)
VALUES ('c2','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','2026-01-01 00:00:00','[]');
INSERT INTO openehr_version (uid, versioned_object_uid, creating_system_id, trunk_version, branch_number, branch_version,
  lifecycle_state_code, is_deleted, contribution_uid, audit_system_id,
  audit_change_type_code, audit_committer_json, audit_time_committed_text, data_json,
  chain_previous, chain_content, chain_digest)
VALUES ('vo1::sys::1','vo1','sys',1,0,0,'532',0,'c1','sys','249','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z',
  '{"z":1,"a":2,"magnitude":1.10,"dup":"first"}',
  UNHEX(REPEAT('00',32)), UNHEX(REPEAT('11',32)), UNHEX(REPEAT('22',32)));
SEED
  }
  rows() { my -Nse "$check_rows"; }
  json_out() { my -Nse "SELECT data_json FROM openehr_version WHERE uid = 'vo1::sys::1'"; }
  refuse() { my -e "$1" 2>&1 | grep -c 'append-only' || true; }
  ;;
mssql)
  IMAGE="$MSSQL_IMAGE"
  # `MSSQL_DB` (not `MSSQL_DATABASE` — no variable of that name exists) creates
  # the target database on first startup, so there is no separate
  # readiness-gated `CREATE DATABASE` step to race against the server's own
  # first-boot initialization.
  $CONTAINER run -d --name "$NAME" -e ACCEPT_EULA=Y \
    -e "MSSQL_SA_PASSWORD=${PASS}!1" -e MSSQL_DB=openehr "$IMAGE" >/dev/null
  # `-C` trusts the server's self-signed certificate: `sqlcmd` in this image
  # (mssql-tools18, the only tools this image has shipped since the 2022 CU14
  # / 2019 CU28 update in mid-2024) defaults to an encrypted connection, and
  # refusing to trust a certificate this same container generated a moment ago
  # would fail every command for a reason that has nothing to do with the
  # schema under test.
  #
  # `-b` ("terminate batch job if there is an error") is what makes `sqlcmd`'s
  # own exit code trustworthy: undecorated, it returns 0 for most in-batch
  # T-SQL errors and the `await` loop below reads by exit code, not output.
  # `-W` ("remove trailing spaces from a column"): without it, `sqlcmd`
  # right-pads every column's text to its display width, and an
  # `nvarchar(max)` column's is wide — found because `json_out`'s value
  # compared unequal to the literal it went in as, with the two printed
  # values looking identical until the trailing padding on one was counted
  # (M3.43/D-08's own check exists to catch exactly this class of thing,
  # just not the shape of it coming from the test harness rather than the
  # engine).
  ms() { $CONTAINER exec -i "$NAME" /opt/mssql-tools18/bin/sqlcmd -C -b -W -S localhost -U sa -P "${PASS}!1" "$@"; }
  # Not `ms -d openehr -Q 'SELECT 1'`: that was the first fix here and it was
  # still not enough. `MSSQL_DB` creates the target database asynchronously,
  # after the server starts accepting connections to `master` — a real CI
  # failure showed a login connecting to `openehr` succeed the moment the
  # database *existed*, while it was still mid-recovery ("Starting up
  # database 'openehr'", "Parallel redo is started") a couple of seconds from
  # actually being writable. A connection that succeeds is not the same claim
  # as a database that is online, and the gap between those two claims is
  # exactly `M3.17`/`T11.2` one level down.
  #
  # Reading `sys.databases.state_desc` from `master` sidesteps the ambiguity
  # entirely: it names the actual state a connection's mere success cannot,
  # and it does not require a connection *to* `openehr` to ask the question.
  ready() {
    out=$(ms -h -1 -Q "SET NOCOUNT ON; SELECT state_desc FROM sys.databases WHERE name = 'openehr'" 2>&1) || return 1
    case "$out" in
    *ONLINE*) return 0 ;;
    *) return 1 ;;
    esac
  }
  await "SQL Server" ready
  # `< "$sql"`, not `-i "$sql"`: this is the actual root cause behind every
  # earlier fix in this branch, found only once the diagnostics added for the
  # other two bugs finally showed it verbatim: "Sqlcmd: '/tmp/tmp.XXX':
  # Invalid filename." `-i` names a file for sqlcmd, *running inside the
  # container*, to open — but `$sql` is a path on the *host* (mktemp on the
  # runner), invisible inside the container's own filesystem. `apply` has
  # been silently applying no DDL at all since this branch's first commit:
  # every earlier "parses"/"idempotent" was this exact error, reported clean
  # because it matches neither `^Msg [0-9]+` nor the one `Sqlcmd: Error:`
  # shape already known. Piping via stdin instead crosses the boundary
  # correctly — `podman exec -i` forwards the host shell's redirected input
  # through to the container process, the same mechanism the postgresql,
  # mysql, and mariadb branches above already use for exactly this reason.
  #
  # apply_checked reports any `^Sqlcmd:` line, not only `Sqlcmd: Error:`:
  # this error shape had no "Error" in it, and matching only the one shape
  # already seen is how it went uncaught for four rounds of the wrong fix.
  apply() { ms -d openehr <"$sql"; }
  # A row must exist before the mutations: an `INSTEAD OF` trigger on zero rows
  # never fires, so an empty table reports refusal it never performed.
  #
  # Delivered as a file through `-i`, the same mechanism `apply` already uses
  # successfully, rather than piped over stdin: the two are documented as
  # equivalent, but a first CI run found the stdin form failing silently —
  # `set -eu` killed the script the instant `ms` returned non-zero here, before
  # `fail`'s own diagnostics could run, leaving no record of what SQL Server
  # actually objected to. Explicit failure text now, not a repeat of that.
  seed() {
    q=$(mktemp)
    cat >"$q" <<'SEED'
INSERT INTO [openehr_ehr] ([ehr_id],[system_id],[time_created_text],[ehr_status_uid],[ehr_access_uid])
VALUES ('e1','sys','2026-01-01T00:00:00Z','st1','ac1');
INSERT INTO [openehr_versioned_object] ([uid],[ehr_id],[rm_type],[time_created_text])
VALUES ('vo1','e1','VERSIONED_COMPOSITION','2026-01-01T00:00:00Z');
INSERT INTO [openehr_contribution] ([uid],[ehr_id],[audit_change_type_code],[audit_system_id],[audit_committer_name],[audit_committer_json],[audit_time_committed_text],[versions_json])
VALUES ('c1','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','["vo1::sys::1"]');
INSERT INTO [openehr_contribution] ([uid],[ehr_id],[audit_change_type_code],[audit_system_id],[audit_committer_name],[audit_committer_json],[audit_time_committed_text],[versions_json])
VALUES ('c2','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','[]');
INSERT INTO [openehr_version]
  ([uid],[versioned_object_uid],[creating_system_id],[trunk_version],[branch_number],[branch_version],
   [lifecycle_state_code],[is_deleted],[contribution_uid],[audit_system_id],
   [audit_change_type_code],[audit_committer_json],[audit_time_committed_text],[data_json],
   [chain_previous],[chain_content],[chain_digest])
VALUES ('vo1::sys::1','vo1','sys',1,0,0,'532',0,'c1','sys','249','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z',
  '{"z":1,"a":2,"magnitude":1.10,"dup":"first"}',
  0x0000000000000000000000000000000000000000000000000000000000000000,
  0x1111111111111111111111111111111111111111111111111111111111111111,
  0x2222222222222222222222222222222222222222222222222222222222222222);
SEED
    # `|| true` on the assignment itself, not just around it: `out=$(cmd)` is a
    # simple command whose exit status is `cmd`'s, and under `set -eu` that
    # aborts the script right here on any non-zero `-b` exit -- before the
    # `if` below, before `fail`'s diagnostics, before anything. This is
    # exactly what silenced the previous CI run's real error: the same trap,
    # moved but not actually sprung, since the first fix addressed *where*
    # the output went without addressing *that the assignment still killed
    # the script before reading it back*.
    # `< "$q"`, not `-i "$q"` — see the comment on `apply`'s own delivery
    # above. This was the actual root cause the diagnostics in this function
    # exist to have found: "Sqlcmd: '/tmp/tmp.XXX': Invalid filename.",
    # printed unconditionally below and matching neither grep this branch had
    # until now, which is exactly why `apply` reporting "parses"/"idempotent"
    # was never real: no DDL had been applied for either call to fail against.
    out=$(ms -d openehr <"$q" 2>&1) || fail "seed client failed: $out"
    rm -f "$q"
    printf '  seed() sqlcmd transcript:\n%s\n' "$out" >&2
    if printf '%s\n' "$out" | grep -qE '^(Msg [0-9]+|Sqlcmd:)'; then
      fail "seed insert failed: $out"
    fi
  }
  rows() { ms -d openehr -h -1 -Q "SET NOCOUNT ON; $check_rows"; }
  json_out() { ms -d openehr -h -1 -Q "SET NOCOUNT ON; SELECT [data_json] FROM [openehr_version] WHERE [uid] = 'vo1::sys::1'"; }
  refuse() { ms -d openehr -Q "$1" 2>&1 | grep -c 'append-only' || true; }
  ;;
oracle)
  IMAGE="$ORACLE_IMAGE"
  $CONTAINER run -d --name "$NAME" -e ORACLE_PASSWORD="$PASS" \
    -e APP_USER=openehr -e APP_USER_PASSWORD="$PASS" "$IMAGE" >/dev/null
  # The slowest of the five to initialize — a fresh *database*, not only a
  # fresh schema — so the 300s budget in `await` is what this engine actually
  # needs, not headroom kept for the others.
  #
  # `APP_USER`/`APP_USER_PASSWORD` create a user in the default pluggable
  # database, `FREEPDB1`, which the DDL runs against; nothing here uses `SYS`.
  # The image's own healthcheck watches the CDB coming up, not this app user
  # in this PDB, so it is not a substitute for the probe below.
  #
  # Every statement runs from a *file* copied into the container, never from
  # an inline `-Q`/heredoc piped through shell escaping: sqlplus's
  # substitution-variable parser reads a bare `:` — as in this schema's own
  # `vo1::sys::1` uid — as a bind-variable reference and aborts with
  # "SP2-0552: Bind variable ... not declared" once shell quoting has already
  # mangled the statement on its way in. `SET DEFINE OFF` turns that parser
  # off entirely; found by hitting the error first, not by reading ahead.
  ora_run() {
    tmp=$(mktemp)
    { printf 'SET DEFINE OFF\nWHENEVER OSERROR EXIT FAILURE\nWHENEVER SQLERROR EXIT FAILURE ROLLBACK\n'; cat "$1"; } >"$tmp"
    remote="/tmp/openehr-verify-$$.sql"
    $CONTAINER cp "$tmp" "$NAME:$remote" >/dev/null || return 1
    rm -f "$tmp"
    rc=0
    $CONTAINER exec -i "$NAME" sqlplus -L -s "openehr/${PASS}@//localhost/FREEPDB1" "@$remote" || rc=$?
    $CONTAINER exec "$NAME" rm -f "$remote" >/dev/null 2>&1 || true
    return "$rc"
  }
  # Not a bare exit-code check: sqlplus exits 0 even on a failed *connection*
  # (confirmed against this same image: `ORA-01109: database not open` while
  # the pluggable database is still mounting, exit code 0 regardless), so
  # `await`'s normal "the command failed" readiness test never fires and the
  # loop would return immediately, before the server can actually take a
  # query. Readiness here is instead read from the *output*.
  probe=$(mktemp)
  printf 'SET PAGESIZE 0 FEEDBACK OFF HEADING OFF\nSELECT 1 FROM dual;\n' >"$probe"
  ora_ready() { ora_run "$probe" 2>&1 | tr -d '[:space:]' | grep -qx 1; }
  await Oracle ora_ready
  rm -f "$probe"
  apply() { ora_run "$sql"; }
  # A row must exist before the mutations: a `FOR EACH ROW` trigger on zero
  # rows never fires, so an empty table reports refusal it never performed.
  # Oracle folds every unquoted identifier to uppercase; the DDL quotes all of
  # them lowercase, so every reference here must be quoted the same way or it
  # resolves to a table that does not exist (`ORA-00942`).
  seed() {
    q=$(mktemp)
    cat >"$q" <<'SEED'
INSERT INTO "openehr_ehr" ("ehr_id","system_id","time_created_text","ehr_status_uid","ehr_access_uid")
VALUES ('e1','sys','2026-01-01T00:00:00Z','st1','ac1');
INSERT INTO "openehr_versioned_object" ("uid","ehr_id","rm_type","time_created_text")
VALUES ('vo1','e1','VERSIONED_COMPOSITION','2026-01-01T00:00:00Z');
INSERT INTO "openehr_contribution" ("uid","ehr_id","audit_change_type_code","audit_system_id","audit_committer_name","audit_committer_json","audit_time_committed_text","versions_json")
VALUES ('c1','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','["vo1::sys::1"]');
INSERT INTO "openehr_contribution" ("uid","ehr_id","audit_change_type_code","audit_system_id","audit_committer_name","audit_committer_json","audit_time_committed_text","versions_json")
VALUES ('c2','e1','249','sys','Committer','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z','[]');
INSERT INTO "openehr_version"
  ("uid","versioned_object_uid","creating_system_id","trunk_version","branch_number","branch_version",
   "lifecycle_state_code","is_deleted","contribution_uid","audit_system_id",
   "audit_change_type_code","audit_committer_json","audit_time_committed_text","data_json",
   "chain_previous","chain_content","chain_digest")
VALUES ('vo1::sys::1','vo1','sys',1,0,0,'532',0,'c1','sys','249','{"_type":"PARTY_SELF"}','2026-01-01T00:00:00Z',
  '{"z":1,"a":2,"magnitude":1.10,"dup":"first"}',
  HEXTORAW(RPAD('00',64,'00')), HEXTORAW(RPAD('11',64,'11')), HEXTORAW(RPAD('22',64,'22')));
COMMIT;
SEED
    ora_run "$q" >/dev/null 2>&1
    rm -f "$q"
  }
  # `PAGESIZE 0`/`FEEDBACK OFF`/`HEADING OFF` strip everything sqlplus would
  # otherwise wrap around the one value under test; `LINESIZE`/`LONG`/
  # `LONGCHUNKSIZE` are set wide so the CLOB in `json_out` comes back on one
  # line rather than wrapped mid-string, which would fail the byte-exact
  # comparison for a reason that has nothing to do with the column's type.
  ora_query() {
    q=$(mktemp)
    printf 'SET PAGESIZE 0 FEEDBACK OFF HEADING OFF LINESIZE 32767 LONG 100000 LONGCHUNKSIZE 100000 TRIMSPOOL ON\n%s\n' "$1" >"$q"
    ora_run "$q" || return 1
    rm -f "$q"
  }
  rows() {
    quoted=$(printf '%s' "$check_rows" | sed -E 's/(openehr_version|openehr_contribution|uid|lifecycle_state_code|audit_committer_name)/"\1"/g')
    ora_query "$quoted;"
  }
  json_out() { ora_query 'SELECT "data_json" FROM "openehr_version" WHERE "uid" = '"'"'vo1::sys::1'"'"';'; }
  # The four mutation statements in the shared tail below are written once,
  # unquoted, for engines that fold or compare identifiers case-insensitively
  # by default. Oracle does not: the DDL quotes every identifier lowercase, so
  # an unquoted reference here folds to uppercase and resolves to no such
  # table (`ORA-00942`) rather than to the trigger under test — confirmed by
  # hitting exactly that error before adding this quoting.
  #
  # Plain literal substitution, not a `\b`-bounded regex: BSD `sed` (macOS,
  # used to develop and hand-verify this branch) has no `\b` token at all, and
  # a literal match is exact here anyway, since none of these five names is a
  # substring of anything else in the four fixed statements this is ever
  # called with.
  refuse() {
    q=$(mktemp)
    printf '%s' "$1" |
      sed -e 's/openehr_version/"openehr_version"/g' \
          -e 's/openehr_contribution/"openehr_contribution"/g' \
          -e 's/lifecycle_state_code/"lifecycle_state_code"/g' \
          -e 's/audit_committer_name/"audit_committer_name"/g' \
          -e 's/uid/"uid"/g' \
      >"$q"
    printf ';\n' >>"$q"
    ora_run "$q" 2>&1 | grep -c 'append-only' || true
    rm -f "$q"
  }
  ;;
*)
  fail "unknown engine '$ENGINE' (postgresql|mysql|mariadb|mssql|oracle)"
  ;;
esac

printf '%s: ' "$ENGINE"

# Never infer client success from the absence of a particular error string.
# SQL*Plus can also report failures on stdout with a successful status.
apply_checked() {
  out=$(apply 2>&1) || fail "$1 DDL client failed: $out"
  if printf '%s\n' "$out" | grep -Eq '(^|[[:space:]])(ERROR|FATAL|ORA-[0-9]+|SP2-[0-9]+|PLS-[0-9]+|Msg [0-9]+|Sqlcmd:)|created with compilation errors'; then
    fail "$1 DDL application reported errors: $out"
  fi
}

# One version joined to both contributions, with their original values.
# c2 has no referring version, so no foreign key can mask a missing trigger.
assert_rows() {
  actual=$(rows) || fail "could not count seeded rows"
  [ "$(printf '%s' "$actual" | tr -d '[:space:]')" = 2 ] || fail "seeded rows missing or changed: $actual"
}
apply_checked first
printf 'parses '
apply_checked second
printf 'idempotent '
seed
assert_rows

# M3.43: canonical JSON must come back as the bytes it went in as.
#
# The chain's content digest is SHA-256 over those bytes (M3.16), so a column
# that returns an equivalent document returns a value the digest cannot be
# recomputed from. The probe is built to fail loudly against a normalizing type:
# the keys are deliberately not sorted, and the magnitude carries a trailing
# zero that openEHR treats as precision (lib:J9.13).
#
# This is the check that does not depend on a list of bad type names. The
# denylist in `conformance::check_dialect` catches `jsonb` and `json` at
# `cargo test`; this catches whatever the engine actually does. D-08 was found
# because `jsonb` and MySQL's `JSON` were both in use and neither round-tripped
# — MySQL rewrote 1.10 as 1.1.
JSON_IN='{"z":1,"a":2,"magnitude":1.10,"dup":"first"}'
JSON_OUT=$(json_out)
[ "$JSON_OUT" = "$JSON_IN" ] || fail "canonical JSON did not round-trip (M3.43, D-08)
  in:  $JSON_IN
  out: $JSON_OUT"
printf 'json byte-exact '

# A text column, not `is_deleted`: PostgreSQL rejects `is_deleted = 1` as a type
# error at plan time, before any trigger fires, so the refusal counted would
# have been the wrong refusal. Booleans are exactly where these dialects differ.
for stmt in \
  "UPDATE openehr_version SET lifecycle_state_code = '523' WHERE uid = 'vo1::sys::1'" \
  "DELETE FROM openehr_version WHERE uid = 'vo1::sys::1'" \
  "UPDATE openehr_contribution SET audit_committer_name = 'x' WHERE uid = 'c1'" \
  "DELETE FROM openehr_contribution WHERE uid = 'c2'"; do
  refusals=$(refuse "$stmt") || fail "could not check refusal: $stmt"
  case "$refusals" in
    ''|0|*[!0-9]*) fail "missing append-only refusal: $stmt" ;;
  esac
  assert_rows
done
printf 'append-only enforced rows intact\n'
