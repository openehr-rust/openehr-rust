#!/bin/sh
# Run a test against the real server (spec/conformance-runs.md, run 6).
#
#   sh openehr-axa/scripts/server-test.sh race-test
#   HTTP_FUZZ_SECONDS=240 SEED=2 sh openehr-axa/scripts/server-test.sh http-fuzz
#
# Needs cargo and python3. race-test uses ports 5183 and 5184, http-fuzz 5187.
# The database is a new one in a temporary directory, kept when the test fails.
set -eu
test=${1:?usage: server-test.sh race-test|http-fuzz}
root=$(cd "$(dirname "$0")/../.." && pwd)
state=$(mktemp -d)
(cd "$root/openehr-axa" && cargo run -q --locked --example generate_test_token) > "$state/token.txt"
(cd "$root/openehr-server" && cargo build -q --locked)
target=${CARGO_TARGET_DIR:-$root/openehr-server/target}
python3 -I "$root/openehr-axa/scripts/$test.py" "$target/debug/openehr-server" "$state" \
    "$(sed -n 's/^Authorization: //p' "$state/token.txt")" \
    "$(sed -n 's/^OPENEHR_PASETO_PUBLIC_KEYS=//p' "$state/token.txt")" \
    "$root/openehr-json/tests/fixtures/composition.json"
rm -rf "$state"
