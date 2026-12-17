# Các Quyết định Kiến trúc & Giả định An toàn (`DECISIONS.md`)

Tài liệu này ghi lại các quyết định kỹ thuật và giả định an toàn khi gặp điểm mơ hồ trong quá trình chuyển đổi KaiAI sang Rust 100%.

## 1. Framework Discord: `serenity` 0.12 (không dùng `poise`)
- **Bối cảnh:** Workspace hiện tại (`kai-ai/Cargo.toml:34`) đã xây dựng toàn bộ `kai-discord` (~8.770 dòng) trên `serenity 0.12.5`.
- **Quyết định:** Tiếp tục dùng `serenity 0.12.5` kết hợp `CommandSpec` thống nhất (sinh tự động slash command, prefix dispatch, `!help`, `docs/COMMANDS.md`, và trang web `/api/commands`), không rewrite sang `poise` để tránh rủi ro regression.

## 2. Xử lý công ty & nợ khi `!reset`
- **Bối cảnh:** Khi người dùng sở hữu công ty (`companies` / `biz_meta`) hoặc còn nợ vay cá nhân/công ty (`loans`, `biz_debt`), việc reset cần tránh trường hợp lợi dụng reset để xóa nợ ràng buộc hoặc để lại công ty mồ côi.
- **Quyết định:**
  - **Chặn reset** nếu người chơi đang ở trong phiên game/đấu giá có ký quỹ (`biz_raid` / `auction_bids` đang mở) hoặc đang có lệnh kinh tế khác đang chạy (khóa theo `user_id`).
  - Với công ty do người chơi làm chủ duy nhất: chuyển quyền/giải thể theo luật phá sản hoặc từ chối reset nếu công ty còn nợ `biz_debt` chưa tất toán (mặc định: **từ chối reset khi còn `biz_debt > 0`** để chống exploit xóa nợ).
  - Xóa sạch cổ phần (`shares`), ESOP (`biz_esop`), hợp đồng/chức vụ nhân viên (`biz_staff`, `biz_board`), nợ cá nhân (`loans`, `collateral`), nghề nghiệp (`user_career`, `user_education`), tài sản realworld (`user_pantry`, `user_savings`, `user_life`), lịch/kế hoạch AI (`ai_plans`, `ai_schedules`, `ai_pending_actions`), và hồ sơ game (`user_game_profiles`).

## 3. Tiền tệ & Lãi suất: `i64` + Basis Points (`bps`)
- **Bối cảnh:** `kai-database/src/realworld.rs:428` hiện tính lãi bằng `f64` (`acc.principal as f64 * rate * ...`).
- **Quyết định:** Chuẩn hóa toàn bộ số dư và tính toán lãi/thuế bằng số nguyên `i64` và **basis points** (`1% = 100 bps`, `100% = 10_000 bps`) với phép nhân `i128` trung gian trước khi chia `10_000` (làm tròn xuống `floor` với lãi, làm tròn lên với phí/thuế).

## 4. Tương thích dữ liệu Python -> Rust
- **Bối cảnh:** Python dùng nhiều file SQLite (`economy.db`, `kai_core.db`, `kai_logs.db`, `community_chat.db`, `ai_schedules.db`), trong khi Rust dùng một file duy nhất `data/kai.sqlite3`.
- **Quyết định:** Công cụ `tools/migrate_from_python` chỉ đọc (read-only) các DB Python cũ, hợp nhất vào `data/kai.sqlite3` qua schema migration đánh số (`migrations/0001_*.sql`), và đối chiếu tổng tiền, số user, tổng cổ phần từng công ty trước khi cutover.

## 5. Phạm vi dọn dẹp (đã hoàn tất)
- Runtime Python (`main.py`, `keep_alive.py`, `cogs/`, `kai_core/`, `web/`), `.venv`, `uv.lock`, các file audit/plan trùng đã bị xóa; xem `REMOVED.md`.
- Chỉ giữ `tools/migrate_from_python/migrate.py` để nhập dữ liệu cũ một lần.

## 6. Lệnh cần Discord API chạy ngoài lớp `execute_command`
`serverinfo`, `userinfo`, `avatar`, `roleinfo`, `channelinfo`, `perms`, `emojiinfo`, `ticketsetup`, `ticketclose`, `nuke`, `clean` cần HTTP Discord nên được xử lý trong `kai-discord/src/live.rs` và luồng message/slash; đường `execute_command` chỉ trả hướng dẫn (không bao giờ trả dữ liệu giả).

## 7. Khôi phục database áp dụng khi khởi động lại
Không thể thay file SQLite đang mở một cách an toàn; do đó `!restore` chỉ dàn dựng file và `main.rs` áp dụng trước khi mở pool.

## 8. Minigame
`duangua` và `bongda` dùng RNG hệ điều hành, số nguyên, nhà cái giữ 5% (kỳ vọng hoàn trả ≤ 95%), cược tối đa 100.000.000 VNĐ. Logic thuần nằm ở `kai-economy/src/minigames.rs` và được test bằng phân số chính xác.
