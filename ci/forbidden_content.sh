#!/usr/bin/env bash
set -euo pipefail

if [ -z "${FORBIDDEN_PATTERNS:-}" ]; then
    echo "::warning::The FORBIDDEN_PATTERNS secret is not set, nothing to check"
    exit 0
fi

patterns="$(mktemp)"
trap 'rm -f "$patterns"' EXIT
printf '%s\n' "$FORBIDDEN_PATTERNS" | sed '/^[[:space:]]*$/d' > "$patterns"
while IFS= read -r pattern; do echo "::add-mask::$pattern"; done < "$patterns"

matches() { grep -qiE -f "$patterns"; }
failures=0
fail() { echo "::error::$1"; failures=$((failures + 1)); }

files="$(git grep -liIE -f "$patterns" | wc -l || true)"
[ "$files" -eq 0 ] || fail "$files tracked file(s) contain a forbidden pattern"
paths="$(git ls-files | grep -ciE -f "$patterns" || true)"
[ "$paths" -eq 0 ] || fail "$paths tracked path(s) match a forbidden pattern"

range="HEAD"
if [ -n "${BASE_SHA:-}" ] && git cat-file -e "${BASE_SHA}^{commit}" 2>/dev/null; then
    range="${BASE_SHA}..HEAD"
fi
for commit in $(git rev-list "$range"); do
    git log -1 --format=%B "$commit" | matches && fail "commit ${commit:0:12} has a forbidden pattern in its message"
done
printf '%s\n%s\n' "${PR_TITLE:-}" "${PR_BODY:-}" | matches && fail "the pull request title or description has a forbidden pattern"

[ "$failures" -eq 0 ] || { echo "Run git grep -niE -f <patterns> locally to see the matches." >&2; exit 1; }
echo "No forbidden content."
