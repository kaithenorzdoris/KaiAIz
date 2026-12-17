# ==============================================================================
# Dockerfile — KaiAIz (Rust)
# Multi-stage: build release binary, rồi chạy trên image nhẹ
# ==============================================================================

# ---------- Build stage ----------
FROM rust:1.78-bookworm AS builder

WORKDIR /app

# Cài dependencies hệ thống cần thiết để compile các crate (sqlx, openssl, v.v.)
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

# Chỉ Copy file manifest trước để tận dụng layer cache của Docker
COPY kai-ai/Cargo.toml kai-ai/Cargo.lock ./
COPY kai-ai/crates ./crates

# Build release (mất thời gian lần đầu, lần sau cache layer này)
RUN cargo build --release --bin kai

# ---------- Runtime stage ----------
FROM debian:bookworm-slim

# Cài libssl runtime (cần cho sqlx / reqwest rustls, serenity)
RUN apt-get update && apt-get install -y \
    libssl3 \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Tạo user không phải root để chạy (an toàn hơn)
RUN useradd -m -s /bin/bash kai

WORKDIR /home/kai

# Copy binary từ stage build
COPY --from=builder /app/target/release/kai /home/kai/kai

# Thiết quyền chạy
RUN chown kai:kai /home/kai/kai && chmod +x /home/kai/kai

USER kai

# Render inject biến PORT tự động, ứng dụng đọc từ env PORT (mặc định 8080)
ENV PORT=8080
EXPOSE 8080

# Lệnh khởi động: binary sẽ đọc .env nếu có, hoặc các ENV vars từ Render
CMD ["./kai"]