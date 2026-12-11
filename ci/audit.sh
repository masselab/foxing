#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cache="${CI_CACHE_DIR:-$HOME/.cache/foxing-ci}"
attempts="${CI_AUDIT_ATTEMPTS:-4}"
network_error="couldn't fetch|error sending request|error occurred when talking to the server|Could not resolve host|timed out|Connection reset"

mkdir -p "$cache/advisory-db"
export CI_EXTRA_MOUNT="$cache/advisory-db:/advisory-db"
db=/advisory-db/db

report="$(mktemp)"
trap 'rm -f "$report"' EXIT

for attempt in $(seq 1 "$attempts"); do
    status=0
    "$root/ci/run.sh" cargo audit --db "$db" --deny warnings "$@" 2>&1 | tee "$report" || status=$?
    if [ "$status" -eq 0 ]; then
        exit 0
    fi
    if ! grep -qE "$network_error" "$report"; then
        exit "$status"
    fi
    if [ "$attempt" -lt "$attempts" ]; then
        echo "ci/audit.sh: cargo audit could not reach the network (attempt $attempt/$attempts), retrying" >&2
        sleep $((attempt * 15))
    fi
done

if [ ! -d "$cache/advisory-db/db" ]; then
    echo "::error::cargo audit could not reach the network and there is no cached advisory database"
    exit 1
fi

echo "::warning::cargo audit could not reach the network, auditing offline against the cached advisory database (yanked crates are not checked)"
"$root/ci/run.sh" cargo audit --no-fetch --db "$db" --deny warnings "$@"
