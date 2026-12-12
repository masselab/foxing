#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cache="${CI_CACHE_DIR:-$HOME/.cache/foxing-ci}"

toolchain="$(awk -F'"' '/^channel/ {print $2}' "$root/rust-toolchain.toml")"
wasm_bindgen="$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/[^0-9.]/, ""); print; exit}' "$root/Cargo.lock")"
recipe="$(printf '%s\n%s\n' "$toolchain" "$wasm_bindgen" | cat - "$root/ci/Dockerfile" | sha256sum | cut -c1-16)"

if [ "${1:-}" = "--recipe" ]; then
    echo "$recipe"
    exit 0
fi

extra=()
if [ "${1:-}" = "--docker" ]; then
    shift
    extra=(--network host -v /var/run/docker.sock:/var/run/docker.sock)
fi
if [ -n "${CI_EXTRA_MOUNT:-}" ]; then
    extra+=(-v "$CI_EXTRA_MOUNT")
fi

min_free_gb="${CI_MIN_FREE_GB:-12}"
target_reset_gb="${CI_TARGET_RESET_GB:-8}"
free_gb() { df -Pk "$cache" | awk 'NR == 2 { print int($4 / 1048576) }'; }

mkdir -p "$cache"
if [ "$(free_gb)" -lt "$min_free_gb" ]; then
    echo "ci/run.sh: $(free_gb) GB free under $cache, trimming the Docker build cache to reach ${min_free_gb} GB" >&2
    docker builder prune -f --min-free-space "${min_free_gb}gb" > /dev/null
fi

image="foxing-ci:latest"
image_archive="$cache/image/foxing-ci-$recipe.tar"
built_recipe() { docker image inspect -f '{{ index .Config.Labels "foxing-ci-recipe" }}' "$image" 2> /dev/null || true; }
if [ "$(built_recipe)" != "$recipe" ] && [ -f "$image_archive" ]; then
    docker load -q -i "$image_archive" > /dev/null
fi
if [ "$(built_recipe)" != "$recipe" ]; then
    docker build -q -t "$image" --label foxing-ci-image=foxing --label foxing-ci-recipe="$recipe" \
        --build-arg RUST_TOOLCHAIN="$toolchain" \
        --build-arg WASM_BINDGEN_VERSION="$wasm_bindgen" \
        "$root/ci" > /dev/null
    docker image prune -f --filter "label=foxing-ci-image=foxing" > /dev/null
    if [ -n "${CI_SAVE_IMAGE:-}" ]; then
        rm -rf "$cache/image"
        mkdir -p "$cache/image"
        docker save -o "$image_archive" "$image"
    fi
fi

if [ -n "${CI_CARGO_HOME:-}" ]; then
    registry_dir="$CI_CARGO_HOME/registry"
    git_dir="$CI_CARGO_HOME/git"
else
    registry_dir="$cache/cargo-registry"
    git_dir="$cache/cargo-git"
fi
target_dir="${CI_TARGET_DIR:-$cache/cargo-target}"
mkdir -p "$registry_dir" "$git_dir" "$target_dir"

if [ "$(free_gb)" -lt "$target_reset_gb" ]; then
    echo "ci/run.sh: only $(free_gb) GB free, clearing the cargo target cache" >&2
    docker run --rm -v "$target_dir:/target" "$image" find /target -mindepth 1 -delete
fi

exec docker run --rm --init --shm-size=1g \
    -v "$root:$root" -w "$root" \
    -v "$registry_dir:/usr/local/cargo/registry" \
    -v "$git_dir:/usr/local/cargo/git" \
    -v "$target_dir:/target" \
    -e CARGO_TARGET_DIR=/target \
    -e ISLANDS_TARGET_DIR=/target/islands \
    -e CARGO_INCREMENTAL=0 \
    -e CARGO_TERM_COLOR -e CARGO_PROFILE_DEV_DEBUG -e CARGO_PROFILE_TEST_DEBUG \
    -e SMOKE_PORT -e SMOKE_PREBUILT_IMAGE -e COMPOSE_PROJECT_NAME -e FOXING_IMAGE \
    ${extra[@]+"${extra[@]}"} \
    "$image" "$@"
