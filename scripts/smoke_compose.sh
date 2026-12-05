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

public_override_problems() {
    env "${@:2}" docker compose --env-file "$PUBLIC_ENV_FILE" config --format json | python3 -I -c '
import ipaddress, json, sys
config = json.load(sys.stdin)
extra_proxies = sys.argv[1]
network = config["networks"]["default"]
caddy = config["services"]["caddy"]["networks"]["default"]
trusted = config["services"]["foxing"]["environment"]["TRUSTED_PROXIES"]
pools = network["ipam"]["config"]
address = caddy.get("ipv4_address", "")
problems = []
if not address:
    problems.append("Caddy has no fixed IPv4 address")
elif trusted != ",".join(part for part in (address, extra_proxies) if part):
    problems.append(f"TRUSTED_PROXIES is {trusted!r}, expected Caddy {address!r} followed by {extra_proxies!r}")
if network.get("enable_ipv6", False) or "ipv6_address" in caddy or any(":" in pool.get("subnet", "") for pool in pools):
    problems.append("IPv6 is configured: IPv6 visitors reach Foxing from the gateway and are handled as unknown clients")
if address and len(pools) == 1:
    subnet = ipaddress.ip_network(pools[0]["subnet"])
    ip_range = ipaddress.ip_network(pools[0]["ip_range"])
    caddy_ip = ipaddress.ip_address(address)
    if caddy_ip not in subnet:
        problems.append(f"CADDY_ADDRESS {address} is outside FOXING_PUBLIC_SUBNET {subnet}")
    if caddy_ip in ip_range:
        problems.append(f"CADDY_ADDRESS {address} is inside FOXING_PUBLIC_IP_RANGE {ip_range}")
    if not ip_range.subnet_of(subnet):
        problems.append(f"FOXING_PUBLIC_IP_RANGE {ip_range} is outside FOXING_PUBLIC_SUBNET {subnet}")
elif address:
    problems.append(f"expected exactly one IPAM pool, found {len(pools)}")
print("; ".join(problems))
' "$1"
}

first_file_id() {
    if command -v python > /dev/null 2>&1; then
        python -c 'import json, sys; print(json.load(sys.stdin)["file_ids"][0])'
    else
        jq -er '.file_ids[0]'
    fi
}

for tool in docker curl zip openssl python3; do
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

echo "Checking the public override network and the proxies it trusts for X-Forwarded-For..."
PUBLIC_ENV_FILE="${WORK_DIR}/public.env"
cp "$ENV_FILE" "$PUBLIC_ENV_FILE"
printf 'COMPOSE_FILE=compose.yaml:compose.public.yaml\nCOMPOSE_PROFILES=public\n' >> "$PUBLIC_ENV_FILE"
check_public_override() {
    local expectation="$1" label="$2" extra_proxies="$3"
    local problems
    problems="$(public_override_problems "$extra_proxies" "${@:4}")"
    if [ "$expectation" = valid ] && [ -n "$problems" ]; then
        echo "compose.public.yaml is wrong (${label}): ${problems}" >&2
        exit 1
    fi
    if [ "$expectation" = invalid ] && [ -z "$problems" ]; then
        echo "The public override check accepted an inconsistent network (${label})" >&2
        exit 1
    fi
    echo "Public override ${expectation} as expected (${label})${problems:+: ${problems}}"
}
check_public_override valid defaults ""
check_public_override valid "moved network" "" CADDY_ADDRESS=10.203.58.10 FOXING_PUBLIC_SUBNET=10.203.58.0/24 FOXING_PUBLIC_IP_RANGE=10.203.58.128/25
check_public_override valid "extra trusted proxy" "172.18.0.1" TRUSTED_PROXIES=172.18.0.1
check_public_override invalid "Caddy outside the subnet" "" CADDY_ADDRESS=10.203.58.10
check_public_override invalid "Caddy inside the dynamic range" "" CADDY_ADDRESS=10.203.57.200

echo "Generating a minimal EPUB at ${EPUB_PATH}"
BOOK_ID="urn:uuid:$(openssl rand -hex 16)"
EPUB_SRC="${WORK_DIR}/epub"
mkdir -p "${EPUB_SRC}/META-INF" "${EPUB_SRC}/OEBPS"
printf '%s' 'application/epub+zip' > "${EPUB_SRC}/mimetype"
cat > "${EPUB_SRC}/META-INF/container.xml" <<'XMLEOF'
<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
XMLEOF
cat > "${EPUB_SRC}/OEBPS/content.opf" <<XMLEOF
<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="BookId">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:title>Smoke Test Book</dc:title>
    <dc:creator opf:role="aut">Smoke Tester</dc:creator>
    <dc:language>en</dc:language>
    <dc:identifier id="BookId">${BOOK_ID}</dc:identifier>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="chapter1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="chapter1"/>
  </spine>
</package>
XMLEOF
cat > "${EPUB_SRC}/OEBPS/toc.ncx" <<XMLEOF
<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="${BOOK_ID}"/>
  </head>
  <docTitle><text>Smoke Test Book</text></docTitle>
  <navMap>
    <navPoint id="chapter1" playOrder="1">
      <navLabel><text>Chapter 1</text></navLabel>
      <content src="chapter1.xhtml"/>
    </navPoint>
  </navMap>
</ncx>
XMLEOF
cat > "${EPUB_SRC}/OEBPS/chapter1.xhtml" <<'XMLEOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd">
<html xmlns="http://www.w3.org/1999/xhtml">
  <head><title>Chapter 1</title></head>
  <body><h1>Chapter 1</h1><p>Smoke test content.</p></body>
</html>
XMLEOF
(
    cd "$EPUB_SRC"
    zip -X0q "$EPUB_PATH" mimetype
    zip -X9rq "$EPUB_PATH" META-INF OEBPS
)

echo "Building and starting the stack (project ${COMPOSE_PROJECT_NAME}, port ${SMOKE_PORT})..."
compose up -d --build foxing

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
