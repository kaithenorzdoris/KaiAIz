# Ma trận Bảng có `user_id` & Hành động khi `!reset` (`RESET_MATRIX.md`)

Mọi bảng chứa dữ liệu gắn với `user_id` (trong `kai-database/src/*.rs`) đều phải được khai báo ở đây và được xử lý trong một transaction `BEGIN IMMEDIATE` duy nhất của `EconomyService::reset_account`.

| Bảng | Nguồn (`file:line`) | Cột định danh | Hành động khi `!reset` | Ghi chú |
| --- | --- | --- | --- | --- |
| `users` | `repositories.rs:69` | `user_id` | **UPDATE** về `balance = STARTING_BALANCE`, `bank = 0` | Không xóa dòng để giữ khóa ngoại & lịch sử |
| `transactions` | `repositories.rs:78` | `user_id` | **KEEP + INSERT** dòng `kind='reset'` | Sổ cái append-only, không xóa lịch sử |
| `user_profiles` | `repositories.rs:532` | `user_id` | **UPDATE** `xp = 0, level = 1` | Giữ `display_name` |
| `mod_warnings` | `repositories.rs:597` | `user_id` | **KEEP** | Lịch sử vi phạm moderation không được xóa khi reset |
| `love_profiles` | `repositories.rs:609` | `user_id`, `partner_id` | **RESET/CLEAR** (`love_points=0, baby_count=0`, giữ hoặc tách `partner_id` theo luật) | Tránh giữ lợi thế thu nhập `love` |
| `afk_status` | `repositories.rs:624` | `user_id` | **DELETE** | Xóa trạng thái AFK |
| `user_game_profiles` | `games.rs:93` | `user_id` | **DELETE** | Xóa streak, cooldown, thống kê game |
| `user_education` | `career.rs:75` | `user_id` | **DELETE** | Xóa bằng cấp & tiến độ học |
| `user_career` | `career.rs:87` | `user_id` | **DELETE** | Xóa nghề nghiệp & thâm niên |
| `user_pantry` | `realworld.rs:74` | `user_id` | **DELETE** | Xóa tủ đồ ăn |
| `user_savings` | `realworld.rs:87` | `user_id` | **DELETE** | Xóa sổ tiết kiệm (đã thống kê vào snapshot trước khi xóa) |
| `user_life` | `realworld.rs:104` | `user_id` | **DELETE** | Xóa nhà, năng lượng, sức khỏe |
| `companies` | `business.rs:2496` | `owner_id` | **CHECK / TRANSFER / LIQUIDATE** | Chặn nếu còn `biz_debt > 0`; ngược lại giải thể hoặc chuyển NPC |
| `shares` | `business.rs:2505` | `user_id` | **DELETE** | Xóa toàn bộ cổ phần nắm giữ |
| `biz_staff` | `business.rs:2530` | `user_id` | **DELETE** | Xóa hợp đồng nhân sự công ty |
| `biz_board` | `business.rs:2539` | `user_id` | **DELETE** | Rút khỏi HĐQT |
| `biz_votes` | `business.rs:2544` | `user_id` | **DELETE** | Xóa phiếu bầu đang mở |
| `biz_preferred` | `business.rs:2575` | `user_id` | **DELETE** | Xóa cổ phiếu ưu đãi |
| `biz_esop` | `business.rs:2581` | `user_id` | **DELETE** | Xóa quyền chọn ESOP |
| `biz_raid` | `business.rs:2602` | `buyer_id` | **BLOCK / DELETE** | Chặn reset nếu đang có raid/escrow chưa kết thúc |
| `ai_session_turns` | `ai_memory.rs:92` | `user_id` | **DELETE** | Xóa hội thoại ngắn hạn |
| `ai_user_memories` | `ai_memory.rs:110` | `user_id` | **DELETE** | Xóa bộ nhớ dài hạn |
| `ai_memory_maintenance` | `ai_memory.rs:123` | `user_id` | **DELETE** | Xóa lịch sử tóm tắt |
| `ai_memory_usage` | `ai_memory.rs:134` | `user_id` | **DELETE** | Xóa thống kê token AI |
| `ai_pending_actions` | `ai_pending_actions.rs:30` | `user_id` | **DELETE** (trừ `reset` đang thực thi) | Hủy mọi hành động AI đang chờ |
| `ai_plans` | `ai_plans.rs:18` | `owner_id` | **DELETE** | Xóa các kế hoạch AI |
| `ai_schedules` | `ai_schedules.rs:54` | `owner_id` | **DELETE** | Xóa các lịch AI định kỳ |
| `reset_history` *(mới ở GĐ5)* | `migrations/000X` | `user_id` | **KEEP + INSERT** lần reset thứ `N` | Dùng tính cooldown động |
| `audit_log` *(mới ở GĐ3)* | `migrations/000X` | `actor_id` | **KEEP + INSERT** | Log bất biến (hash chain) |
| `biz_raid` | `business.rs:2593` | `bidder_id` | **BLOCK** nếu `cancelled=0` | Reset bị chặn khi còn thâu tóm/escrow |
| `biz_contract` | `business.rs:2544` | `company_id` | **BLOCK** nếu hợp đồng còn hạn | Reset bị chặn theo công ty sở hữu |
