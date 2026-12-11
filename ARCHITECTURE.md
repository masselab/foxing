# Architecture

This document describes the high-level architecture of Foxing. Read it to find where a change belongs before you open the code. It names files and types rather than linking to lines, so use your editor's symbol search to jump to them. `./scripts/lint_docs.sh` checks that every path written here still exists.

## Bird's-eye view

Foxing is one Rust binary that serves an ebook library over HTTP. A browser request goes through an Axum route, which calls an application use case, which works on domain types through traits that the infrastructure crate implements with SQLite, the local file system, SMTP and external plugin processes. Pages are rendered on the server as HTML. A few interactive parts are Leptos islands compiled to WebAssembly and hydrated in the browser; every page and form also works without them.

All state lives in one SQLite database (`DATABASE_URL`) and one directory of book files (`LIBRARY_PATH`). Settings come from environment variables only, read once at startup.

## Code map

The workspace is a hexagonal layout: the inner crates know nothing about the outer ones.

```text
web ──▶ application ──▶ domain
 │                        ▲
 └──▶ infrastructure ─────┘
islands (WebAssembly, talks to web over HTTP only)
```

### `crates/domain`

Entities (`Book`, `BookFile`, `Author`, users, devices...), value types that refuse invalid input at construction, `DomainError`, and the traits the outer layers implement: repositories (`crates/domain/src/repositories.rs`), file storage and content readers (`crates/domain/src/storage.rs`), delivery and SMTP testing (`crates/domain/src/delivery.rs`), plugins (`crates/domain/src/plugins.rs`) and the `LibraryUnitOfWork` transaction boundary (`crates/domain/src/catalog.rs`). The OPDS feed model and its XML escaping are here too (`crates/domain/src/opds.rs`).

**Invariant:** no I/O and no dependency on any other workspace crate. Traits are async (`async-trait`) but the crate does not depend on Tokio.

### `crates/application`

One use case per file in `crates/application/src/use_cases`, named after what the user does (`upload_book.rs`, `send_book_to_device.rs`, `read_pdf_page.rs`...). A use case takes its collaborators as `Arc<dyn Trait>` and holds the business rules: duplicate detection by SHA-256, plugin preprocessing on upload, the sign-in lockout (`login_attempts.rs`), and so on. `crates/application/src/plugins.rs` keeps the registry of loaded plugins.

**Invariant:** depends on `domain` only. A use case never sees an HTTP type or a SQL query.

### `crates/infrastructure`

The adapters:

- `crates/infrastructure/src/sqlite`: sqlx repositories, the unit of work, text size limits. Migrations are SQL files in `migrations`, embedded and applied at startup; they only go forward.
- `crates/infrastructure/src/storage`: book files on the local disk.
- `crates/infrastructure/src/extractors`: metadata from EPUB (OPF) and PDF (Info and XMP).
- `crates/infrastructure/src/reader.rs` and `crates/infrastructure/src/reader_package_cache.rs`: opening EPUB packages for the reader, with a bounded cache. `crates/infrastructure/src/pdf_pages.rs` renders PDF pages to images with hayro, under a concurrency and memory budget.
- `crates/infrastructure/src/import`: Calibre import from `metadata.db`, a zipped library or a server folder confined to `IMPORT_ROOT`.
- `crates/infrastructure/src/plugins`: plugin discovery, zip installation and the process runner that starts a plugin with a cleared environment and a timeout.
- `crates/infrastructure/src/delivery.rs`: send-to-device by SMTP (lettre).
- `crates/infrastructure/src/crypto.rs` and `crates/infrastructure/src/auth.rs`: `APP_SECRET` key derivation, encryption of the stored SMTP password, HMAC signing, Argon2id passwords and session tokens.

### `crates/web`

The binary (`crates/web/src/main.rs`) and everything HTTP:

- `crates/web/src/startup.rs` reads the environment into `RuntimeSettings`; `crates/web/src/bootstrap.rs` wires every adapter into every use case and builds `AppState`. This is the only place where concrete infrastructure types meet use cases.
- `crates/web/src/routes/mod.rs` declares every route and its body limit. `crates/web/src/routes/access.rs` is the access-control middleware: sessions, OPDS Basic auth, the same-origin check on state-changing requests, and the list of routes that are public.
- `crates/web/src/components`: server-rendered Leptos components. Every page uses the shared shell and `SiteHeader`.
- `crates/web/src/routes/reader_content.rs` and `crates/web/src/routes/reader_frame.rs`: EPUB chapters are sanitized and served from an isolated, sandboxed frame with its own CSP, authorized by a short-lived signed grant. `crates/web/src/reader_limits` caps concurrent reader work per client.
- `crates/web/src/i18n.rs`: English and French strings.
- `crates/web/src/assets`: CSS, fonts and the theme script, embedded in the binary.
- `crates/web/tests`: integration tests that drive the real router against a file-backed database.

**Invariant:** every route is classified in `crates/web/src/routes/access.rs`; `cargo test -p web --test access_control` fails otherwise.

### `crates/islands`

Leptos islands built for `wasm32-unknown-unknown` by `scripts/build_islands.sh` and served from `/islands/`: live search, book modals, device picker, uploads, reader controls, theme and account menus. `crates/islands/src/bus.rs` lets islands signal each other; `crates/islands/src/rehydrate.rs` hydrates islands inside HTML fragments swapped in by live search.

**Invariant:** islands only call the server's HTTP endpoints. The server renders a working page without them.

## Cross-cutting concerns

- **Errors.** Domain and use-case errors are `DomainError`; `crates/web/src/error.rs` maps them to an HTTP status and a JSON body, and the middleware in `crates/web/src/routes/error_pages.rs` turns errors into HTML pages for browsers. Constructors fail fast instead of filling in defaults.
- **Security.** Content security policy and other headers on every response (`crates/web/src/routes/security_headers.rs`), CSRF protection by origin check, cookie flags from `COOKIE_SECURE` and `X-Forwarded-Proto` (`crates/web/src/security.rs`), request body limits per route, sign-in lockout per username. Reported vulnerabilities follow `SECURITY.md`.
- **Comments.** The code has no comments and no doc comments (`scripts/lint_no_comments.sh`): names and types carry the meaning, and this file, `README.md` and `CONTRIBUTING.md` carry the rest.
- **Testing.** Tests use the real path: a file-backed SQLite, the real local storage and HTTP requests through the router. Browser behaviour is checked by `scripts/islands_e2e.sh` and `scripts/eval_ui_harmony.sh` in headless Chrome, and the image by `scripts/smoke_compose.sh`.
- **Build and CI.** `ci/run.sh` runs every check inside the image from `ci/Dockerfile`, locally and in GitHub Actions (`.github/workflows`). The release image is built by `Dockerfile`.
