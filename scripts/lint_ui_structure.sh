#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

components="crates/web/src/components"
header_owner="${components}/site_header.rs"
footer_owner="${components}/site_footer.rs"
frame_owner="${components}/site_frame.rs"
immersive_pages="${components}/reader.rs"
standalone_pages="${components}/login_page.rs ${components}/page_shell.rs"
failures=0

for file in $(grep -rlE '<header[ >]' "${components}" || true); do
  if [ "${file}" = "${header_owner}" ] || [[ " ${immersive_pages} " == *" ${file} "* ]]; then
    continue
  fi
  echo "${file}: <header> outside SiteHeader (only ${header_owner} may emit the page header)"
  failures=$((failures + 1))
done

for file in $(grep -rlE '<footer[ >]' "${components}" || true); do
  if [ "${file}" = "${footer_owner}" ]; then
    continue
  fi
  echo "${file}: <footer> outside SiteFooter (only ${footer_owner} may emit the page footer)"
  failures=$((failures + 1))
done

for file in $(grep -rl '<SiteHeader' "${components}" || true); do
  if [ "${file}" = "${frame_owner}" ]; then
    continue
  fi
  echo "${file}: SiteHeader used outside SiteFrame (wrap the page in SiteFrame so it also gets the footer)"
  failures=$((failures + 1))
done

for file in $(grep -rl '<PageShell' "${components}" || true); do
  if [[ " ${standalone_pages} ${immersive_pages} " == *" ${file} "* ]]; then
    continue
  fi
  if ! grep -qE '<SiteFrame|<SettingsFrame' "${file}"; then
    echo "${file}: page rendered in PageShell without SiteFrame (header and footer) and not a standalone page"
    failures=$((failures + 1))
  fi
done

if ! grep -q '<SiteFooter' "${components}/login_page.rs"; then
  echo "${components}/login_page.rs: login page has no SiteFooter"
  failures=$((failures + 1))
fi

if [ "${failures}" -ne 0 ]; then
  echo "ui structure lint failed (${failures})" >&2
  exit 1
fi
echo "ui structure lint ok"
