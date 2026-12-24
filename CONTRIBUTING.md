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

- `mise run lint` checks that every `##` section of `README.md` is on the site (inside an `<!-- ANCHOR -->` a page includes) and that the README names every environment variable the server, the image or a plugin reads.
- Use full GitHub URLs for links to files that are not documentation pages (such as `LICENSE`).
- Preview locally with `mdbook serve docs` (mdBook 0.5).

## Code rules

- **No comments** in Rust or SQL. Names and types carry the meaning.
- **Fail fast**: constructors return `Result` and refuse empty or invalid values. No silent fallbacks such as "Unknown Author": details read from a book file that are missing or invalid are left out and reported (`UsableDetails`, `fields_to_check`), never invented, and do not refuse the book.
- **One shared page chrome**: the header comes from the `SiteHeader` component only.
- **Design tokens**: CSS spacing uses `--space-1` to `--space-8`; colours and font sizes use the tokens of the theme blocks in `app.css`, the only place for hex values.
- **Tests on the real path**: file-backed SQLite, the real local storage and HTTP requests through the app. A fix comes with a test that fails without it. Web tests are modules of `crates/web/tests/integration`; only a test that measures the whole process or its timing gets its own `[[test]]` in `crates/web/Cargo.toml` (`cargo shear` refuses a file that no target builds).
- **Texts in French and English**: server-rendered texts live in `crates/web/locales/{fr,en}/foxing.ftl` ([Fluent](https://projectfluent.org)); add the message to both files and its id to `texts!` in `crates/web/src/i18n.rs` (or a method calling `text_with` when it takes arguments). Islands keep their texts in Rust with `Lang::pick`, so the WASM bundle carries no Fluent runtime. Pick whole sentences, not fragments joined with `format!`, since word order and quotes (« » or “ ”) differ. Show dates with `Language::date` or `Language::date_time` (written out per language, never `%d/%m/%Y`), and numbers with the decimal comma and units (Mo, Ko) in French.
- **Routes**: classify every new route in `crates/web/src/routes/access.rs`; the `access_control` test fails on a route that answers without a session and is not explicitly public.
- UI changes must work from 320 px to 1280 px in the dark, light and black themes, with 44 px touch targets and WCAG AA contrast.

## Quality gates

The tasks live in `mise.toml`, and CI runs the same ones:

```sh
mise run lint     # rustfmt, no comments (ast-grep), cargo-shear, page chrome, Stylelint, docs, clippy
mise run test     # cargo test
mise run analyze  # rust-analyzer diagnostics
mise run browser  # WASM clippy, islands and keyboard checks, UI check from 320 to 1280 px
mise run check    # all four
mise run smoke    # builds the image, uploads and downloads an EPUB, compares SHA-256
```

They need `python3`, `openssl`, `curl`, `zip`, and Chrome or Chromium (installed Google Chrome by default, `E2E_CHROME` points to another binary, `CHROME_EXTRA_ARGS` adds flags such as `--no-sandbox`). A few memory tests read `/proc/self/status`, so they need Linux. Tool versions live in `rust-toolchain.toml` (installed by `rustup`) and `mise.toml` (`mise install`); the `wasm-bindgen` CLI must match the version in `Cargo.lock`.

CI runs on GitHub-hosted runners with standard actions (`.github/actions/setup`: rustup, [mise-action](https://github.com/jdx/mise-action), [rust-cache](https://github.com/Swatinem/rust-cache)); [paths-filter](https://github.com/dorny/paths-filter) picks the jobs a change needs. Pushes to `main` save the cargo cache, pull requests only restore it. Pull requests from forks run the same checks, with a read-only token.

## Commits and pull requests

- Commit messages: `type(scope): description`, for example `fix(reader): keep the chapter counter in step`.
- One logical change per commit; keep pull requests focused.
- Describe what you verified in the pull request.

## Releases (maintainers)

Changes are listed under `## Unreleased` in `CHANGELOG.md`. To release, open a pull request that sets `version` under `[workspace.package]` in `Cargo.toml` (and `Cargo.lock`) and renames that section to `## X.Y.Z — YYYY-MM-DD`; `mise run lint` refuses a version without its section. Merging it is the release, there is no tag to push.

Every push to `main` (except documentation-only changes) runs the **Release image** workflow, which builds `linux/amd64` and `linux/arm64` and publishes `ghcr.io/masselab/foxing:edge` and `sha-<commit>`. When the version in `Cargo.toml` has no GitHub Release yet, the same run also waits for CI and the dependency audit to pass, publishes the version's image tags, then creates the `vX.Y.Z` tag and the GitHub Release, whose notes are the `CHANGELOG.md` section. `X.Y.Z` publishes `X.Y.Z`, `X.Y` and `latest` (and `X` from `1.0.0` on); a pre-release such as `0.5.0-rc.1` publishes only `0.5.0-rc.1` and leaves `latest` alone. If a release run fails, run it again or fix `main`: the next push or a manual run on `main` picks up the unreleased version. The image tags are listed in the README under *Image tags*.
