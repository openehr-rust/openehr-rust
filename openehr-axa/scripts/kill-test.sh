#!/bin/sh
# Kill the running service mid-commit, again and again, and check that nothing
# it acknowledged is lost (spec/conformance-runs.md, run 5).
#
#   sh openehr-axa/scripts/kill-test.sh
#
# Needs cargo and python3. Port 5183 must be free. The database is a new one in
# a temporary directory, which is kept when the test fails.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
state=$(mktemp -d)
(cd "$root/openehr-axa" && cargo run -q --locked --example generate_test_token) > "$state/token.txt"
(cd "$root/openehr-server" && cargo build -q --locked)
target=${CARGO_TARGET_DIR:-$root/openehr-server/target}
python3 -I "$root/openehr-axa/scripts/kill-test.py" "$target/debug/openehr-server" "$state" \
    "$(sed -n 's/^Authorization: //p' "$state/token.txt")" \
    "$(sed -n 's/^OPENEHR_PASETO_PUBLIC_KEYS=//p' "$state/token.txt")" \
    "$root/openehr-json/tests/fixtures/composition.json"
rm -rf "$state"
