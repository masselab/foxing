FROM debian:bookworm-slim AS wasm-bindgen

ARG WASM_BINDGEN_VERSION=0.2.127
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && release="wasm-bindgen-${WASM_BINDGEN_VERSION}-$(uname -m)-unknown-linux-musl" \
    && curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WASM_BINDGEN_VERSION}/${release}.tar.gz" \
        | tar -xz --strip-components=1 -C /usr/local/bin "${release}/wasm-bindgen" \
    && wasm-bindgen --version

FROM rust:1.98.1-slim-bookworm AS islands

WORKDIR /app

COPY --from=wasm-bindgen /usr/local/bin/wasm-bindgen /usr/local/bin/wasm-bindgen

COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/domain/Cargo.toml crates/domain/Cargo.toml
COPY crates/application/Cargo.toml crates/application/Cargo.toml
COPY crates/infrastructure/Cargo.toml crates/infrastructure/Cargo.toml
COPY crates/islands/Cargo.toml crates/islands/Cargo.toml
COPY crates/web/Cargo.toml crates/web/Cargo.toml

ENV CARGO_TARGET_DIR=/app/target/islands

RUN for crate in domain application infrastructure islands web; do \
        mkdir -p "crates/${crate}/src" && touch "crates/${crate}/src/lib.rs"; \
    done \
    && echo 'fn main() {}' > crates/web/src/main.rs \
    && cargo fetch --locked \
    && cargo build --release --locked -p islands --target wasm32-unknown-unknown --features hydrate \
    && rm -rf crates/*/src \
    && rm -rf target/islands/wasm32-unknown-unknown/release/.fingerprint/islands-* \
              target/islands/wasm32-unknown-unknown/release/deps/islands-* \
              target/islands/wasm32-unknown-unknown/release/deps/libislands-* \
              target/islands/wasm32-unknown-unknown/release/islands.wasm

COPY crates ./crates
COPY scripts/build_islands.sh scripts/build_islands.sh

RUN find crates -type f -exec touch {} + \
    && scripts/build_islands.sh /islands-out

FROM rust:1.98.1-slim-bookworm AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/domain/Cargo.toml crates/domain/Cargo.toml
COPY crates/application/Cargo.toml crates/application/Cargo.toml
COPY crates/infrastructure/Cargo.toml crates/infrastructure/Cargo.toml
COPY crates/islands/Cargo.toml crates/islands/Cargo.toml
COPY crates/web/Cargo.toml crates/web/Cargo.toml

RUN for crate in domain application infrastructure islands web; do \
        mkdir -p "crates/${crate}/src" && touch "crates/${crate}/src/lib.rs"; \
    done \
    && echo 'fn main() {}' > crates/web/src/main.rs \
    && cargo fetch --locked \
    && cargo build --release --locked -p web \
    && rm -rf crates/*/src \
    && rm -rf target/release/.fingerprint/domain-* \
              target/release/.fingerprint/application-* \
              target/release/.fingerprint/infrastructure-* \
              target/release/.fingerprint/islands-* \
              target/release/.fingerprint/web-* \
              target/release/deps/libdomain-* \
              target/release/deps/libapplication-* \
              target/release/deps/libinfrastructure-* \
              target/release/deps/libislands-* \
              target/release/deps/libweb-* \
              target/release/deps/web-* \
              target/release/web

COPY migrations ./migrations
COPY crates ./crates

RUN find crates migrations -type f -exec touch {} + \
    && cargo build --release --locked -p web \
    && strip target/release/web

FROM debian:bookworm-slim AS runtime

LABEL org.opencontainers.image.licenses="Apache-2.0" \
      org.opencontainers.image.source="https://github.com/masselab/foxing"

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl zip unzip bash \
    && rm -rf /var/lib/apt/lists/*

RUN groupadd --system --gid 10001 foxing \
    && useradd --system --uid 10001 --gid foxing --home-dir /data --shell /usr/sbin/nologin foxing \
    && mkdir -p /data/library /data/plugins /import /opt/foxing \
    && chown -R foxing:foxing /data

COPY --from=builder /app/target/release/web /usr/local/bin/foxing
COPY --from=islands /islands-out /opt/foxing/islands
COPY LICENSE NOTICE /usr/share/doc/foxing/
COPY --chown=root:root plugins /opt/foxing/plugins-default
RUN chmod -R a+rX /opt/foxing/plugins-default \
    && find /opt/foxing/plugins-default -name '*.sh' -exec chmod a+x {} +

ENV DATABASE_URL="sqlite:///data/library.db?mode=rwc" \
    LIBRARY_PATH="/data/library" \
    PLUGINS_PATH="/data/plugins" \
    ISLANDS_PATH="/opt/foxing/islands" \
    PORT="3000" \
    ALLOW_PLUGIN_UPLOAD="false" \
    IMPORT_ROOT="/import" \
    COOKIE_SECURE="false" \
    RUST_LOG="info"

USER foxing:foxing
WORKDIR /data
VOLUME ["/data"]
EXPOSE 3000
STOPSIGNAL SIGTERM

HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT}/healthz" > /dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/foxing"]
