#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out_dir="${1:-$root/islands-pkg}"
target="wasm32-unknown-unknown"
export CARGO_TARGET_DIR="${ISLANDS_TARGET_DIR:-$root/target/islands}"

cargo_bin="cargo"
if command -v rustup >/dev/null 2>&1; then
    proxies="$(dirname "$(command -v rustup)")"
    export PATH="$proxies:$PATH"
    export RUSTUP_TOOLCHAIN="$(awk -F'"' '/^channel/ {print $2}' "$root/rust-toolchain.toml")"
    export RUSTC="$proxies/rustc"
    cargo_bin="$proxies/cargo"
fi

locked_version="$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/[^0-9.]/, "", $0); print; exit}' "$root/Cargo.lock")"
cli_version="$(wasm-bindgen --version | awk '{print $2}')"
if [ "$locked_version" != "$cli_version" ]; then
    echo "wasm-bindgen CLI $cli_version does not match Cargo.lock $locked_version" >&2
    echo "install it with: cargo install wasm-bindgen-cli --version $locked_version --locked" >&2
    exit 1
fi

cd "$root"

if [ "${1:-}" = "--clippy" ]; then
    "$cargo_bin" clippy -p islands --target "$target" --features hydrate -- -D warnings
    exit 0
fi

"$cargo_bin" build -p islands --target "$target" --release --features hydrate

rm -rf "$out_dir"
mkdir -p "$out_dir"
wasm-bindgen "$CARGO_TARGET_DIR/$target/release/islands.wasm" --target web --no-typescript --out-dir "$out_dir" --out-name islands
cp crates/islands/boot.js "$out_dir/boot.js"
for asset in "$out_dir"/*.js "$out_dir"/*.wasm; do
    gzip -9 -n -k "$asset"
done
echo "Islands bundle written to $out_dir"
