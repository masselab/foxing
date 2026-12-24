<p align="center"><img src="crates/web/src/assets/favicon.svg" width="96" height="96" alt="Foxing logo: a fox face drawn as an open book"></p>

# Foxing

<!-- ANCHOR: intro -->
A self-hosted ebook server written in Rust (Axum + Leptos islands + SQLite). Upload EPUB and PDF files, browse and read your library in the browser, send books to e-readers, import an existing Calibre library, and serve an OPDS catalog to reading apps.
<!-- ANCHOR_END: intro -->

Documentation: <https://masselab.github.io/foxing/>

<!-- ANCHOR: features -->
## Features

- **Library**: upload EPUB and PDF by drag and drop; metadata is read from the file (EPUB OPF, PDF Info and XMP), and a book with missing or invalid details is added anyway, with a list of what to check; duplicates are detected by SHA-256; several authors per book with their sort names, plus translators, illustrators and editors; series with their number, tags, publisher, publication date, languages and ISBN, read from Calibre and EPUB files, with catalog filters; edit title, authors, series, tags, publication details and description, or fill the description, publication details and cover from Open Library or Google Books. Shared shelves (managed by admins) and private shelves per account, with an OPDS feed per shelf. Browse by author or series from the book cards and from OPDS navigation feeds.
- **Catalog**: server-rendered grid with live search, sort, format filter and paging; works without JavaScript, from 320 px phones to desktop; dark, light and black themes; English and French, following the browser's language (English when it asks for neither).
- **Reader**: in-browser EPUB reader with sandboxed book content.
- **E-readers**: OPDS 1.2 catalog for reading apps, KOReader reading-progress sync, a browser portal with a Kindle guide, and send-to-device by email.
- **Calibre import**: from a `metadata.db` upload, a zipped library or a folder on the server.
- **Accounts**: admin and member roles managed from **Settings → Users**, self-service password change under **My account**, Argon2id passwords, sign-in lockout, CSRF checks.
- **Plugins**: external programs that can convert uploads (disabled for upload by default).
- **Deployment**: one Docker image for linux/amd64 and linux/arm64, Docker Compose, all data in one volume.
<!-- ANCHOR_END: features -->

<!-- ANCHOR: install -->
## Quick start (Docker Compose)

```sh
cp .env.example .env
$EDITOR .env            # set APP_SECRET (openssl rand -hex 32), ADMIN_USERNAME and ADMIN_PASSWORD
docker compose up -d --wait
```

Open <http://localhost:3000> and sign in with `ADMIN_USERNAME` / `ADMIN_PASSWORD`. The admin account is created on first start, only when no account exists yet. On an empty database the server refuses to start until both are set and valid: `--wait` then exits with an error and `docker compose logs foxing` shows the reason. Once an account exists the pair is ignored, so you can remove `ADMIN_PASSWORD` from `.env`.

All state (SQLite database and book files) lives in the `foxing-data` named volume, mounted at `/data`.

### Configuration

Foxing reads its settings from environment variables. With Docker Compose, every variable in `.env` reaches the server (any of the second table too); `compose.yaml` fixes the paths and the container port.

**In `.env` (Docker Compose)**

| Variable | Default | Purpose |
|---|---|---|
| `PORT` | `3000` | Host port published by Compose. The container always listens on 3000. |
| `APP_SECRET` | required by Compose | At least 32 characters (after trimming spaces). Encrypts the stored SMTP password and signs reader grants. Keep it stable: changing it invalidates those values. |
| `ADMIN_USERNAME` / `ADMIN_PASSWORD` | required on first start | Creates the first admin when the database has no account: username 3 to 50 characters (letters, digits, `_` or `-`), password 6 to 128 characters. Setting only one of them stops startup. Ignored once an account exists. |
| `ALLOW_PLUGIN_UPLOAD` | `false` | Allow admins to upload plugin archives |
| `COOKIE_SECURE` | `false` | Mark session cookies `Secure` and make OPDS links use `https`; must be `true` behind HTTPS |
| `TRUSTED_PROXY_AUTH`, `TRUSTED_PROXY_CIDRS`, `TRUSTED_PROXY_USER_HEADER`, `TRUSTED_PROXY_GROUPS_HEADER`, `TRUSTED_PROXY_ADMIN_USERS`, `TRUSTED_PROXY_ADMIN_GROUP` | `false` / unset | Single sign-on through a reverse proxy, passed to the server as is; see the table below. |
| `HARDCOVER_CLIENT_ID` | unset | Turns on [syncing with Hardcover](#syncing-with-hardcover), passed to the server as is. |
| `FOXING_IMAGE` | `foxing:latest` | Image to run; set `ghcr.io/masselab/foxing:<version>` to use a published image instead of building. Read by Compose only. |
| `FOXING_ENV_FILE` | `.env` | File whose variables Compose passes to the server. Read by Compose only. |

**Read by the server**

These apply when you run the binary or the image without our `compose.yaml`. The second column is the value when the variable is unset; the image's own value, when it sets one, is in the third.

| Variable | Default (binary) | In the image | Purpose |
|---|---|---|---|
| `PORT` | `3000` | `3000` | Port the server listens on |
| `APP_SECRET` | `<LIBRARY_PATH>/.app_secret` | none | Same rule as above. When unset, the server creates a random secret in `<LIBRARY_PATH>/.app_secret` on first start and logs a warning: back that file up with the data. |
| `ADMIN_USERNAME` / `ADMIN_PASSWORD` | unset | unset | Same as above |
| `DATABASE_URL` | `sqlite://library.db?mode=rwc` | `sqlite:///data/library.db?mode=rwc` | SQLite database. It runs in WAL mode, so `library.db-wal` and `library.db-shm` sit next to it. |
| `LIBRARY_PATH` | `./library` | `/data/library` | Book files and the generated `.app_secret` |
| `PLUGINS_PATH` | `./plugins` | `/data/plugins` | Installed plugins |
| `ISLANDS_PATH` | `./islands-pkg` | `/opt/foxing/islands` | WebAssembly bundle of the interactive parts |
| `IMPORT_ROOT` | unset: server-side Calibre import is refused | `/import` | Directory that server-side Calibre import paths must stay inside |
| `AUTO_IMPORT_PATH` | unset: nothing is imported automatically | unset | Folder watched for new books: see [Importing books dropped into a folder](#importing-books-dropped-into-a-folder). Startup stops if it is not an existing directory. |
| `HARDCOVER_CLIENT_ID` | unset: no Hardcover sync | unset | Client ID of a public Hardcover app with the Device Authorization Grant turned on (see [Syncing with Hardcover](#syncing-with-hardcover)) |
| `HARDCOVER_API_URL` | `https://api.hardcover.app` | unset | Hardcover API address, for tests against a stand-in |
| `ALLOW_PLUGIN_UPLOAD` | `false` | `false` | Same as above |
| `COOKIE_SECURE` | `false` | `false` | Same as above |
| `DELIVERY_SENDS_PER_HOUR` | `20` | `20` | Books each account may send by email per hour. Past it, a send is refused with `429` and `Retry-After`. Members can only send to the e-readers registered under **Settings > Devices**; admins can send to any address. |
| `TRUSTED_PROXY_AUTH` | `false` | `false` | Trust the user named by a reverse proxy (see [Single sign-on through a reverse proxy](#single-sign-on-through-a-reverse-proxy)). The other `TRUSTED_PROXY_*` variables are refused unless this is `true`. |
| `TRUSTED_PROXY_CIDRS` | unset | unset | Required with `TRUSTED_PROXY_AUTH=true`: comma-separated addresses or CIDR blocks of the proxy, matched against the TCP peer (never `X-Forwarded-For`). `0.0.0.0/0` and `::/0` are refused. |
| `TRUSTED_PROXY_USER_HEADER` | `Remote-User` | unset | Header that carries the user name |
| `TRUSTED_PROXY_GROUPS_HEADER` | `Remote-Groups` | unset | Header that carries the comma-separated groups |
| `TRUSTED_PROXY_ADMIN_USERS` | unset | unset | Comma-separated user names that get the admin role |
| `TRUSTED_PROXY_ADMIN_GROUP` | unset | unset | Group whose members get the admin role |
| `OPEN_LIBRARY_URL` / `OPEN_LIBRARY_COVERS_URL` | `https://openlibrary.org` / `https://covers.openlibrary.org` | unset | Open Library endpoints for the online metadata search (a mirror, or a local stand-in for tests) |
| `GOOGLE_BOOKS_URL` / `GOOGLE_BOOKS_COVERS_URL` | `https://www.googleapis.com` / `https://books.google.com` | unset | Google Books endpoints for the same search |
| `GOOGLE_BOOKS_API_KEY` | unset | unset | Google Books API key (free, from a Google Cloud project with the Books API enabled). Without it, Google Books is not queried and the search says so |
| `RUST_LOG` | `info,web=debug,tower_http=debug` | `info` | Log filter, in [`tracing` `EnvFilter`](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html) syntax |

Boolean variables accept `1`, `true`, `yes` or `on`, and `0`, `false`, `no`, `off` or an empty value, in any case. Any other value stops the server at startup with an error that names the variable.

### Importing a Calibre library

Put (or symlink) your Calibre library under `./calibre-import/` next to `compose.yaml`. It is mounted read-only at `/import` and server-side import paths must stay inside that directory (for example `/import/Foxing Library`).

Importing the same library again is safe. A book whose files are already in Foxing (same SHA-256) is updated from Calibre instead of added twice: its title, authors, series, tags, publication details, description and Calibre added date are replaced by Calibre's, so edits made in Foxing to those fields are lost. This also repairs books imported by Foxing 0.3 or earlier, which stored several authors as one ("A, B"). A book whose files carry another Calibre book's identity is skipped with a reason. A detail Foxing cannot use (an ISBN with a wrong check digit, an unknown language) is left out and listed in the import report; the book is still imported.

### Importing books dropped into a folder

Set `AUTO_IMPORT_PATH` to a folder and Foxing imports every EPUB or PDF file put in it, as if it had been uploaded: same metadata reading, same plugins, same refusal of a file already in the library. With Compose, add a `compose.override.yaml` next to `compose.yaml`:

```yaml
services:
  foxing:
    environment:
      AUTO_IMPORT_PATH: /auto-import
    volumes:
      - ./auto-import:/auto-import
```

Create `./auto-import` before starting and make it writable by the container user (uid `10001`), for example with `mkdir auto-import && sudo chown 10001:10001 auto-import`, or Docker creates it owned by root and Foxing cannot clear it.

- A file is imported once its size and modification time have stayed the same for a few seconds, so a copy still in progress is left alone. Files whose name starts with `.` and files with another extension (`book.epub.part`, `notes.txt`) are ignored.
- An imported file is deleted from the folder; the library keeps its own copy.
- A file that cannot be imported (already in the library, unreadable, a title over the length limit) is moved to `failed/` inside the folder, with the reason in a `<name>.error.txt` file next to it. Foxing never looks inside `failed/`: fix the file and move it back to import it again.
- Only the top level of the folder is watched. Files already there when Foxing starts are imported too. The folder is also checked every minute, for network shares that do not report new files.

### Syncing with Hardcover

Each account can sync its reading statuses (want to read, reading, read, abandoned) with its own [Hardcover](https://hardcover.app) library, both ways.

1. On hardcover.app, under **Developer Apps**, register a **public** app with **Device Authorization Grant** turned on and the scopes `read:me:content`, `read:catalog`, `read:library` and `write:library`. Set `HARDCOVER_CLIENT_ID` to its client ID.
2. Each person opens **My account → Hardcover → Connect Hardcover**, then enters the code shown at hardcover.app/link. No Hardcover password or token goes through Foxing; the sign-in it receives is stored encrypted with `APP_SECRET`.
3. Statuses go out every 5 minutes, at most 20 books per account at a time, or at once with **Sync now**. Books are found on Hardcover by ISBN; a book without one, or one Hardcover doesn't know, stays local and is counted as such on the account page. Clearing a status in Foxing leaves the book in your Hardcover library.
4. Each sync first reads the changes made on Hardcover since the last one (up to 500 entries a run) and applies them to the books of the library that share an ISBN with the Hardcover book. When a book was changed on both sides, the latest change wins. Hardcover's *paused* and *ignored* shelves have no match in Foxing and are left alone, as are books removed from the Hardcover library. A book read on Hardcover but absent from Foxing is not added.
<!-- ANCHOR_END: install -->

<!-- ANCHOR: sharing -->
## Sharing

### On your local network

`docker compose up -d` publishes the server on all interfaces. Other devices on the LAN can reach it at `http://<machine-ip>:3000` (find the IP with `ip addr` on Linux or `ipconfig getifaddr en0` on macOS).

### Without opening ports

Use [Tailscale](https://tailscale.com/) (reach `http://<tailscale-ip>:3000` from your tailnet, or `tailscale serve` / `tailscale funnel` for HTTPS) or a [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/) pointing at `http://localhost:3000`. When the tunnel terminates HTTPS, set `COOKIE_SECURE=true`.

### Single sign-on through a reverse proxy

Behind an authenticating reverse proxy (one that signs users in itself and passes the user name to the application in a header, often called forward auth), Foxing can trust that user name instead of showing its own sign-in form. Set `TRUSTED_PROXY_AUTH=true` and `TRUSTED_PROXY_CIDRS` to the proxy's address, then:

- A request whose TCP peer is in `TRUSTED_PROXY_CIDRS`, that carries `Remote-User` and no `Authorization` header, is signed in as that user. The account is created on first sight with no usable password (the role is member unless `TRUSTED_PROXY_ADMIN_USERS` or `TRUSTED_PROXY_ADMIN_GROUP` say admin), and the response sets the normal `foxing_session` cookie so the pages, covers and downloads keep working.
- With `TRUSTED_PROXY_ADMIN_USERS` or `TRUSTED_PROXY_ADMIN_GROUP` set, the role follows the proxy on every request: leaving the group demotes the account (the last admin is never demoted). Without them, roles stay as set under **Settings → Users**.
- When the proxy names another user than the session cookie, or the account's role changes, the old session is closed and a new one is issued.
- A proxy name that matches an existing local account signs in as that account, admins included. Only enable this with an identity provider that assigns user names itself: if users can pick or register their own name, one of them can take the name of a local admin.
- A user name that does not fit Foxing's rules (3 to 50 letters, digits, `_` or `-`) is refused with `403`. Some identity providers send a name built from an e-mail address (with `@` or `.`); configure the proxy to send a plain user name.
- The header is ignored from any other peer, on public pages (`/login`, `/healthz`...) and when the request carries Basic credentials, so OPDS apps keep using [app passwords](#opds-for-e-readers).
- `/login` keeps working as a local fallback, and accounts created by the proxy have no password until an admin sets one.

The proxy must be the only way to reach Foxing, and it must never forward an identity header sent by the client:

- Don't publish Foxing's port: with `ports:` in Compose, LAN clients reach it through Docker's gateway address, which is inside the Docker network's CIDR. Give the proxy a fixed address and trust only that address (for example `192.0.2.10/32`), not the whole network.
- Remove `Remote-User`, `Remote-Groups` and the other identity headers from client requests on every route, including the routes the proxy lets through without signing in (such as `/opds/*` for e-readers). Many proxies only replace these headers on the routes they authenticate; check that a request sent with a forged `Remote-User` on an unauthenticated route reaches Foxing without it.

Every link in the OPDS feed (covers and downloads included) lives under `/opds/`, so exempting `/opds/*` from the proxy's sign-in is enough for e-readers. Foxing reads only the user and groups headers.

## OPDS for e-readers

Add the catalog `http(s)://<host>:<port>/opds` in your reading app (KOReader, Moon+ Reader, Thorium, Panels...). It uses HTTP Basic authentication, so only expose it over HTTPS outside your LAN.

Rather than your account password, give each app its own **app password**: under **My account → App passwords (OPDS)**, name the device and create one. It is shown once (24 characters in groups of four; the app accepts it with or without the dashes, in any case); enter your username and that password in the app. An app password only reads: it opens the catalog, covers, downloads and the reader, never the settings, your account page or any change. Revoke it on the same page when you lose or give away the device. Failed app passwords do not lock the account, and an app password keeps working while the account password is locked.

### KOReader progress sync

Foxing also serves KOReader's progress sync protocol (the one of KOReader's own sync server), so KOReader devices signed in with the same account resume each other's position. In KOReader, open **Tools → Progress sync**, set **Custom sync server** to `http(s)://<host>:<port>/kosync`, then **Login** (not Register: accounts are created in Foxing) with your username and an app password. App passwords created before this release cannot log in to the sync: create a new one. KOReader identifies a book by a fingerprint of its file (or of its file name, depending on its setting), so a book syncs between devices that hold the same file, for example when they all downloaded it from the OPDS catalog. Foxing keeps the last position pushed for each book and account (at most 20,000 books per account); the position is KOReader's own and the web reader does not use it yet.
<!-- ANCHOR_END: sharing -->

<!-- ANCHOR: operations -->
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

## Upgrading

1. Back up the data volume (see above) and keep your `.env`.
2. Update and restart, depending on how you run Foxing:

   - **Published image** (`FOXING_IMAGE` set to `ghcr.io/masselab/foxing:<version>`): change the tag in `.env` if you pin one, then

     ```sh
     docker compose pull
     docker compose up -d --no-build
     ```

   - **Built from this repository**:

     ```sh
     git pull
     docker compose up -d --build
     ```

Database migrations run automatically at startup. They are not reversible: to go back to an older version, restore the backup taken before the upgrade. Pin `FOXING_IMAGE` to a version tag (for example `ghcr.io/masselab/foxing:0.4`) rather than `latest` to choose when you upgrade. Release notes are in [CHANGELOG.md](CHANGELOG.md).

### Image tags

`ghcr.io/masselab/foxing` is published for `linux/amd64` and `linux/arm64` with these tags:

| Tag | Points to | Moves |
| --- | --- | --- |
| `latest` | The newest stable release | On each stable release |
| `X.Y.Z` (for example `0.4.0`) | That release | Never |
| `X.Y` (for example `0.4`) | The newest patch release of `X.Y` | On each patch release |
| `X` (from `1.0.0` on) | The newest release of major version `X` | On each minor or patch release |
| `X.Y.Z-rc.N` (also `-beta.N`, `-alpha.N`) | That pre-release, for testing | Never; it does not move `latest`, `X.Y` or `X` |
| `edge` | The latest commit on `main`, not released | On every push to `main` |
| `sha-<commit>` | One commit on `main` | Never |

Use `latest` or `X.Y` for a stable install. `edge` and the `sha-` tags are development builds: they can include database migrations that no release has yet, so back up before trying one and do not go back to a release afterwards without restoring that backup.
<!-- ANCHOR_END: operations -->

<!-- ANCHOR: security -->
## Security notes

- The container runs as the non-root user `foxing` (uid 10001).
- Plugin upload is disabled by default (`ALLOW_PLUGIN_UPLOAD=false`). Plugins are trusted code: each one runs as a normal process with the server's user and file access, with a minimal environment (only the variables listed under "Writing a plugin" in the Plugins section, none of the server's), a throwaway working directory and a timeout (30 seconds unless the plugin sets `timeout_secs`, at most one hour). This limits accidents, it is not a sandbox. Install only plugins you have read, and enable uploads only if you trust every admin. Foxing ships no plugins.
- Settings (SMTP, plugins, Calibre import, devices, users) are admin-only.
- Admins create accounts, change roles, reset passwords and delete accounts under **Settings → Users**. A reset or a deletion closes that account's sessions; changing your own password under **My account** closes your other sessions. Admins cannot change their own role or delete themselves there, and the last admin can never be demoted or deleted.
- HTTP Basic credentials (account password or app password) are accepted only on read-only `GET` routes (OPDS, covers, downloads, reader). Settings, account management and every change need a signed-in web session, so a password sent by an e-reader cannot reach the admin pages.
- App passwords are stored as SHA-256 hashes, plus SHA-256 hashes of the MD5 key KOReader's progress sync sends (with and without the dashes); deleting an account, or an admin resetting its password, deletes its app passwords. Each account holds at most 20.
- After 5 failed sign-ins within 15 minutes, a username is locked for 15 minutes (web form, JSON API and OPDS Basic auth with the account password alike; the server answers `429` with `Retry-After`). Sessions that are already open keep working. The counter lives in memory and is cleared by a restart, which is also how an admin who locked themselves out gets back in. The lock is keyed on the username only (behind a proxy every client shares one IP), so anyone who knows a username can keep it locked; keep an existing session open or restart the server if that happens. App passwords are not affected by the lock.
- Never commit `.env`. Use a long random `APP_SECRET`.
- Behind HTTPS always set `COOKIE_SECURE=true`. Without it, the `Secure` flag follows the first value of `X-Forwarded-Proto`, so the proxy must overwrite that header, not append to it (Caddy, nginx and Traefik overwrite it by default).
- **Search online** in the book editor sends the title and authors typed there, and nothing else, from the server to Open Library (no account) and, when `GOOGLE_BOOKS_API_KEY` is set, to Google Books. Only the first author of the byline is sent. The browser never contacts them: candidate covers are fetched and checked by the server. Answers are bounded (10 s timeout, 2 MiB per answer, 5 MiB per cover, 5 results per service), and a cover is stored only after it decodes as a JPEG, PNG or WebP image. The search runs only when a member clicks the button.
- The SMTP **Test** button (admin only) opens a connection to whatever host and port the admin enters. Admins can use it to probe hosts reachable from the server.
<!-- ANCHOR_END: security -->

<!-- ANCHOR: plugins -->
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

- `id`: 1 to 64 letters, digits, `_` or `-`. It names the plugin's folder.
- `entrypoint`: a file inside the plugin folder. Foxing marks it executable on upload. It runs with `PATH=/usr/local/bin:/usr/bin:/bin`, so a script needs an interpreter that exists in the image (the image has `bash`, `zip`, `unzip` and `curl`; anything else, such as Python, has to come with the plugin or a derived image).
- `output_format` (optional, `epub` or `pdf`): the format the plugin writes. Without it, the output is read as the upload's format. With it, the converted file replaces the upload: the book is stored and read as that format.
- `timeout_secs` (optional, 1 to 3600, default 30): the plugin is stopped after this time and the upload fails. The upload request waits for the plugin.
- `config_schema` (optional): settings shown on the plugin's card in **Settings > Plugins**. Each field has `name`, `label`, `description`, `field_type` (`Text`, `Secret`, `File`, `StringList`, `Boolean` or `Number`), `required` and `default_value`.

The plugin runs with only these environment variables, none of the server's: `FOXING_PLUGIN_FORMAT`, `FOXING_PLUGIN_INPUT` and `FOXING_PLUGIN_OUTPUT` (the same values as its arguments), `FOXING_PLUGIN_DIR` (its own folder), `FOXING_PLUGIN_CONFIG` (its saved settings as a JSON object), `PATH` (as above), `HOME` and `TMPDIR` (both its throwaway working directory) and `LANG=C.UTF-8`.

Calibre plugins do not run as they are: they are Python modules written against Calibre's own API. Wrap the logic you need in a Foxing plugin instead.
<!-- ANCHOR_END: plugins -->

<!-- ANCHOR: development -->
## Local development without Docker

Requires the Rust toolchain pinned in `rust-toolchain.toml`.

```sh
APP_SECRET=$(openssl rand -hex 32) ADMIN_USERNAME=admin ADMIN_PASSWORD=changeme cargo run -p web
```

Defaults: database `library.db` and library `./library` in the current directory, plugins from `./plugins`, port 3000. The "Configuration" section lists the variables that change them.

### Interactive islands (WebAssembly)

Pages are rendered on the server; the interactive parts (live search, book modals, device picker, uploads, reader controls, theme and account menus) are Leptos islands in `crates/islands`, compiled to WebAssembly and served from `/islands/`. The server reads the bundle from `ISLANDS_PATH` (default `./islands-pkg`; `/opt/foxing/islands` in the Docker image, which builds it in its own stage). Without a bundle the pages still render and every link and form keeps working, but the interactive parts stay static.

One-time setup, with a `rustup`-managed toolchain (the WASM target is declared in `rust-toolchain.toml`) and [mise](https://mise.jdx.dev), which installs the `wasm-bindgen` CLI and Node versions pinned in `mise.toml`:

```sh
mise install
```

Build the bundle after changing `crates/islands`:

```sh
./scripts/build_islands.sh          # writes ./islands-pkg (its own target dir: target/islands)
./scripts/build_islands.sh --clippy # lints the WASM build
```

Real-browser checks with [Playwright Test](https://playwright.dev) (needs Chrome, Node 22 with npm and `zip`): one script builds everything, starts two throwaway servers, seeds them and runs the island scenarios (project `islands`) and the UI check from 320 to 1280 px (project `ui-check`). On failure a trace is kept in `e2e/test-results/`.

```sh
./scripts/browser_e2e.sh                                  # E2E_CHROME=/path/to/chrome to use another browser
./scripts/browser_e2e.sh --project islands -g "live search" # any Playwright Test option: --headed, --ui, --debug
```

To build, test and contribute, see [CONTRIBUTING.md](CONTRIBUTING.md).
<!-- ANCHOR_END: development -->

<!-- ANCHOR: ai -->
## How AI is used

Most of Foxing's code, tests and documentation is written with [Claude Code](https://claude.com/claude-code), an AI coding agent. As of 0.4.0, about nine commits in ten credit Claude as author or co-author; the commit trailers show which ones (`git log --grep "Co-Authored-By: Claude"`).

Code changes go through the same automated checks whoever or whatever wrote them: strict lints, tests on real files and a real SQLite database, scenarios in a real browser, and a smoke test when the Docker image is affected. Dependencies are audited for known vulnerabilities every day. None of this is an independent security audit: read the [security notes](https://masselab.github.io/foxing/security.html) before exposing an instance to the internet.

Foxing itself has no AI feature and calls no AI service.
<!-- ANCHOR_END: ai -->

## License

Foxing is licensed under the [Apache License, Version 2.0](LICENSE).
