FROM rust:1.98.1-slim-bookworm AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/domain/Cargo.toml crates/domain/Cargo.toml
COPY crates/application/Cargo.toml crates/application/Cargo.toml
COPY crates/infrastructure/Cargo.toml crates/infrastructure/Cargo.toml
COPY crates/web/Cargo.toml crates/web/Cargo.toml

RUN for crate in domain application infrastructure web; do \
        mkdir -p "crates/${crate}/src" && touch "crates/${crate}/src/lib.rs"; \
    done \
    && echo 'fn main() {}' > crates/web/src/main.rs \
    && cargo fetch --locked \
    && cargo build --release --locked -p web \
    && rm -rf crates/*/src \
    && rm -rf target/release/.fingerprint/domain-* \
              target/release/.fingerprint/application-* \
              target/release/.fingerprint/infrastructure-* \
              target/release/.fingerprint/web-* \
              target/release/deps/libdomain-* \
              target/release/deps/libapplication-* \
              target/release/deps/libinfrastructure-* \
              target/release/deps/libweb-* \
              target/release/deps/web-* \
              target/release/web

COPY migrations ./migrations
COPY crates ./crates

RUN find crates migrations -type f -exec touch {} + \
    && cargo build --release --locked -p web \
    && strip target/release/web

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl zip unzip bash \
    && rm -rf /var/lib/apt/lists/*

RUN groupadd --system --gid 10001 calibre \
    && useradd --system --uid 10001 --gid calibre --home-dir /data --shell /usr/sbin/nologin calibre \
    && mkdir -p /data/library /data/plugins /import /opt/calibre \
    && chown -R calibre:calibre /data

COPY --from=builder /app/target/release/web /usr/local/bin/calibre-web
COPY --chown=root:root plugins /opt/calibre/plugins-default
RUN chmod -R a+rX /opt/calibre/plugins-default \
    && find /opt/calibre/plugins-default -name '*.sh' -exec chmod a+x {} +

ENV DATABASE_URL="sqlite:///data/library.db?mode=rwc" \
    LIBRARY_PATH="/data/library" \
    PLUGINS_PATH="/data/plugins" \
    PORT="3000" \
    ALLOW_PLUGIN_UPLOAD="false" \
    IMPORT_ROOT="/import" \
    COOKIE_SECURE="false" \
    RUST_LOG="info"

USER calibre:calibre
WORKDIR /data
VOLUME ["/data"]
EXPOSE 3000
STOPSIGNAL SIGTERM

HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT}/healthz" > /dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/calibre-web"]
