#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

components="crates/web/src/components"
shell_owner="${components}/site_header.rs"
standalone_pages="${components}/login_page.rs ${components}/error_page.rs ${components}/reader.rs ${components}/page_shell.rs"
failures=0

for file in $(grep -rlE '<header[ >]' "${components}" || true); do
  if [ "${file}" = "${shell_owner}" ] || [ "${file}" = "${components}/reader.rs" ]; then
    continue
  fi
  echo "${file}: <header> outside SiteHeader (only ${shell_owner} may emit the page header)"
  failures=$((failures + 1))
done

for file in $(grep -rl '<PageShell' "${components}" || true); do
  if [[ " ${standalone_pages} " == *" ${file} "* ]]; then
    continue
  fi
  if ! grep -qE '<SiteHeader|<SettingsHeader' "${file}"; then
    echo "${file}: page rendered in PageShell without SiteHeader and not a standalone page"
    failures=$((failures + 1))
  fi
done

if [ "${failures}" -ne 0 ]; then
  echo "ui structure lint failed (${failures})" >&2
  exit 1
fi
echo "ui structure lint ok"
