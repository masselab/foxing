FROM docker:29.10.0-cli AS docker-cli
FROM node:26.14.0-trixie-slim AS node

FROM debian:trixie-20261123-slim

ARG RUST_TOOLCHAIN
ARG WASM_BINDGEN_VERSION

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates curl git build-essential pkg-config \
        python3 python-is-python3 chromium fonts-dejavu-core \
        zip unzip openssl jq xz-utils \
    && rm -rf /var/lib/apt/lists/*

COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=docker-cli /usr/local/libexec/docker/cli-plugins/ /usr/local/libexec/docker/cli-plugins/
COPY --from=node /usr/local/bin/node /usr/local/bin/node

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal \
        --default-toolchain "$RUST_TOOLCHAIN" \
        --component clippy,rustfmt,rust-analyzer \
        --target wasm32-unknown-unknown \
    && chmod -R a+w "$RUSTUP_HOME" "$CARGO_HOME"

RUN cargo install --locked cargo-audit --version 0.22.2 \
    && rm -rf "$CARGO_HOME/registry" "$CARGO_HOME/git"

RUN curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WASM_BINDGEN_VERSION}/wasm-bindgen-${WASM_BINDGEN_VERSION}-$(uname -m)-unknown-linux-musl.tar.gz" \
        | tar -xz --strip-components=1 -C /usr/local/bin \
            "wasm-bindgen-${WASM_BINDGEN_VERSION}-$(uname -m)-unknown-linux-musl/wasm-bindgen" \
    && wasm-bindgen --version

ENV ISLANDS_E2E_CHROME=/usr/bin/chromium \
    UI_CHECK_CHROME=/usr/bin/chromium \
    CHROME_EXTRA_ARGS="--no-sandbox --disable-dev-shm-usage"
