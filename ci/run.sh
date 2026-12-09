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
if [ -n "${CI_EXTRA_MOUNT:-}" ]; then
    extra+=(-v "$CI_EXTRA_MOUNT")
fi

toolchain="$(awk -F'"' '/^channel/ {print $2}' "$root/rust-toolchain.toml")"
wasm_bindgen="$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/[^0-9.]/, ""); print; exit}' "$root/Cargo.lock")"
min_free_gb="${CI_MIN_FREE_GB:-12}"
target_reset_gb="${CI_TARGET_RESET_GB:-8}"
free_gb() { df -Pk "$cache" | awk 'NR == 2 { print int($4 / 1048576) }'; }

mkdir -p "$cache"
if [ "$(free_gb)" -lt "$min_free_gb" ]; then
    echo "ci/run.sh: $(free_gb) GB free under $cache, trimming the Docker build cache to reach ${min_free_gb} GB" >&2
    docker builder prune -f --min-free-space "${min_free_gb}gb" > /dev/null
fi

image="foxing-ci:$runner"
recipe="$(printf '%s\n%s\n' "$toolchain" "$wasm_bindgen" | cat - "$root/ci/Dockerfile" | sha256sum | cut -c1-16)"
built_recipe="$(docker image inspect -f '{{ index .Config.Labels "foxing-ci-recipe" }}' "$image" 2> /dev/null || true)"
if [ "$built_recipe" != "$recipe" ]; then
    docker build -q -t "$image" --label foxing-ci-image="$runner" --label foxing-ci-recipe="$recipe" \
        --build-arg RUST_TOOLCHAIN="$toolchain" \
        --build-arg WASM_BINDGEN_VERSION="$wasm_bindgen" \
        "$root/ci" > /dev/null
    docker image prune -f --filter "label=foxing-ci-image=$runner" > /dev/null
fi

for dir in registry git target; do
    mkdir -p "$cache/cargo-$dir-foxing-$runner"
done

if [ "$(free_gb)" -lt "$target_reset_gb" ]; then
    echo "ci/run.sh: only $(free_gb) GB free, clearing the cargo target cache" >&2
    docker run --rm -v "$cache/cargo-target-foxing-$runner:/target" "$image" find /target -mindepth 1 -delete
fi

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
