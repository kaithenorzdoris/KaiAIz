# KaiAI V7 (Rust)

KaiAI là bot Discord + trợ lý AI + dashboard web viết hoàn toàn bằng Rust: một binary `kai` chạy
Discord Gateway, scheduler nền, SQLite (WAL) và web Axum.
Python chỉ còn dưới dạng công cụ một lần `kai-ai/tools/migrate_from_python/migrate.py` để nhập dữ liệu cũ.

## Chạy nhanh

```bat
copy kai-ai\.env.example kai-ai\.env
rem điền DISCORD_TOKEN và BOT_OWNER_ID trong kai-ai\.env
cd kai-ai
cargo run --release --bin kai
```

Linux/macOS/Docker: `cd kai-ai && ./run.sh` hoặc `docker compose up -d --build`.
Database nằm ở `data/kai.sqlite3`; migration chạy tự động khi khởi động.

## Có gì bên trong
- **153 lệnh** (prefix và slash): kinh tế, game, công ty/chứng khoán, nghề nghiệp, đời sống, AI, moderation, tiện ích.
  Danh sách đầy đủ, tự sinh từ mã nguồn: [docs/COMMANDS.md](docs/COMMANDS.md).
- **Scheduler nền bền vững**: nhắc nhở (`remind`), kết thúc giveaway có thông báo thật, dọn dữ liệu hết hạn,
  sao lưu hằng ngày; sống qua restart.
- **`reset` tài khoản** có nút xác nhận, đếm ngược `<t:…:R>`, hiệu ứng số đếm về 0 và cooldown tăng theo số lần reset.
- **Sao lưu/khôi phục** an toàn: `!backup`, `!restore <file> <mã xác nhận>` (áp dụng khi khởi động lại).
- **Web dashboard**: security headers, giới hạn tốc độ theo IP, OAuth Discord, `/healthz`, `/readyz`, `/metrics`.

## Kiểm tra chất lượng
```bat
cd kai-ai
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Tài liệu
[COMMANDS](docs/COMMANDS.md) · [DEPLOYMENT](docs/DEPLOYMENT.md) · [OPERATIONS](docs/OPERATIONS.md) ·
[SECURITY](docs/SECURITY.md) · [RESET_MATRIX](docs/RESET_MATRIX.md) · [PARITY](docs/PARITY.md) ·
[CUTOVER](docs/CUTOVER.md) · [DECISIONS](docs/DECISIONS.md) · [REMOVED](docs/REMOVED.md) ·
[CHANGELOG](docs/CHANGELOG.md) · [FINAL_REPORT](docs/FINAL_REPORT.md)
