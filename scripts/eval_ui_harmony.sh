#!/usr/bin/env bash
set -euo pipefail

echo "=== UI & Frontend Design Harmony Audit ==="

ERRORS=0

echo "[1/5] Checking Design Tokens consistency across components..."
for file in crates/web/src/components/layout.rs crates/web/src/components/settings.rs; do
  if ! grep -q -- "--bg-primary" "$file"; then
    echo "  MISSING --bg-primary token in $file"
    ERRORS=$((ERRORS + 1))
  fi
  if ! grep -q -- "--accent" "$file"; then
    echo "  MISSING --accent token in $file"
    ERRORS=$((ERRORS + 1))
  fi
done

echo "[2/5] Checking button touch targets (min-height >= 44px on mobile)..."
for file in crates/web/src/components/layout.rs crates/web/src/components/settings.rs; do
  if ! grep -q "min-height: 44px" "$file"; then
    echo "  MISSING 44px min-height target in $file"
    ERRORS=$((ERRORS + 1))
  fi
done

echo "[3/5] Checking iOS Safari anti-zoom rule (font-size >= 1rem / 16px on inputs)..."
for file in crates/web/src/components/layout.rs crates/web/src/components/settings.rs; do
  if ! grep -q "font-size: 1rem" "$file"; then
    echo "  MISSING 1rem input font-size in $file"
    ERRORS=$((ERRORS + 1))
  fi
done

echo "[4/5] Checking zero-comment gate..."
if ./scripts/lint_no_comments.sh >/dev/null 2>&1; then
  echo "  Zero-comment gate: PASSED"
else
  echo "  Zero-comment gate: FAILED"
  ERRORS=$((ERRORS + 1))
fi

echo "[5/5] Checking workspace compilation & tests..."
if cargo test -p web >/dev/null 2>&1; then
  echo "  Web tests: PASSED"
else
  echo "  Web tests: FAILED"
  ERRORS=$((ERRORS + 1))
fi

if [ "$ERRORS" -eq 0 ]; then
  echo "=== UI Harmony Audit PASSED: 0 defects detected ==="
  exit 0
else
  echo "=== UI Harmony Audit FAILED with $ERRORS error(s) ==="
  exit 1
fi
