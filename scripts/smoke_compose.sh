#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

SMOKE_PORT="${SMOKE_PORT:-3900}"
HEALTH_TIMEOUT_SECONDS="${HEALTH_TIMEOUT_SECONDS:-180}"
BASE_URL="http://localhost:${SMOKE_PORT}"
WORK_DIR="$(mktemp -d)"
ENV_FILE="${WORK_DIR}/smoke.env"
COOKIE_JAR="${WORK_DIR}/cookies.txt"
EPUB_PATH="${WORK_DIR}/smoke.epub"
DOWNLOAD_PATH="${WORK_DIR}/downloaded.epub"
SMOKE_USERNAME="smokeadmin"
SMOKE_PASSWORD="$(openssl rand -hex 12)"

export COMPOSE_PROJECT_NAME="${COMPOSE_PROJECT_NAME:-foxing-smoke}"
export PORT="${SMOKE_PORT}"
export FOXING_ENV_FILE="${ENV_FILE}"

compose() {
    docker compose --env-file "$ENV_FILE" "$@"
}

cleanup() {
    local exit_code=$?
    if [ "$exit_code" -ne 0 ]; then
        echo "Smoke test FAILED (exit ${exit_code}). Last container logs:" >&2
        compose logs --tail=50 foxing >&2 || true
    fi
    echo "Stopping the smoke stack and removing its volumes..."
    compose down -v --remove-orphans > /dev/null 2>&1 || true
    rm -rf "$WORK_DIR"
    exit "$exit_code"
}
trap cleanup EXIT

sha256_of() {
    if command -v sha256sum > /dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    else
        shasum -a 256 "$1" | awk '{print $1}'
    fi
}

first_file_id() {
    if command -v python3 > /dev/null 2>&1; then
        python3 -c 'import json, sys; print(json.load(sys.stdin)["file_ids"][0])'
    else
        jq -er '.file_ids[0]'
    fi
}

for tool in docker curl zip openssl node; do
    if ! command -v "$tool" > /dev/null 2>&1; then
        echo "Missing required tool: ${tool}" >&2
        exit 1
    fi
done

echo "Writing isolated smoke environment to ${ENV_FILE}"
cat > "$ENV_FILE" <<ENVEOF
PORT=${SMOKE_PORT}
APP_SECRET=$(openssl rand -hex 32)
ADMIN_USERNAME=${SMOKE_USERNAME}
ADMIN_PASSWORD=${SMOKE_PASSWORD}
ALLOW_PLUGIN_UPLOAD=false
COOKIE_SECURE=false
ENVEOF

echo "Generating a minimal EPUB at ${EPUB_PATH}"
node --input-type=module -e 'import { buildEpub } from "./e2e/epub.mjs"; process.stdout.write(buildEpub("Smoke Test Book", "Smoke Tester"))' > "$EPUB_PATH"

if [ "${SMOKE_PREBUILT_IMAGE:-0}" = 1 ]; then
    echo "Starting the stack with the prebuilt image ${FOXING_IMAGE:?FOXING_IMAGE names the prebuilt image} (project ${COMPOSE_PROJECT_NAME}, port ${SMOKE_PORT})..."
    compose up -d --no-build foxing
else
    echo "Building and starting the stack (project ${COMPOSE_PROJECT_NAME}, port ${SMOKE_PORT})..."
    compose up -d --build foxing
fi

echo "Waiting up to ${HEALTH_TIMEOUT_SECONDS}s for ${BASE_URL}/healthz..."
deadline=$((SECONDS + HEALTH_TIMEOUT_SECONDS))
until [ "$(curl -s -o /dev/null -w '%{http_code}' "${BASE_URL}/healthz" || true)" = "200" ]; do
    if [ "$SECONDS" -ge "$deadline" ]; then
        echo "Health check did not return 200 within ${HEALTH_TIMEOUT_SECONDS}s" >&2
        exit 1
    fi
    sleep 2
done
echo "Health check OK"

echo "Checking that the interactive islands bundle is served..."
boot_type="$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "${BASE_URL}/islands/boot.js")"
wasm_type="$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "${BASE_URL}/islands/islands_bg.wasm")"
if [ "$boot_type" != "200 text/javascript; charset=utf-8" ] || [ "$wasm_type" != "200 application/wasm" ]; then
    echo "Islands bundle not served correctly (boot.js: ${boot_type}, wasm: ${wasm_type})" >&2
    exit 1
fi
echo "Islands bundle OK"

echo "Logging in as ${SMOKE_USERNAME}..."
login_payload="$(printf '{"username":"%s","password":"%s"}' "$SMOKE_USERNAME" "$SMOKE_PASSWORD")"
curl -fsS -c "$COOKIE_JAR" \
    -H "Content-Type: application/json" \
    -H "Origin: ${BASE_URL}" \
    -X POST "${BASE_URL}/api/auth/login" \
    --data "$login_payload" > /dev/null
echo "Login OK"

echo "Uploading the test EPUB..."
upload_response="$(curl -fsS -b "$COOKIE_JAR" \
    -H "Accept: application/json" \
    -H "Origin: ${BASE_URL}" \
    -F "file=@${EPUB_PATH};type=application/epub+zip" \
    "${BASE_URL}/api/books/upload")"
file_id="$(printf '%s' "$upload_response" | first_file_id)"
if [ -z "$file_id" ]; then
    echo "Upload response did not contain file_ids[0]: ${upload_response}" >&2
    exit 1
fi
echo "Upload OK, file id ${file_id}"

echo "Downloading the file back..."
curl -fsS -b "$COOKIE_JAR" -o "$DOWNLOAD_PATH" "${BASE_URL}/api/books/${file_id}/download"

original_sha="$(sha256_of "$EPUB_PATH")"
downloaded_sha="$(sha256_of "$DOWNLOAD_PATH")"
echo "Original   SHA-256: ${original_sha}"
echo "Downloaded SHA-256: ${downloaded_sha}"
if [ "$original_sha" != "$downloaded_sha" ]; then
    echo "SHA-256 mismatch between uploaded and downloaded file" >&2
    exit 1
fi

echo "Smoke test PASSED"
