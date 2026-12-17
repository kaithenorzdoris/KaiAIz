# Bảo mật

## Trạng thái các lỗi đã biết (V-01 … V-17)
Cột "Chứng minh" trỏ tới mã/test đã chạy trong lần kiểm tra cuối (`cargo test --workspace`: xem FINAL_REPORT.md).

| ID | Trạng thái | Chứng minh |
| --- | --- | --- |
| V-01 Nút reset không `defer` | ✅ Đã vá | `handle_reset_component` ack ngay bằng `Defer`, rồi edit; hiệu ứng dùng `ReplySink` có test |
| V-02 Lộ lỗi nội bộ | ✅ Đã vá | `public_error` ở toàn bộ 35 điểm + `reset_user_error`; test `public_error_keeps_domain_messages_and_hides_internals` |
| V-03 Scheduler không chạy | ✅ Đã vá | Worker + `seed_recurring` + handler thật; 12 test trong `kai-scheduler` |
| V-04 Cập nhật tiền ngoài EconomyService | ✅ Đã vá | Test kiến trúc quét mã nguồn + CI `rg` guard |
| V-05 Không bắt SIGTERM | ✅ Đã vá | `shutdown_signal` trong `main.rs`; kiểm chứng thủ công: `timeout` gửi SIGTERM → "Scheduler worker stopped gracefully" |
| V-06 Cooldown | 🟡 Giảm nhẹ | Cooldown ngắn trong RAM có TTL và dọn định kỳ (không phình bộ nhớ); mất khi restart. Bảng `cooldowns` (migration 0006) chưa được dùng |
| V-07 Web | 🟡 Một phần | Giới hạn tốc độ theo IP mọi route (test), security headers, token admin tối thiểu 32 ký tự bắt buộc khi khởi động (test). OAuth Discord thật **chưa kiểm chứng** |
| V-08 Chặn reset | ✅ | Guard nợ công ty/raid/hợp đồng trong `EconomyService::reset_account` |
| V-09 RESET_MATRIX | ✅ | Ma trận theo schema Rust |
| V-10 Tiền dùng `f64` | 🟡 Một phần | `duangua`/`bongda`/game payout dùng số nguyên (`i128`); `business.rs` còn dùng `f64` ở một số công thức chu kỳ công ty |
| V-11 Ép kiểu ID | ✅ (kai-discord) | Mọi `as i64` trên ID đã thay bằng `to_database_id`/`db_id` |
| V-12 SQL động | 🟡 | Tên bảng/cột lấy từ hằng số; chưa chuyển hết sang enum |
| V-13 Advisory | 🟡 | Ghi trong `kai-ai/.cargo/audit.toml`, xem lại 2027-06-30. `cargo audit`/`cargo deny` **không chạy được** trong môi trường kiểm tra cuối |
| V-14 RNG | 🟡 | Game tiền dùng `getrandom`; `PythonRandom` còn ở mô phỏng doanh thu công ty |
| V-15 Lệnh thiếu | ✅ | `restore`, `resetinfo`, `jobs`, `duangua`, `bongda`, `nuke` đều có hiện thực thật |
| V-16 Tài liệu sai | ✅ | Viết lại; `COMMANDS.md` sinh tự động và có test |
| V-17 Remind/giveaway | ✅ | Gửi thật qua `DiscordNotifier`; test với notifier giả |

## Kiểm soát đang áp dụng
- Tiền: mọi thay đổi qua `EconomyService` (transaction, `idempotency_key`); minigame dùng nonce ngẫu nhiên cho mỗi ván.
- Mention: tin nhắn bot gửi dùng `AllowedMentions` rỗng, trừ người được chỉ định (nhắc nhở, người thắng giveaway).
- Văn bản người dùng đi qua `sanitize_user_text` (bỏ ký tự điều khiển, vô hiệu `@everyone/@here/<@&…>`, cắt độ dài) trước khi bot gửi lại.
- Lệnh nguy hiểm: `nuke` cần quyền admin + xác nhận cùng người trong 60 giây; `restore` chỉ Owner, hai bước + `integrity_check` + chống path traversal.
- Web: security headers, giới hạn body 16 KB, giới hạn tốc độ theo IP, so sánh token hằng thời gian.
- Không `unsafe` (`forbid(unsafe_code)`), không `unwrap/expect` ở đường production.

## Secrets
Không đưa `DISCORD_TOKEN`, `OPENAI_API_KEY`, `DASHBOARD_ADMIN_TOKEN`, backup database hoặc webhook vào Git/screenshot. Dùng biến môi trường/secret của nền tảng. CI có `gitleaks`.

## Quyền Discord
Không cấp Administrator nếu không cần. Message Content Intent chỉ khi dùng lệnh prefix/AI; Server Members Intent chỉ khi cần.

## AI
Giới hạn ngân sách token theo người dùng/toàn cục, concurrency, timeout, circuit breaker; hành động ghi tiền do AI đề xuất phải có xác nhận của đúng người dùng; bộ nhớ AI có TTL và có thể xóa.

## Backup
Backup chứa dữ liệu thành viên/kinh tế: bảo vệ như dữ liệu riêng tư, không commit vào Git.
