#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

if [ ! -d e2e/node_modules ]; then
    (cd e2e && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm ci --no-audit --no-fund)
fi

e2e/node_modules/.bin/stylelint --config-basedir "$PWD/e2e" crates/web/src/assets/app.css
node scripts/css-spacing-lint.mjs --baseline scripts/css_spacing_baseline.json crates/web/src/assets/app.css
