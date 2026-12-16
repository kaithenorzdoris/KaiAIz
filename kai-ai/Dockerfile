FROM rust:1-bookworm AS builder
WORKDIR /app
COPY . .
RUN cargo build --release --bin kai

FROM debian:bookworm-slim
RUN useradd --home-dir /app --create-home kai && apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/kai /app/kai
RUN mkdir -p /app/data && chown -R kai:kai /app
USER kai
VOLUME ["/app/data"]
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s CMD test -r /app/data/kai.sqlite3
ENTRYPOINT ["/app/kai"]
