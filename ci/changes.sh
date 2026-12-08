#!/usr/bin/env bash
set -euo pipefail

classify() {
    local code=false image=false deps=false path
    while IFS= read -r path; do
        case "$path" in
            "") ;;
            *.md | LICENSE | NOTICE | .gitignore | .env.example) ;;
            Dockerfile | .dockerignore | compose.yaml | scripts/smoke_compose.sh | plugins/*) image=true ;;
            Cargo.lock | Cargo.toml | crates/*/Cargo.toml | .cargo/audit.toml | ci/* | .github/*)
                code=true
                image=true
                deps=true
                ;;
            rust-toolchain.toml | migrations/* | scripts/build_islands.sh)
                code=true
                image=true
                ;;
            *) code=true ;;
        esac
    done
    echo "code=$code"
    echo "image=$image"
    echo "deps=$deps"
}

latest_conclusion() {
    gh api "repos/$GITHUB_REPOSITORY/commits/$1/check-runs?per_page=100" \
        --jq "[.check_runs[] | select(.name == \"$2\")] | sort_by(.started_at) | last | .conclusion // empty"
}

merged_tree_already_passed() {
    local sha="$1" pull head
    pull="$(gh api "repos/$GITHUB_REPOSITORY/commits/$sha/pulls" --jq '.[0].number // empty')" || return 1
    [ -n "$pull" ] || return 1
    head="$(gh api "repos/$GITHUB_REPOSITORY/pulls/$pull" --jq '.head.sha')" || return 1
    git fetch -q origin "$head" || return 1
    [ "$(git rev-parse "$sha^{tree}")" = "$(git rev-parse "$head^{tree}")" ] || return 1
    [ "$(latest_conclusion "$head" "Lint, build and test")" = success ] || return 1
    [ "$(latest_conclusion "$head" "Islands and browser checks")" = success ] || return 1
}

changed_areas() {
    local files areas code image
    if [ "$GITHUB_EVENT_NAME" = pull_request ]; then
        files="$(git diff --name-only HEAD^1 HEAD)" || { printf 'code=true\nimage=true\ndeps=true\n'; return; }
        classify <<< "$files"
        return
    fi
    if ! files="$(git diff --name-only "$BEFORE_SHA" "$GITHUB_SHA" 2> /dev/null)"; then
        printf 'code=true\nimage=true\ndeps=true\n'
        return
    fi
    areas="$(classify <<< "$files")"
    code=false
    image=false
    if grep -q true <<< "$areas"; then image=true; fi
    if grep -qx code=true <<< "$areas" && ! merged_tree_already_passed "$GITHUB_SHA"; then code=true; fi
    echo "code=$code"
    echo "image=$image"
    grep -x 'deps=.*' <<< "$areas"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
    changed_areas
fi
