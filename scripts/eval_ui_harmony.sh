#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PORT="${UI_CHECK_PORT:-3911}"
METADATA_PORT="${UI_CHECK_METADATA_PORT:-3912}"
METADATA_URL="http://127.0.0.1:${METADATA_PORT}"
BASE_URL="http://127.0.0.1:${PORT}"
WORK_DIR="$(mktemp -d)"
SERVER_PID=""
STAND_IN_PID=""

cleanup() {
  if [ -n "${STAND_IN_PID}" ]; then
    kill "${STAND_IN_PID}" 2>/dev/null || true
  fi
  if [ -n "${SERVER_PID}" ] && kill -0 "${SERVER_PID}" 2>/dev/null; then
    kill -TERM "${SERVER_PID}"
    wait "${SERVER_PID}" 2>/dev/null || true
  fi
  rm -rf "${WORK_DIR}"
}
trap cleanup EXIT
source "${REPO_ROOT}/scripts/lib/playwright.sh"

echo "=== UI check (headless Chrome, EN and FR, 320/375/1280px with dark/light/black themes, 360/390/430px layout) ==="
"${REPO_ROOT}/scripts/build_islands.sh" "${WORK_DIR}/islands-pkg"
cargo build --quiet -p web --manifest-path "${REPO_ROOT}/Cargo.toml"

node "${REPO_ROOT}/scripts/lib/metadata_stand_in.mjs" "${METADATA_PORT}" &
STAND_IN_PID=$!

mkdir -p "${WORK_DIR}/library" "${WORK_DIR}/plugins"
ADMIN_PASSWORD="$(openssl rand -hex 12)"
(
  cd "${WORK_DIR}"
  DATABASE_URL="sqlite://${WORK_DIR}/ui.db?mode=rwc" \
  LIBRARY_PATH="${WORK_DIR}/library" \
  PLUGINS_PATH="${WORK_DIR}/plugins" \
  ISLANDS_PATH="${WORK_DIR}/islands-pkg" \
  PORT="${PORT}" \
  APP_SECRET="$(openssl rand -hex 32)" \
  ADMIN_USERNAME="ui_check" \
  ADMIN_PASSWORD="${ADMIN_PASSWORD}" \
  OPEN_LIBRARY_URL="${METADATA_URL}" \
  OPEN_LIBRARY_COVERS_URL="${METADATA_URL}" \
  GOOGLE_BOOKS_URL="${METADATA_URL}" \
  GOOGLE_BOOKS_COVERS_URL="${METADATA_URL}" \
  GOOGLE_BOOKS_API_KEY="ui-check" \
  RUST_LOG=warn \
  exec "${CARGO_TARGET_DIR:-${REPO_ROOT}/target}/debug/web"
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
  -d "{\"username\":\"ui_check\",\"password\":\"${ADMIN_PASSWORD}\"}" \
  "${BASE_URL}/api/auth/login" > /dev/null
SESSION="$(awk '$6 == "foxing_session" { print $7 }' "${WORK_DIR}/jar")"

LONG_TITLE="Donaudampfschifffahrtsgesellschaftskapitänswitwenrentenversicherungsanstaltsdirektorenstellvertreter"
LONG_AUTHOR="Rindfleischetikettierungsüberwachungsaufgabenübertragungsgesetzbeauftragter"

make_fixture() {
python3 -I - "$1" "$2" "$3" "$4" <<'PY'
import sys, zipfile, base64
from xml.sax.saxutils import escape
path, title, author, identifier = sys.argv[1:5]
png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
with zipfile.ZipFile(path, "w") as book:
    book.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip", compress_type=zipfile.ZIP_STORED)
    book.writestr("META-INF/container.xml", '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
    book.writestr("OEBPS/content.opf", '<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>' + escape(title) + '</dc:title><dc:creator>' + escape(author) + '</dc:creator><dc:identifier id="id">' + escape(identifier) + '</dc:identifier><dc:language>fr</dc:language><dc:description>Livre de contrôle visuel.</dc:description></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="img" href="pixel.png" media-type="image/png"/></manifest><spine><itemref idref="ch1"/></spine></package>')
    book.writestr("OEBPS/ch1.xhtml", '<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>Chapitre de contrôle.</p><img src="pixel.png" alt="pixel"/></body></html>')
    book.writestr("OEBPS/pixel.png", png)
PY
}

upload_fixture() {
  curl -fsS -b "${WORK_DIR}/jar" -H "Accept: application/json" -H "Origin: ${BASE_URL}" \
    -F "file=@$1;type=application/epub+zip" \
    "${BASE_URL}/api/books/upload" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["file_ids"][0])'
}

make_fixture "${WORK_DIR}/fixture.epub" "UI Fixture" "UI Check" "ui-check"
make_fixture "${WORK_DIR}/long-title.epub" "${LONG_TITLE}" "${LONG_AUTHOR}" "ui-check-long-title"

upload_fixture "${WORK_DIR}/fixture.epub" > /dev/null
FILE_ID="$(upload_fixture "${WORK_DIR}/long-title.epub")"

LONG_SERIES="Weltraumabenteuerromanreihenfortsetzungsgeschichtensammlung"
LONG_TAG="Wissenschaftlichefantastischeabenteuerliteratur"
LONG_PUBLISHER="Verlagsgesellschaftfürwissenschaftlicheunterhaltungsliteratur"
BOOK_ID="$(curl -fsS -b "${WORK_DIR}/jar" "${BASE_URL}/api/books" \
  | python3 -I -c 'import json,sys; print(next(b["id"] for b in json.load(sys.stdin) if b["title"].startswith("Donau")))')"
curl -fsS -X PATCH -b "${WORK_DIR}/jar" -H "Content-Type: application/json" -H "Origin: ${BASE_URL}" \
  -d "{\"title\":\"${LONG_TITLE}\",\"authors\":\"${LONG_AUTHOR}\",\"series\":\"${LONG_SERIES}\",\"series_index\":\"12.5\",\"tags\":\"${LONG_TAG}, SF, Classique\",\"publisher\":\"${LONG_PUBLISHER}\",\"published\":\"1987-11-24\",\"languages\":\"de, fr, en\",\"isbn\":\"0-441-01359-7\"}" \
  "${BASE_URL}/api/books/${BOOK_ID}" > /dev/null

LONG_DEVICE_NAME="Liseuse_du_salon_de_la_bibliotheque_principale_avec_un_nom_sans_aucune_espace_pour_couper"
curl -fsS -b "${WORK_DIR}/jar" -H "Content-Type: application/json" -H "Origin: ${BASE_URL}" \
  -d "{\"name\":\"${LONG_DEVICE_NAME}\",\"email\":\"camille.martin_paperwhite_signature_edition@kindle.com\",\"kind\":\"Kindle\"}" \
  "${BASE_URL}/api/devices" > /dev/null

UI_CHECK_BASE_URL="${BASE_URL}" \
UI_CHECK_SESSION="${SESSION}" \
UI_CHECK_READER_FILE_ID="${FILE_ID}" \
UI_CHECK_LONG_TITLE="${LONG_TITLE}" \
UI_CHECK_LONG_SERIES="${LONG_SERIES}" \
UI_CHECK_LONG_TAG="${LONG_TAG}" \
UI_CHECK_LONG_PUBLISHER="${LONG_PUBLISHER}" \
UI_CHECK_LONG_DEVICE_NAME="${LONG_DEVICE_NAME}" \
run_playwright --config ui-check.config.mjs "$@"
