# syntax=docker/dockerfile:1

FROM rust:1.98.0-bookworm AS builder

WORKDIR /workspace
# The builder already pins Rust. The workspace override also installs
# developer-only rustfmt and clippy components during an image build.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps/desktop/src-tauri ./apps/desktop/src-tauri
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/workspace/target \
    cargo build --locked --release -p server --bin clumsies-server \
    && cp /workspace/target/release/clumsies-server /tmp/clumsies-server

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 10001 clumsies

COPY --from=builder /tmp/clumsies-server /usr/local/bin/clumsies-server

USER clumsies
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/clumsies-server"]
