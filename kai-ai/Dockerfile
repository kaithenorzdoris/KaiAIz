# ==============================================================================
# Dockerfile — KaiAIz (Rust) cho Render
# Multi-stage: build release binary, chạy trên image nhẹ
# ==============================================================================

# ---------- Build stage ----------
FROM rust:1.94-bookworm AS builder

WORKDIR /app

# Cài dependencies hệ thống để compile các crate (sqlx, openssl, serenity...)
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

# Copy manifest trước để tận dụng Docker layer cache
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations

# Build binary release (lần đầu chậm, lần sau dùng cache)
RUN cargo build --release --bin kai

# ---------- Runtime stage ----------
FROM debian:bookworm-slim

# Thư viện runtime cần thiết
RUN apt-get update && apt-get install -y \
    libssl3 \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Tạo user không phải root
RUN useradd -m -s /bin/bash kai

WORKDIR /home/kai

# Copy binary từ build stage
COPY --from=builder /app/target/release/kai /home/kai/kai

RUN chown kai:kai /home/kai/kai && chmod +x /home/kai/kai

USER kai

# Render tự inject PORT, ứng dụng đọc từ env PORT (mặc định 8080)
ENV PORT=8080
EXPOSE 8080

CMD ["./kai"]
