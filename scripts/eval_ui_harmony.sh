#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PORT="${UI_CHECK_PORT:-3911}"
BASE_URL="http://127.0.0.1:${PORT}"
WORK_DIR="$(mktemp -d)"
SERVER_PID=""

cleanup() {
  if [ -n "${SERVER_PID}" ] && kill -0 "${SERVER_PID}" 2>/dev/null; then
    kill -TERM "${SERVER_PID}"
    wait "${SERVER_PID}" 2>/dev/null || true
  fi
  rm -rf "${WORK_DIR}"
}
trap cleanup EXIT

echo "=== UI audit (headless Chrome, 375px and 1280px) ==="
cargo build --quiet -p web --manifest-path "${REPO_ROOT}/Cargo.toml"

mkdir -p "${WORK_DIR}/library" "${WORK_DIR}/plugins"
ADMIN_PASSWORD="$(python3 -c 'import secrets; print(secrets.token_hex(12))')"
(
  cd "${WORK_DIR}"
  DATABASE_URL="sqlite://${WORK_DIR}/ui.db?mode=rwc" \
  LIBRARY_PATH="${WORK_DIR}/library" \
  PLUGINS_PATH="${WORK_DIR}/plugins" \
  PORT="${PORT}" \
  APP_SECRET="$(python3 -c 'import secrets; print(secrets.token_hex(32))')" \
  ADMIN_USERNAME="ui_auditor" \
  ADMIN_PASSWORD="${ADMIN_PASSWORD}" \
  RUST_LOG=warn \
  exec "${REPO_ROOT}/target/debug/web"
) > "${WORK_DIR}/server.log" 2>&1 &
SERVER_PID=$!

for _ in $(seq 1 100); do
  if curl -fsS "${BASE_URL}/healthz" > /dev/null 2>&1; then
    break
  fi
  sleep 0.1
done
curl -fsS "${BASE_URL}/healthz" > /dev/null

curl -fsS -c "${WORK_DIR}/jar" -H "Content-Type: application/json" \
  -d "{\"username\":\"ui_auditor\",\"password\":\"${ADMIN_PASSWORD}\"}" \
  "${BASE_URL}/api/auth/login" > /dev/null
SESSION="$(awk '$6 == "calibre_session" { print $7 }' "${WORK_DIR}/jar")"

python3 - "${WORK_DIR}/fixture.epub" <<'PY'
import sys, zipfile, base64
png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
with zipfile.ZipFile(sys.argv[1], "w") as book:
    book.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip", compress_type=zipfile.ZIP_STORED)
    book.writestr("META-INF/container.xml", '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
    book.writestr("OEBPS/content.opf", '<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Audit Fixture</dc:title><dc:creator>UI Auditor</dc:creator><dc:identifier id="id">ui-audit</dc:identifier><dc:language>fr</dc:language><dc:description>Livre de contrôle visuel.</dc:description></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="img" href="pixel.png" media-type="image/png"/></manifest><spine><itemref idref="ch1"/></spine></package>')
    book.writestr("OEBPS/ch1.xhtml", '<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>Chapitre de contrôle.</p><img src="pixel.png" alt="pixel"/></body></html>')
    book.writestr("OEBPS/pixel.png", png)
PY

FILE_ID="$(curl -fsS -b "${WORK_DIR}/jar" -H "Accept: application/json" -H "Origin: ${BASE_URL}" \
  -F "file=@${WORK_DIR}/fixture.epub;type=application/epub+zip" \
  "${BASE_URL}/api/books/upload" | python3 -c 'import json,sys; print(json.load(sys.stdin)["file_ids"][0])')"

UI_CHECK_BASE_URL="${BASE_URL}" \
UI_CHECK_SESSION="${SESSION}" \
UI_CHECK_READER_FILE_ID="${FILE_ID}" \
node "${REPO_ROOT}/scripts/ui_check.mjs"
