#!/usr/bin/env bash
set -euo pipefail

latest_conclusion() {
    gh api "repos/$GITHUB_REPOSITORY/commits/$1/check-runs?per_page=100" \
        --jq "[.check_runs[] | select(.name == \"$2\")] | sort_by(.started_at) | last | .conclusion // empty"
}

merged_tree_already_passed() {
    local sha="$1" pull head check
    shift
    pull="$(gh api "repos/$GITHUB_REPOSITORY/commits/$sha/pulls" --jq '.[0].number // empty')" || return 1
    [ -n "$pull" ] || return 1
    head="$(gh api "repos/$GITHUB_REPOSITORY/pulls/$pull" --jq '.head.sha')" || return 1
    git fetch -q origin "$head" || return 1
    [ "$(git rev-parse "$sha^{tree}")" = "$(git rev-parse "$head^{tree}")" ] || return 1
    for check in "$@"; do
        [ "$(latest_conclusion "$head" "$check")" = success ] || return 1
    done
}

code="${CODE_CHANGED:-true}"
image="${IMAGE_CHANGED:-true}"
if [ "$GITHUB_EVENT_NAME" = push ]; then
    if [ "$code" = true ]; then image=true; fi
    if [ "$image" = true ] && merged_tree_already_passed "$GITHUB_SHA" "Docker Compose smoke test"; then image=false; fi
    if [ "$code" = true ] && merged_tree_already_passed "$GITHUB_SHA" "Lint, build and test" "rust-analyzer diagnostics" "Islands and browser checks"; then code=false; fi
    if [ "${TARGET_CACHES_SAVED:-true}" != true ]; then code=true; fi
fi
echo "code=$code"
echo "image=$image"
