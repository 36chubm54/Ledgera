# Ledgera relay image. Build from the Rust workspace root:
#   docker build -f relay/Dockerfile -t ledgera-relay rust/ledgera_engine   (from the repository root)
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p ledgera_relay \
    && cp target/release/ledgera-relay /ledgera-relay

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /data relay \
    && mkdir -p /data && chown relay /data
COPY --from=build /ledgera-relay /usr/local/bin/ledgera-relay
USER relay
VOLUME /data
ENV LEDGERA_RELAY_BIND=0.0.0.0:8787 \
    LEDGERA_RELAY_DB=/data/relay.db \
    RUST_LOG=info
EXPOSE 8787
HEALTHCHECK --interval=1m --timeout=5s CMD ["/usr/local/bin/ledgera-relay", "--health"]
ENTRYPOINT ["/usr/local/bin/ledgera-relay"]
