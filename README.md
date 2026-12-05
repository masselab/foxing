# Foxing

A self-hosted ebook server written in Rust (Axum + Leptos islands + SQLite). Upload EPUB and PDF files, browse and read your library in the browser, send books to e-readers, import an existing Calibre library, and serve an OPDS catalog to reading apps.

## Quick start (Docker Compose)

```sh
cp .env.example .env
$EDITOR .env            # set APP_SECRET (openssl rand -hex 32) and ADMIN_PASSWORD
docker compose up -d
```

Open <http://localhost:3000> and sign in with `ADMIN_USERNAME` / `ADMIN_PASSWORD`. The admin account is created on first start, only when no user exists yet; change or remove `ADMIN_PASSWORD` from `.env` afterwards.

All state (SQLite database and book files) lives in the `foxing-data` named volume, mounted at `/data`.

### Configuration

| Variable | Default | Purpose |
|---|---|---|
| `PORT` | `3000` | Host port published by Compose |
| `APP_SECRET` | required | At least 32 characters. Encrypts the stored SMTP password and signs reader grants. Keep it stable: changing it invalidates those values. |
| `ADMIN_USERNAME` / `ADMIN_PASSWORD` | empty | Bootstraps the first admin (password at least 6 characters) |
| `ALLOW_PLUGIN_UPLOAD` | `false` | Allow admins to upload plugin archives |
| `COOKIE_SECURE` | `false` | Mark session cookies `Secure`; must be `true` behind HTTPS |
| `TRUSTED_PROXIES` | empty | Comma-separated IPs or CIDR ranges of reverse proxies allowed to report the client address in `X-Forwarded-For` (see [Security notes](#security-notes)); `compose.public.yaml` puts Caddy's address first and keeps the addresses set here after it |
| `CLIENT_SIGNIN_LIMIT` | `on` | `off` turns off the per-client sign-in limit; the per-username limit stays (see [Security notes](#security-notes)) |
| `COMPOSE_FILE` / `COMPOSE_PROFILES` | empty | `compose.yaml:compose.public.yaml` and `public` for the [Caddy setup](#on-the-internet-with-automatic-https-caddy), so that every `docker compose` command uses it |
| `CADDY_ADDRESS` | `10.203.57.10` | Caddy's fixed address in the public profile; Foxing trusts it as a proxy there, in addition to `TRUSTED_PROXIES` |
| `FOXING_PUBLIC_SUBNET` / `FOXING_PUBLIC_IP_RANGE` | `10.203.57.0/24` / `10.203.57.128/25` | Compose network of the public profile, and the part of it from which other containers get their addresses |
| `DOMAIN` | empty | Public hostname for the `public` profile |
| `FOXING_IMAGE` | `foxing:latest` | Image name, see [Publishing the image](#publishing-the-image) |

### Importing a Calibre library

Put (or symlink) your Calibre library under `./calibre-import/` next to `compose.yaml`. It is mounted read-only at `/import` and server-side import paths must stay inside that directory (for example `/import/Foxing Library`).

## Sharing

### On your local network

`docker compose up -d` publishes the server on all interfaces. Other devices on the LAN can reach it at `http://<machine-ip>:3000` (find the IP with `ip addr` on Linux or `ipconfig getifaddr en0` on macOS).

### On the Internet with automatic HTTPS (Caddy)

Point a DNS record for your domain to the machine, open ports 80 and 443, set `DOMAIN` in `.env`, and add these two lines to `.env`:

```sh
COMPOSE_FILE=compose.yaml:compose.public.yaml
COMPOSE_PROFILES=public
```

Every `docker compose` command run in this directory (start, stop, backup, restore, upgrade) then uses the `public` profile and the override file that forces `COOKIE_SECURE=true`. On Windows, separate the files with `;` instead of `:`. Start as usual:

```sh
docker compose up -d
```

Caddy obtains and renews certificates automatically (state kept in the `caddy-data` and `caddy-config` volumes) and proxies to `foxing:3000`. Port 3000 is still published for LAN use; set `PORT=127.0.0.1:3000` in `.env` to keep it local to the host only.

The override gives the Compose network the fixed subnet `10.203.57.0/24` (`FOXING_PUBLIC_SUBNET`) and Caddy the fixed address `10.203.57.10` (`CADDY_ADDRESS`), which Foxing trusts for `X-Forwarded-For`, together with any address set in `TRUSTED_PROXIES` (for example the gateway of a tunnel on the host, see [Without opening ports](#without-opening-ports)). Other containers get addresses from the upper half of the subnet (`FOXING_PUBLIC_IP_RANGE`, `10.203.57.128/25`), so none of them can take Caddy's address. If the subnet clashes with your LAN or another Docker network, set all three in `.env`, with `CADDY_ADDRESS` inside the subnet and outside the range. After changing them, or on a stack started before this override existed, run `docker compose down` once so the network is recreated.

The per-client sign-in limit needs each visitor's own address. Some setups hide it, and those visitors then reach Caddy from the Docker network gateway: visitors over IPv6 (the network is IPv4 only), connections from the host itself or to its own public address, rootless Docker or Podman port forwarding, and Docker Desktop. Foxing reads the gateway addresses at startup and turns the per-client limit off for sign-ins from them, so one visitor cannot block sign-in for all the others; the per-username limit still applies, and a warning is logged at most once every 15 minutes (see [Security notes](#security-notes)). Rootless Docker keeps client addresses with `DOCKERD_ROOTLESS_ROOTLESSKIT_PORT_DRIVER=slirp4netns`.

### Without opening ports

Use [Tailscale](https://tailscale.com/) (reach `http://<tailscale-ip>:3000` from your tailnet, or `tailscale serve` / `tailscale funnel` for HTTPS) or a [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/) pointing at `http://localhost:3000`. When the tunnel terminates HTTPS, set `COOKIE_SECURE=true`.

A tunnel that runs on the host and points at `localhost:3000` reaches Foxing from the Docker network gateway, not from each visitor. With the default empty `TRUSTED_PROXIES`, Foxing cannot tell those visitors apart: the per-client sign-in limit is off for them and only the per-username limit applies (see [Security notes](#security-notes)). To give each visitor their own limit, when the tunnel sends `X-Forwarded-For` (check its documentation):

1. Set `PORT=127.0.0.1:3000` in `.env`, so that only processes on the host can reach the port. This is required: anything that can reach the gateway address could otherwise send a forged `X-Forwarded-For`.
2. Start the stack, then read the gateway address: `docker network inspect foxing_default --format '{{range .IPAM.Config}}{{.Gateway}} {{end}}'`.
3. Set `TRUSTED_PROXIES` in `.env` to that address and run `docker compose up -d` again. Check it again after `docker compose down`, because the network can get a different subnet when it is recreated.

Foxing then trusts the gateway as a proxy and takes each visitor's address from `X-Forwarded-For`. A request from the gateway without that header still has no known client and gets the per-username limit only.

Reaching `http://<tailscale-ip>:3000` directly keeps each device's own address and needs none of this.

## OPDS for e-readers

Add the catalog `http(s)://<host>:<port>/opds` in your reading app (KOReader, Moon+ Reader, Thorium, Panels...). It uses HTTP Basic authentication with your account username and password, so only expose it over HTTPS outside your LAN.

## Backup and restore

Stop the app so SQLite is quiescent, then archive the volume:

```sh
docker compose stop foxing
docker run --rm -v foxing_foxing-data:/data -v "$PWD":/backup debian:bookworm-slim \
  tar czf /backup/foxing-data-$(date +%F).tar.gz -C /data .
docker compose start foxing
```

Restore into an empty volume:

```sh
docker compose down
docker run --rm -v foxing_foxing-data:/data -v "$PWD":/backup debian:bookworm-slim \
  sh -c 'rm -rf /data/* && tar xzf /backup/foxing-data-YYYY-MM-DD.tar.gz -C /data && chown -R 10001:10001 /data'
docker compose up -d
```

Compose prefixes volume names with the project name (`foxing`, set in `compose.yaml`), so the volume is `foxing_foxing-data`; check with `docker volume ls`. Keep your `.env` (especially `APP_SECRET`) with the backup.

### Upgrading from the `calibre-rs` name

The app was called `calibre-rs` before it became Foxing. The Compose project, service and volume were renamed too, so an existing install starts on an empty `foxing_foxing-data` volume until you copy the old one over (the old volume is left untouched):

```sh
docker compose -p calibre down
docker volume create foxing_foxing-data
docker run --rm -v calibre_calibre-data:/from:ro -v foxing_foxing-data:/to debian:bookworm-slim \
  sh -c 'cp -a /from/. /to/ && chown -R 10001:10001 /to'
docker compose up -d
```

Keep the same `APP_SECRET`: it still decrypts the stored SMTP password. Everyone signs in again once (the session cookie is now `foxing_session`), and the theme and reader preferences saved in the browser reset once. Plugins now receive `FOXING_PLUGIN_*` environment variables instead of `CALIBRE_PLUGIN_*`, and `CALIBRE_IMAGE` in `.env` becomes `FOXING_IMAGE`.

## Security notes

- The container runs as the non-root user `foxing` (uid 10001).
- Plugin upload is disabled by default (`ALLOW_PLUGIN_UPLOAD=false`). Plugins are trusted code: each one runs as a normal process with the server's user and file access, with an empty environment, a throwaway working directory and a timeout (30 seconds unless the plugin sets `timeout_secs`, at most one hour). This limits accidents, it is not a sandbox. Install only plugins you have read, and enable uploads only if you trust every admin. The bundled plugins in `./plugins` are mounted read-only; the image also ships a copy in `/opt/foxing/plugins-default` (set `PLUGINS_PATH=/opt/foxing/plugins-default` when running the image without a repository checkout).
- Settings (SMTP, plugins, Calibre import, devices, users) are admin-only.
- Failed sign-ins are limited in two independent ways, on the web form, the JSON API and OPDS Basic auth alike; a refused attempt gets `429` with `Retry-After`. Sessions that are already open keep working. The counters live in memory and are cleared by a restart, which is also how an admin who locked themselves out gets back in.
  - Per username: after 5 failures within 15 minutes, the username is locked for 15 minutes. Anyone who knows a username can keep it locked; keep an existing session open or restart the server if that happens.
  - Per client: after 20 failures within 15 minutes from one client, across any usernames, that client is blocked for 15 minutes. A client is one IPv4 address or one IPv6 `/64` network. Only failures count, and a successful sign-in does not reset the count. The limit is high enough for a household behind one router, but not for every visitor arriving through one address: set up the proxy or tunnel so that Foxing sees each visitor's address.
  - The client is the TCP peer address. `X-Forwarded-For` is read only when the peer is listed in `TRUSTED_PROXIES`; Foxing then takes the rightmost address in the header that is not itself a trusted proxy, so entries a client adds on the left are ignored. Entries must be bare IP addresses (no port), otherwise the request is refused with `400`. A trusted proxy that sends no `X-Forwarded-For` puts all its clients in one bucket, and a proxy that is not listed counts as one client for everyone behind it. The RFC 7239 `Forwarded` header is ignored.
  - Unknown clients: at startup Foxing reads the container's default gateways (`/proc/net/route` and `/proc/net/ipv6_route`; none outside Linux). A client address equal to a gateway means the platform hid the visitor's address (a tunnel on the host, or Docker port forwarding that does not keep it; see [Without opening ports](#without-opening-ports) and the public profile section above). Such sign-ins skip the per-client limit and keep the per-username limit, and a warning naming the likely causes is logged at most once every 15 minutes. When `TRUSTED_PROXIES` lists the gateway, the address from `X-Forwarded-For` is used instead, and only a request that resolves to the gateway itself is unknown.
  - `CLIENT_SIGNIN_LIMIT=off` turns the per-client limit off for every client and keeps the per-username limit. Use it only if your setup hides client addresses in a way Foxing does not detect.
  - At most 50,000 clients are tracked. When the table is full, windows that have expired are dropped first; if it is still full, a new client is not tracked (the per-username limit still applies to it) and a warning is logged. Live windows are never dropped, so flooding from many addresses cannot lift a block, and a full table cannot lock out clients it does not track.
- Never commit `.env`. Use a long random `APP_SECRET`.
- Behind HTTPS always set `COOKIE_SECURE=true` (the `compose.public.yaml` override does it). Without it, the `Secure` flag follows the first value of `X-Forwarded-Proto`, so the proxy must overwrite that header, not append to it (Caddy, nginx and Traefik overwrite it by default).
- The SMTP **Test** button (admin only) opens a connection to whatever host and port the admin enters. Admins can use it to probe hosts reachable from the server.

## Plugins

A plugin is a folder with a `plugin.json` and an entrypoint script. On each upload of a format listed in `formats`, Foxing runs `<entrypoint> <format> <input> <output>`. The plugin writes its result to `<output>`, or prints `UNTOUCHED` to keep the upload as it is.

```json
{
  "id": "scan-to-epub",
  "name": "Scan to EPUB",
  "version": "1.0.0",
  "description": "Converts scanned PDFs to EPUB",
  "author": "you",
  "type": "preprocessor",
  "formats": ["pdf"],
  "entrypoint": "run.sh",
  "output_format": "epub",
  "timeout_secs": 900
}
```

- `output_format` (optional, `epub` or `pdf`): the format the plugin writes. Without it, the output is read as the upload's format. With it, the converted file replaces the upload: the book is stored and read as that format.
- `timeout_secs` (optional, 1 to 3600, default 30): the plugin is stopped after this time and the upload fails. The upload request waits for the plugin.

## Local development without Docker

Requires the Rust toolchain pinned in `rust-toolchain.toml`.

```sh
APP_SECRET=$(openssl rand -hex 32) ADMIN_USERNAME=admin ADMIN_PASSWORD=changeme cargo run -p web
```

Defaults: database `library.db` and library `./library` in the current directory, plugins from `./plugins`, port 3000.

### Interactive islands (WebAssembly)

Pages are rendered on the server; the interactive parts (live search, book modals, device picker, uploads, reader controls, theme and account menus) are Leptos islands in `crates/islands`, compiled to WebAssembly and served from `/islands/`. The server reads the bundle from `ISLANDS_PATH` (default `./islands-pkg`; `/opt/foxing/islands` in the Docker image, which builds it in its own stage). Without a bundle the pages still render and every link and form keeps working, but the interactive parts stay static.

One-time setup, with a `rustup`-managed toolchain (the WASM target is declared in `rust-toolchain.toml`):

```sh
cargo install wasm-bindgen-cli --version "$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/[^0-9.]/, ""); print; exit}' Cargo.lock)" --locked
```

Build the bundle after changing `crates/islands`:

```sh
./scripts/build_islands.sh          # writes ./islands-pkg (its own target dir: target/islands)
./scripts/build_islands.sh --clippy # lints the WASM build
```

Real-browser check of every island (needs Chrome, Node 22 and `zip`; builds everything, starts a throwaway server and drives headless Chrome):

```sh
./scripts/islands_e2e.sh                            # ISLANDS_E2E_CHROME=/path/to/chrome to override the binary
ISLANDS_E2E_ONLY="live search" ./scripts/islands_e2e.sh
```

Quality gates (the CI workflow runs all of them on every push and pull request):

```sh
./scripts/lint_no_comments.sh
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
rust-analyzer diagnostics .
./scripts/build_islands.sh --clippy
./scripts/islands_e2e.sh
./scripts/eval_ui_harmony.sh # 375 px and 1280 px: overflow, 44 px targets, WCAG AA contrast, reader iframe
./scripts/smoke_compose.sh   # builds the image, uploads and downloads an EPUB, compares SHA-256
```

CI runs these on the organisation's self-hosted runners, inside the image from `ci/Dockerfile`: `ci/run.sh <command>` builds that image with the local Docker and runs the command in it (`ci/run.sh --docker` also hands it the Docker socket and the host network, for the smoke test). The image carries everything listed below.

The scripts need `python3.13`, `openssl`, `curl`, Node 22 and Chrome or Chromium. `UI_CHECK_CHROME` and `ISLANDS_E2E_CHROME` point to the browser binary, `CHROME_EXTRA_ARGS` adds flags (for example `--no-sandbox` inside a container), and `CARGO_TARGET_DIR` is honoured.

The smoke test uses its own Compose project (`foxing-smoke`), a temporary env file and port `SMOKE_PORT` (default 3900), and removes its volumes when done; it never touches your `.env` or `foxing-data`.

## Publishing the image

Pushing a `v*` tag runs the **Release image** workflow. It builds `linux/amd64` and `linux/arm64` natively and publishes `ghcr.io/<owner>/foxing` with the tags `X.Y.Z`, `X.Y` and `latest`:

```sh
git tag v0.1.0
git push origin v0.1.0
```

Running the workflow by hand (Actions → Release image → Run workflow) publishes a `sha-<commit>` tag only.

To pull a private image, sign in first with a token that has `read:packages`:

```sh
echo "$TOKEN" | docker login ghcr.io -u <owner> --password-stdin
```

On another machine, copy `compose.yaml`, `compose.public.yaml`, `Caddyfile` and `.env`, set `FOXING_IMAGE=ghcr.io/<owner>/foxing:latest` in `.env`, create empty `plugins/` and `calibre-import/` directories (or copy the repository's `plugins/`), then:

```sh
docker compose pull
docker compose up -d --no-build
```
