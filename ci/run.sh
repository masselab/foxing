#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
runner="${RUNNER_NAME:-local}"
cache="${CI_CACHE_DIR:-/opt/runner-cache}"

extra=()
if [ "${1:-}" = "--docker" ]; then
    shift
    extra=(--network host -v /var/run/docker.sock:/var/run/docker.sock)
fi

toolchain="$(awk -F'"' '/^channel/ {print $2}' "$root/rust-toolchain.toml")"
wasm_bindgen="$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/[^0-9.]/, ""); print; exit}' "$root/Cargo.lock")"
image="$(docker build -q \
    --build-arg RUST_TOOLCHAIN="$toolchain" \
    --build-arg WASM_BINDGEN_VERSION="$wasm_bindgen" \
    "$root/ci")"

for dir in registry git target; do
    mkdir -p "$cache/cargo-$dir-foxing-$runner"
done

exec docker run --rm --init --label "foxing-ci=$runner" --shm-size=1g \
    -v "$root:$root" -w "$root" \
    -v "$cache/cargo-registry-foxing-$runner:/usr/local/cargo/registry" \
    -v "$cache/cargo-git-foxing-$runner:/usr/local/cargo/git" \
    -v "$cache/cargo-target-foxing-$runner:/target" \
    -e CARGO_TARGET_DIR=/target \
    -e ISLANDS_TARGET_DIR=/target/islands \
    -e CARGO_INCREMENTAL=0 \
    -e CARGO_TERM_COLOR -e CARGO_PROFILE_DEV_DEBUG -e CARGO_PROFILE_TEST_DEBUG \
    -e RUNNER_NAME -e SMOKE_PORT -e COMPOSE_PROJECT_NAME -e FOXING_IMAGE \
    ${extra[@]+"${extra[@]}"} \
    "$image" "$@"
