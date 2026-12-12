run_playwright() {
    local e2e_dir
    e2e_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../e2e" && pwd)"
    if [ ! -d "$e2e_dir/node_modules" ]; then
        (cd "$e2e_dir" && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm ci --no-audit --no-fund)
    fi
    (cd "$e2e_dir" && npx playwright test "$@")
}
