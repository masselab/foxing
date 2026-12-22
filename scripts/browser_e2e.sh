#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cd "$root"
./scripts/build_islands.sh "$work/islands-pkg"
cargo build -p web
mkdir -p "$work/islands" "$work/ui-check"
mise run node-deps

export E2E_WORK_DIR="$work"
export E2E_WEB_BINARY="${CARGO_TARGET_DIR:-$root/target}/debug/web"
cd e2e
npx playwright test "$@"
