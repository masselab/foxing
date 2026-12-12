#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cd "$root"
./scripts/build_islands.sh "$work/islands-pkg"
cargo build -p web

export ADMIN_USERNAME=admin
export ADMIN_PASSWORD=islands-pass-123
export PORT="${ISLANDS_E2E_PORT:-3111}"
export DATABASE_URL="sqlite://$work/library.db?mode=rwc"
export LIBRARY_PATH="$work/library"
export PLUGINS_PATH="$work/plugins"
export ISLANDS_PATH="$work/islands-pkg"
export ISLANDS_E2E_PORT="$PORT"
export ISLANDS_E2E_SERVER="${CARGO_TARGET_DIR:-$root/target}/debug/web"

source "$root/scripts/lib/playwright.sh"
run_playwright "$@"
