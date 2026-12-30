# Build context is the repository root:
#   docker build -f deploy/Dockerfile.workflow .
FROM rust:1-slim-trixie AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
RUN cargo build --release -p strata-workflow

FROM debian:trixie-slim
RUN useradd --system --uid 10001 strata
COPY --from=builder /app/target/release/strata-workflow /usr/local/bin/strata-workflow
USER strata
EXPOSE 8081
HEALTHCHECK --interval=10s --timeout=3s --start-period=10s \
    CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8081 && printf 'GET /healthz HTTP/1.0\\r\\n\\r\\n' >&3 && head -n 1 <&3 | grep -q ' 200 '"]
ENTRYPOINT ["strata-workflow"]
