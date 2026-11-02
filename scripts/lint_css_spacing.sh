#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

node scripts/css-spacing-lint.mjs --baseline scripts/css_spacing_baseline.json crates/web/src/assets/app.css
