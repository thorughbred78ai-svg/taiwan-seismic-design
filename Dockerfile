# Multi-stage build: Rust builder -> slim runtime (non-root).
FROM rust:1-bookworm AS builder
WORKDIR /build
COPY . .
RUN cargo build --release --locked || cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --no-create-home app
COPY --from=builder /build/target/release/taiwan-seismic-design /usr/local/bin/taiwan-seismic-design
USER app
# Container-internal bind; publishing the port exposes the service on your
# network. This app has no login by default: do not expose it to the public
# internet without a reverse proxy / access control.
ENV BIND_ADDR=0.0.0.0:8898 PORT=8898 IDLE_TIMEOUT_SECS=0
EXPOSE 8898
HEALTHCHECK --interval=30s --timeout=5s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8898/ >/dev/null || exit 1
ENTRYPOINT ["/usr/local/bin/taiwan-seismic-design"]
