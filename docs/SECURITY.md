# Security & Privacy Notes

## Ma trận V-01…V-17

| ID | Trạng thái | Chứng minh |
| --- | --- | --- |
| V-01 | Một phần đã vá | Component reset defer và integer frames tại `kai-discord/src/lib.rs` |
| V-02 | Đã vá trong reset | `reset_user_error` dùng mã cố định, test quét source |
| V-03 | Đã vá cơ bản | Worker/lease/registry trong `kai-scheduler/src/lib.rs`; chạy khi `SCHEDULER_ENABLED=true` |
| V-04 | Đã vá chính | Central balance repository + test kiến trúc ngoài economy |
| V-05 | Đã vá | SIGTERM/SIGINT và graceful pool close trong `kai-discord/src/main.rs` |
| V-06 | Chưa hoàn thành | Cooldown còn HashMap; cần migration cooldown TTL |
| V-07 | Một phần | Security headers/rate limit guide/admin metrics; OAuth endpoints fail closed until the complete flow is implemented |
| V-08 | Đã vá cơ bản | Guard debt/raid/contract trong EconomyService |
| V-09 | Đã vá | Ma trận Rust bỏ dòng Python |
| V-10 | Một phần | Game payout/business revenue đã dùng i128; nhiều timestamp vẫn dùng f64 |
| V-11 | Chưa hoàn thành | Một số cast ID vẫn tồn tại |
| V-12 | Một phần | SQL động đã dùng AssertSqlSafe ở chỗ migration; cần enum toàn bộ |
| V-13 | Cần xem lại định kỳ | Advisory ignore ghi trong `kai-ai/.cargo/audit.toml` |
| V-14 | Một phần | PythonRandom còn trong test/đối chiếu; game tiền thực dùng getrandom |
| V-15 | Một phần | restore/nuke are explicit non-operational placeholders; OAuth start/callback/logout return service unavailable |
| V-16 | Đang vá | Báo cáo R0–R5 đã ghi kết quả thật |
| V-17 | Một phần | Reminder/giveaway có handler và poll job |

## Advisory được chấp nhận tạm thời

- Serenity/rustls 0.22/0.102: không có bản vá tương thích trong serenity 0.12.5; xem lại 2027-06-30.
- Chrono unmaintained: xem lại khi thay bằng `time` hoặc bản vá chính thức; xem lại 2027-06-30.

## Secrets
Never put:
- `DISCORD_TOKEN`
- `OPENAI_API_KEY`
- database backups
- webhook secrets

vào Git, Discord chat hoặc screenshot công khai. Trên Render, đặt secrets bằng Environment Variables/Secret Files; không hard-code trong source.

## AI security / abuse controls
KaiAI dùng OpenAI Responses API. Lớp bảo vệ trong `cogs/ai_chat.py` gồm:
- cooldown theo user để giảm spam và chi phí;
- semaphore giới hạn concurrency để bảo vệ RAM/CPU của Render;
- giới hạn prompt;
- giới hạn số ảnh và kích thước attachment;
- chỉ nhận MIME ảnh nằm trong allow-list;
- timeout cho download attachment;
- không lưu base64 ảnh vào memory history;
- retry có giới hạn cho 429/5xx/network timeout;
- không đưa exception/API details cho người dùng;
- không ghi API key vào log.

Đây là defense-in-depth, không phải bảo đảm an ninh tuyệt đối. Hãy bật Discord AutoMod và least-privilege permissions.

## Discord permissions
Không cấp Administrator nếu bot không cần. Chỉ bật:
- Message Content Intent khi AI prefix/mention cần đọc nội dung;
- Server Members Intent nếu module thành viên thực sự cần.

## AI privacy
AI memory hiện chỉ ở RAM theo user và tự cleanup sau inactivity. Không coi RAM session là database lâu dài. Nếu chuyển sang persistence, cần retention policy rõ ràng.

## Backups
Backup có thể chứa:
- hồ sơ thành viên
- economy/game data
- settings
- AI/game data

Bảo vệ backup như dữ liệu riêng tư; không commit vào Git.

## Logging
Không log prompt đầy đủ, token, authorization header hoặc API key. Chỉ log loại lỗi và thông tin vận hành tối thiểu.
