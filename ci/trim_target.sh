#!/usr/bin/env bash
set -euo pipefail

target="${CARGO_TARGET_DIR:?CARGO_TARGET_DIR is not set}"

names="$(cargo metadata --no-deps --format-version 1 --offline \
    | jq -r '.packages[] | .name, (.targets[] | select(.kind != ["custom-build"]) | .name | gsub("-"; "_"))' \
    | sort -u | paste -sd '|' -)"

echo "ci/trim_target.sh: $(du -sh "$target" | cut -f1) before removing the workspace's own build outputs"
find "$target" -regextype posix-extended \
    -regex ".*/(deps|\.fingerprint|build)/(lib)?(${names})-[0-9a-f]{16}(\..+)?" \
    -prune -exec rm -rf {} +
find "$target" -regextype posix-extended \
    -regex ".*/(debug|release)/(lib)?(${names})(\.[a-z]+)?" \
    -prune -exec rm -rf {} +
find "$target" -type d -name incremental -prune -exec rm -rf {} +
echo "ci/trim_target.sh: $(du -sh "$target" | cut -f1) left to cache"
