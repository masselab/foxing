# Contributing to Foxing

Thanks for your interest. Bug reports, fixes and small focused features are welcome. For a larger change, open an issue first so we can agree on the approach.

By contributing, you agree that your contribution is licensed under the [Apache License 2.0](https://github.com/masselab/foxing/blob/main/LICENSE), like the rest of the project.

## Development setup

Requires the Rust toolchain pinned in `rust-toolchain.toml` (rustup installs it, with the `wasm32-unknown-unknown` target). Run the server from the repository root:

```sh
APP_SECRET=$(openssl rand -hex 32) ADMIN_USERNAME=admin ADMIN_PASSWORD=changeme cargo run -p web
```

The interactive parts of the pages are Leptos islands in `crates/islands`, compiled to WebAssembly. See [Interactive islands](https://github.com/masselab/foxing#interactive-islands-webassembly) in the README to build them.

## Architecture

The workspace follows a hexagonal layout:

- `crates/domain`: entities, value types, repository traits and errors. No I/O.
- `crates/application`: use cases. Depends only on `domain` traits.
- `crates/infrastructure`: SQLite (sqlx), file storage, parsers, SMTP, plugins. Implements the `domain` traits.
- `crates/web`: Axum routes and server-rendered Leptos pages.
- `crates/islands`: the WebAssembly islands.

## Documentation

The documentation site (<https://masselab.github.io/foxing/>) is an [mdBook](https://rust-lang.github.io/mdBook/) in `docs/`. Its pages include sections of `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md` and `SECURITY.md` instead of copying them, so edit those files as usual: the site is rebuilt and deployed by `.github/workflows/pages.yml` on every push to `main` that touches them.

- A new `##` section in `README.md` must be wrapped in `<!-- ANCHOR: name -->` / `<!-- ANCHOR_END: name -->` and included by a page in `docs/src` (or added to an existing anchor). `./scripts/lint_docs.sh` fails otherwise, and the workflow runs it on pull requests.
- Use full GitHub URLs for links to files that are not documentation pages (such as `LICENSE`).
- Every environment variable the server reads, the image or `compose.yaml` sets, or a plugin receives must appear in the README (the **Configuration** tables, or **Writing a plugin**). `./scripts/lint_docs.sh` reads the code, `Dockerfile`, `compose.yaml` and `.env.example` and fails on a variable the README does not name.
- Preview locally with `mdbook serve docs` (mdBook 0.5).

## Code rules

- **No comments** in Rust or SQL (`//`, `/* */`, `///`). Names and types carry the meaning; `./scripts/lint_no_comments.sh` enforces it.
- **Fail fast**: constructors return `Result` and refuse empty or invalid values. No silent fallbacks such as "Unknown Author".
- **One shared page chrome**: the header comes from the `SiteHeader` component only (`./scripts/lint_ui_structure.sh`).
- **Spacing scale**: CSS `padding`, `margin` and `gap` use `--space-1` to `--space-8` (`./scripts/lint_css.sh`).
- **Design tokens**: colours and font sizes in `app.css` come from the tokens in its theme blocks (`--paper`, `--ink`, `--muted`, `--rule`, `--teal`, the status tokens, `--font-size-xs` to `--font-size-3xl`); hex values live only in those blocks. [Stylelint](https://stylelint.io) checks it (`./scripts/lint_css.sh`, config in `.stylelintrc.json`).
- **Tests on the real path**: file-backed SQLite, the real local storage and HTTP requests through the app. A fix comes with a test that fails without it.
- **Texts in French and English**: server-rendered texts live in `crates/web/locales/fr/foxing.ftl` and `crates/web/locales/en/foxing.ftl` ([Fluent](https://projectfluent.org) syntax). Add the message to both files and its id to `texts!` in `crates/web/src/i18n.rs` (or a method calling `text_with` when it takes arguments); `translation_files_tests` checks that both files hold the same messages. Islands keep their texts in Rust with `Lang::pick`, so the WASM bundle carries no Fluent runtime.
- UI changes must work from 320 px to 1280 px in the dark, light and black themes, with 44 px touch targets and WCAG AA contrast.

## Quality gates

CI runs all of these on every push and pull request from a branch of this repository:

```sh
cargo fmt --all --check
./scripts/lint_no_comments.sh
./scripts/lint_ui_structure.sh
./scripts/lint_css.sh
./scripts/lint_docs.sh
actionlint                   # workflow files, with shellcheck on their run scripts
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
rust-analyzer diagnostics .
./scripts/build_islands.sh --clippy
./scripts/islands_e2e.sh
./scripts/eval_ui_harmony.sh # 320 to 1280 px, three themes: overflow, touch targets, contrast, shared header
./scripts/smoke_compose.sh   # builds the image, uploads and downloads an EPUB, compares SHA-256
```

The `access_control` test (`crates/web/tests/access_control.rs`, run by `cargo test --workspace`) fails when a route answers without a session and is not explicitly public: classify every new route in `crates/web/src/routes/access.rs`.

The scripts need `python3`, `openssl`, `curl`, `zip`, Node 22 with npm and Chrome or Chromium. `UI_CHECK_CHROME` and `ISLANDS_E2E_CHROME` point to the browser binary, `CHROME_EXTRA_ARGS` adds flags (for example `--no-sandbox` inside a container), and `CARGO_TARGET_DIR` is honoured. A few memory tests read `/proc/self/status`, so they need Linux.

Tool versions live in two files, read the same way locally and in CI: `rust-toolchain.toml` (Rust, its components and the WASM target, installed by `rustup`) and `mise.toml` (Node and the `wasm-bindgen` CLI, which must match the `wasm-bindgen` version in `Cargo.lock`; `mise install` installs them). The smoke test uses its own Compose project (`foxing-smoke`), a temporary env file and port `SMOKE_PORT` (default 3900), and removes its volumes when done. With `SMOKE_PREBUILT_IMAGE=1` it starts the image named by `FOXING_IMAGE` instead of building one: CI builds that image beforehand with Buildx, reading the layer cache that the release workflow writes from `main`, so the Rust dependencies are not recompiled when `Cargo.lock` has not changed.

The workflows run directly on GitHub-hosted runners (`ubuntu-24.04`, and `ubuntu-24.04-arm` for the arm64 release image), with standard actions: the `setup` action in `.github/actions` runs `rustup toolchain install`, [jdx/mise-action](https://github.com/jdx/mise-action) and [Swatinem/rust-cache](https://github.com/Swatinem/rust-cache); [dorny/paths-filter](https://github.com/dorny/paths-filter) decides which jobs a change needs; the browser checks use the runner's Google Chrome; [actions-rust-lang/audit](https://github.com/actions-rust-lang/audit) runs the daily dependency audit and opens an issue per advisory. Pull requests only restore the cargo cache; pushes to `main` save it, and run the build and test jobs again when no cache exists yet for the current lock files and toolchain.

## Commits and pull requests

- Commit messages: `type(scope): description`, for example `fix(reader): keep the chapter counter in step`.
- One logical change per commit; keep pull requests focused.
- Describe what you verified in the pull request.

## Releases (maintainers)

Every push to `main` (except documentation-only changes) runs the **Release image** workflow, which builds `linux/amd64` and `linux/arm64` and publishes `ghcr.io/masselab/foxing:edge` and `sha-<commit>`. Pushing a `v*` tag runs the dependency audit, then publishes the release: `vX.Y.Z` publishes `X.Y.Z`, `X.Y` and `latest` (and `X` from `1.0.0` on); a pre-release tag such as `v0.4.0-rc.1` publishes only `0.4.0-rc.1` and leaves `latest` alone. Running the workflow by hand on `main` publishes `edge` and `sha-<commit>`. The tags are listed in the README under *Image tags*. Add the release notes to `CHANGELOG.md` before tagging.
