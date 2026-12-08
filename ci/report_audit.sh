#!/usr/bin/env bash
set -euo pipefail

outcome="$1"
report="$2"
title="Dependency audit: advisories affect main"

open_issue="$(gh issue list --state open --search "\"$title\" in:title" --json number,title \
    --jq "[.[] | select(.title == \"$title\")] | first | .number // empty")"

if [ "$outcome" = passed ]; then
    if [ -n "$open_issue" ]; then
        gh issue close "$open_issue" --comment "The audit of \`main\` passes again: $RUN_URL"
    fi
    exit 0
fi

body="$(mktemp)"
{
    echo "\`cargo audit --deny warnings\` fails on \`main\`: $RUN_URL"
    echo
    echo "Update the affected crates with \`cargo update -p <crate>\`, then check with \`cargo audit --deny warnings\`."
    echo
    echo '```'
    tail -n 120 "$report"
    echo '```'
} > "$body"

if [ -n "$open_issue" ]; then
    gh issue comment "$open_issue" --body-file "$body"
else
    gh issue create --title "$title" --label security --body-file "$body"
fi
