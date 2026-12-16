# KaiAI Rust

KaiAI đang là runtime Rust cho Discord Gateway, SQLite và Axum web dashboard.
Python đã được loại khỏi entrypoint production; công cụ
`tools/migrate_from_python/migrate.py` chỉ dùng một lần để nhập dữ liệu legacy.

## Chạy nhanh

```bat
copy kai-ai\.env.example .env
cargo run --manifest-path kai-ai\Cargo.toml --bin kai-discord
```

Hoặc build release:

```bat
cargo build --manifest-path kai-ai\Cargo.toml --release
kai-ai\target\release\kai.exe
```

Database mặc định: `data/kai.sqlite3`.
Xem `.env.example` để cấu hình token, AI, web và sync slash command.

## Kiểm tra

```bat
cd kai-ai
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Tài liệu: [docs/COMMANDS.md](docs/COMMANDS.md),
[docs/CUTOVER.md](docs/CUTOVER.md),
[docs/DEPLOYMENT.md](docs/DEPLOYMENT.md),
[docs/OPERATIONS.md](docs/OPERATIONS.md),
[docs/PARITY.md](docs/PARITY.md),
[docs/SECURITY.md](docs/SECURITY.md),
[docs/FINAL_REPORT.md](docs/FINAL_REPORT.md).
