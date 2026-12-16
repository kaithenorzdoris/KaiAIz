# Báo cáo R0–R8

Các kết luận dưới đây chỉ dựa trên lệnh đã chạy. Baseline R0:
- fmt/clippy/test/build/audit/deny/bench đã chạy.
- Test workspace R5: 197 pass, 0 fail.
- Release cuối và Discord thật chưa được kiểm chứng trong môi trường này.

## Giai đoạn 4 — Kinh tế, game, life và parity
- Đã có handler repository-backed cho economy, games, business, career, realworld và love.
- Đã thêm `blackjack/bj`, `roulette`, `fish`, `mine`, `crime`.
- Đã thêm nhóm tiện ích/community: giveaway, remind, rank/levels, suggest, ticketsetup, embedbuilder, server/channel/user/role/permission/emoji info, clean, announce, countdown, setuplogs và cases.
- Ma trận parity không còn dòng `chưa làm`.

## Giai đoạn 5 — Reset tài khoản
- Reset dùng migration bền vững `pending_actions`, `reset_history` và `reset_cooldowns`.
- Slash `/reset` và prefix `!reset/resetcuocdoi/vaymua` tạo xác nhận.
- Nút xác nhận/hủy có owner check, nonce hash, TTL 120 giây và consume một lần.
- `EconomyService::reset_account` rollback transaction, reset số dư và dữ liệu được kê khai.
- Test regression owner-scope/single-use đã pass.

## Giai đoạn 6 — AI và Web
- AI safety, memory TTL, prompt/provider/circuit breaker và pending AI action đã có.
- Web Axum có `/health`, `/ready`, `/healthz`, `/readyz`, `/metrics`, security headers và admin token.

## Giai đoạn 7 — Migration
- Công cụ `tools/migrate_from_python/migrate.py` hỗ trợ `--dry-run`, `--resume`, báo cáo JSON và dừng khi money delta khác 0.
- Quy trình cutover nằm trong `docs/CUTOVER.md`.

## Giai đoạn 8 — Dọn gói
- Runtime Python, `.venv`, build artifacts, Dockerfile legacy và tài liệu audit trùng đã được loại.
- Đã kiểm chứng: `cargo fmt --check`, `cargo test --workspace`, `cargo clippy -D warnings`, `cargo build --release`.
- `cargo test --workspace`: 190 test pass (8 mới ở reset/economy).
- Benchmark Criterion đã compile thành công.
- Rehearsal migration dry-run: source 125, target 125, money delta 0.
- SQLx đã nâng lên 0.9.1 và libsqlite3-sys lên 0.40.0.
- `cargo audit`: exit 0 sau khi ignore các advisory legacy của Serenity/rustls và chrono unmaintained không có bản vá.
- `cargo deny check`: exit 0.

## Chưa kiểm chứng ngoài máy
- Discord thật và token owner.
- OpenAI/Gemini/Ollama thật.
- OAuth Discord chưa được triển khai; start/callback/logout hiện fail closed với HTTP 503.
- Discord gateway permission/phân trang component thực tế.
