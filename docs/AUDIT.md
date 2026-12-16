# Báo cáo Kiểm toán Hệ thống (`AUDIT.md`) — Giai đoạn 1

**Ngày kiểm toán:** 2026-12-15  
**Phạm vi:** Toàn bộ runtime Python (`main.py`, `keep_alive.py`, `cogs/`, `kai_core/`) và workspace Rust (`kai-ai/crates/`).

---

## 1. Phát hiện Kiến trúc (A1–A9) với Bằng chứng `file:line`

| ID | Phát hiện thực tế trong code | Bằng chứng (`file:line`) | Mức độ |
| --- | --- | --- | --- |
| **A1** | Hai runtime & hai DB tách biệt: Python dùng `economy.db` / nhiều DB con; Rust dùng `data/kai.sqlite3`, chưa có công cụ migrate. | `kai-discord/src/lib.rs:94`, `MIGRATION_AUDIT.md:58-62` | Critical |
| **A2** | Rust đã có `timestamp`, `afk`, `embed`, `cases`, `profile`, nhưng **thiếu**: `reset`, `blackjack`, `giveaway`, `ticketsetup`, `remind`, `rank`/`levels`, `suggest`, `backupkai`, `embedbuilder`, `serverinfo`, `userinfo`, `avatar`, `roleinfo`, `channelinfo`, `perms`, `emojiinfo`, `clean`, `announce`, `countdown`, `dilam`, `sync`, `shutdown`. | `kai-discord/src/lib.rs:1143-4896`, `cogs/kai_premium.py:741-1234`, `cogs/utility_pro.py:259-426` | High |
| **A3** | Rust chưa có crate `kai-scheduler`; lịch AI và chu kỳ lãi/công ty chưa chạy nền độc lập. | `kai-ai/Cargo.toml:3-12` (chỉ có 8 crates) | High |
| **A4** | Phiên bản không đồng bộ: `VERSION` ghi `7.0.0`, `kai-ai/Cargo.toml` ghi `0.1.0`, `README.md` còn nhắc `v6.2.0`. | `VERSION:1`, `kai-ai/Cargo.toml:17` | Low |
| **A5** | Nhiều file rác/tài liệu audit trùng lặp (sẽ dọn ở GĐ8). | `uv.lock`, `out_price.txt`, `CODEBASE_AUDIT.md`, v.v. | Low |
| **A6** | Lệnh trùng tên trong Python & Rust: `announce` xuất hiện 2 lần trong `utility_pro.py` (slash + prefix); `setup` (`logs.py:98`) xung đột ngữ nghĩa với `setup-logs` (`logs_center.py:192`); `daily`/`work`/`top` dùng chung tên ở cả `games` (`lib.rs:1286,1309,1526`) và `love` subcommand (`lib.rs:3358,3371,3439`). | `utility_pro.py:303,311`, `logs.py:98`, `logs_center.py:192`, `kai-discord/src/lib.rs:1286,3358` | Medium |
| **A7** | Chuỗi tiếng Việt lẫn lộn có dấu / không dấu (đặc biệt `!reset` dùng không dấu). | `cogs/games.py:1691-1740` | Low |
| **A8** | Toàn bộ `.unwrap()` trong Rust đều nằm trong `#[cfg(test)]` (ví dụ `kai-discord/src/lib.rs` có `#[cfg(test)]` từ dòng `6086`). Trong production code chỉ có **5** `.expect(...)` hợp lệ cho static regex & default circuit-breaker. | `kai-discord/src/lib.rs:6086`, `kai-security/src/lib.rs:15,24,34`, `kai-ai/src/provider.rs:219`, `kai-ai/src/gemini_provider.rs:68` | Info (Tốt) |
| **A9** | Còn `f64` khi tính lãi tiết kiệm trong Rust (`realworld.rs:428`), vi phạm quy tắc số nguyên `i64` cho tiền tệ. | `kai-database/src/realworld.rs:428` | High |

---

## 2. Kiểm tra Lỗ hổng Bảo mật & Lỗi Kinh tế (`SEC-01..07`, `R1..R5`)

| ID | Trạng thái trong Rust hiện tại | Bằng chứng (`file:line`) | Cần làm |
| --- | --- | --- | --- |
| **SEC-01** | `kai-economy` (`EconomyCoordinator`) vẫn là mock in-memory (`sender_balance = 1_000_000`) và **chưa được gọi** từ `kai-discord`. | `kai-economy/src/lib.rs:91,136-137` | Nối `EconomyService` thật vào SQLite (`BEGIN IMMEDIATE`) & dùng duy nhất trong `kai-discord` (GĐ2) |
| **SEC-02** | `repositories.rs` đã thêm `transfer_balance_idempotent()` và `idempotency_key`, nhưng `kai-discord` chưa truyền `idempotency_key` từ mọi lệnh tiền tệ. | `kai-database/src/repositories.rs:180-285` | Ép buộc qua `EconomyService` + CI test cấm `UPDATE users SET balance` ngoài `kai-economy`/`kai-database` (GĐ2) |
| **SEC-03** | Đã vá ở `kai-web` (`evaluate_prompt` + rate limit + body limit). | `kai-web/src/lib.rs:210-255` | Nối thêm AI router thật cho `/api/guide` (GĐ6) |
| **SEC-04** | `kai-web` chưa có Discord OAuth2 cho trang quản trị guild; hiện chỉ có `/api/admin/metrics` dùng `X-Admin-Token`. | `kai-web/src/lib.rs:257-302` | Bổ sung OAuth2 + lọc theo quyền server (GĐ6) |
| **SEC-05** | Đã có `CSP`, `X-Frame-Options: DENY`, `nosniff`, `Referrer-Policy`, `Permissions-Policy`. | `kai-web/src/security.rs:10-50` | Bỏ `'unsafe-inline'` khỏi `script-src` (GĐ6) |
| **SEC-06** | `kai-database/src/ai_memory.rs` đã có TTL 30 phút & `purge`. | `kai-database/src/ai_memory.rs` | Thêm `!quentoi` / `/forgetme` alias và kiểm tra tự động dọn qua `kai-scheduler` (GĐ3, GĐ6) |
| **SEC-07** | `kai-config` redact keys trong `Debug`; `kai-security` redact secrets. | `kai-config/src/lib.rs:68-108`, `kai-security/src/lib.rs:37-49` | Đảm bảo `catch_unwind` ở biên handler không lộ stack trace ra Discord (GĐ2) |
| **R1–R5** | `!reset` trong Python lưu token RAM, dùng lock riêng, bỏ sót `companies`/`biz_*`/`career`/`realworld`/`ai_*`, không có nút, không có `reset_history`. Rust chưa có `!reset`. | `cogs/games.py:1653-1740` | Triển khai đầy đủ mục 4.1 ở GĐ5 |

---

## 3. Baseline Build & Lint (Giai đoạn 1)

- `cargo fmt --check`: **FAIL** (sai format ở nhiều file như `career.rs`, `kai-discord/src/lib.rs`, `kai-security/src/lib.rs`, `kai-web/src/lib.rs`).
- `cargo clippy --all-targets -- -D warnings`: **FAIL** tại `kai-database/src/realworld.rs:428` (`clippy::double_parens`).
- `cargo test -p kai-config -p kai-database -p kai-economy -p kai-security -p kai-web`: **79 passed, 0 failed**.
- `cargo check -p kai-discord`: **PASS**.
