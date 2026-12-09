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
| `DOMAIN` | empty | Public hostname for the `public` profile |
| `FOXING_IMAGE` | `foxing:latest` | Image name, see [Publishing the image](#publishing-the-image) |

### Importing a Calibre library

Put (or symlink) your Calibre library under `./calibre-import/` next to `compose.yaml`. It is mounted read-only at `/import` and server-side import paths must stay inside that directory (for example `/import/Foxing Library`).

## Sharing

### On your local network

`docker compose up -d` publishes the server on all interfaces. Other devices on the LAN can reach it at `http://<machine-ip>:3000` (find the IP with `ip addr` on Linux or `ipconfig getifaddr en0` on macOS).

### On the Internet with automatic HTTPS (Caddy)

Point a DNS record for your domain to the machine, open ports 80 and 443, set `DOMAIN` in `.env`, then start with the `public` profile and the override file that forces `COOKIE_SECURE=true`:

```sh
docker compose -f compose.yaml -f compose.public.yaml --profile public up -d
```

Caddy obtains and renews certificates automatically (state kept in the `caddy-data` and `caddy-config` volumes) and proxies to `foxing:3000`. Port 3000 is still published for LAN use; set `PORT=127.0.0.1:3000` in `.env` to keep it local to the host only.

### Without opening ports

Use [Tailscale](https://tailscale.com/) (reach `http://<tailscale-ip>:3000` from your tailnet, or `tailscale serve` / `tailscale funnel` for HTTPS) or a [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/) pointing at `http://localhost:3000`. When the tunnel terminates HTTPS, set `COOKIE_SECURE=true`.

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
- Plugin upload is disabled by default (`ALLOW_PLUGIN_UPLOAD=false`). Plugins are trusted code: each one runs as a normal process with the server's user and file access, with an empty environment, a throwaway working directory and a timeout (30 seconds unless the plugin sets `timeout_secs`, at most one hour). This limits accidents, it is not a sandbox. Install only plugins you have read, and enable uploads only if you trust every admin. Foxing ships no plugins.
- Settings (SMTP, plugins, Calibre import, devices, users) are admin-only.
- After 5 failed sign-ins within 15 minutes, a username is locked for 15 minutes (web form, JSON API and OPDS Basic auth alike; the server answers `429` with `Retry-After`). Sessions that are already open keep working. The counter lives in memory and is cleared by a restart, which is also how an admin who locked themselves out gets back in. The lock is keyed on the username only (behind a proxy every client shares one IP), so anyone who knows a username can keep it locked; keep an existing session open or restart the server if that happens.
- Never commit `.env`. Use a long random `APP_SECRET`.
- Behind HTTPS always set `COOKIE_SECURE=true` (the `compose.public.yaml` override does it). Without it, the `Secure` flag follows the first value of `X-Forwarded-Proto`, so the proxy must overwrite that header, not append to it (Caddy, nginx and Traefik overwrite it by default).
- The SMTP **Test** button (admin only) opens a connection to whatever host and port the admin enters. Admins can use it to probe hosts reachable from the server.

## Plugins

Foxing ships no plugins. You add them at runtime, without rebuilding the image, and keep them wherever you like (a private repository works).

### Installing a plugin

- **From the web UI**: set `ALLOW_PLUGIN_UPLOAD=true`, then upload the plugin's `.zip` under **Settings > Plugins**. It is active right away, without a restart. Uploading a plugin with an id that is already installed replaces it, which is how you update one. The same page configures, disables and deletes plugins.
- **By hand**: copy the plugin's folder into the plugins directory (`PLUGINS_PATH`) and restart. With Docker Compose that directory is `/data/plugins` in the `foxing-data` volume: `docker compose cp ./my-plugin foxing:/data/plugins/my-plugin && docker compose restart foxing`.

Plugins installed in the `foxing-data` volume survive image upgrades. Earlier versions of `compose.yaml` mounted `./plugins` read-only, which made uploads fail; copy anything you kept there into the volume as shown above.

### Writing a plugin

A plugin is a folder, or a `.zip` of it (the folder may be at the root of the archive or one level down), with a `plugin.json` and an entrypoint. On each upload of a format listed in `formats` (all formats if the list is empty), Foxing runs `<entrypoint> <format> <input> <output>`. The plugin writes its result to `<output>`, or prints `UNTOUCHED` to keep the upload as it is. A non-zero exit refuses the upload and shows the plugin's standard error to the user.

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
- `id`: 1 to 64 letters, digits, `_` or `-`. It names the plugin's folder.
- `entrypoint`: a file inside the plugin folder. Foxing marks it executable on upload. It runs with `PATH=/usr/local/bin:/usr/bin:/bin`, so a script needs an interpreter that exists in the image (the image has `bash`, `zip`, `unzip` and `curl`; anything else, such as Python, has to come with the plugin or a derived image).
- `output_format` (optional, `epub` or `pdf`): the format the plugin writes. Without it, the output is read as the upload's format. With it, the converted file replaces the upload: the book is stored and read as that format.
- `timeout_secs` (optional, 1 to 3600, default 30): the plugin is stopped after this time and the upload fails. The upload request waits for the plugin.
- `config_schema` (optional): settings shown on the plugin's card in **Settings > Plugins**. Each field has `name`, `label`, `description`, `field_type` (`Text`, `Secret`, `File`, `StringList`, `Boolean` or `Number`), `required` and `default_value`.

The plugin also receives `FOXING_PLUGIN_FORMAT`, `FOXING_PLUGIN_INPUT`, `FOXING_PLUGIN_OUTPUT`, `FOXING_PLUGIN_DIR` (its own folder) and `FOXING_PLUGIN_CONFIG` (its saved settings as a JSON object).

Calibre plugins do not run as they are: they are Python modules written against Calibre's own API. Wrap the logic you need in a Foxing plugin instead.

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

On another machine, copy `compose.yaml`, `Caddyfile` and `.env`, set `FOXING_IMAGE=ghcr.io/<owner>/foxing:latest` in `.env`, create an empty `calibre-import/` directory, then:

```sh
docker compose pull
docker compose up -d --no-build
```

## License

Foxing is licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE) for attribution.
