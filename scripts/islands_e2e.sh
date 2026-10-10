#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
port="${ISLANDS_E2E_PORT:-3111}"
work="$(mktemp -d)"
server_pid=""

cleanup() {
    if [ -n "$server_pid" ]; then
        kill "$server_pid" 2>/dev/null || true
        wait "$server_pid" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT

cd "$root"
./scripts/build_islands.sh "$work/islands-pkg"
cargo build -p web

ADMIN_USERNAME=admin \
ADMIN_PASSWORD=islands-pass-123 \
PORT="$port" \
DATABASE_URL="sqlite://$work/library.db?mode=rwc" \
LIBRARY_PATH="$work/library" \
PLUGINS_PATH="$work/plugins" \
ISLANDS_PATH="$work/islands-pkg" \
    "${CARGO_TARGET_DIR:-$root/target}/debug/web" >"$work/server.log" 2>&1 &
server_pid=$!

for _ in $(seq 1 100); do
    if curl -fsS "http://127.0.0.1:$port/healthz" >/dev/null 2>&1; then
        break
    fi
    sleep 0.2
done
curl -fsS "http://127.0.0.1:$port/healthz" >/dev/null

ISLANDS_E2E_BASE_URL="http://127.0.0.1:$port" \
ISLANDS_E2E_USERNAME=admin \
ISLANDS_E2E_PASSWORD=islands-pass-123 \
    node scripts/islands_e2e.mjs
