# Changelog

## 7.1 — Hoàn thiện chức năng và vá lỗi (bản này)
### Sửa lỗi/lỗ hổng
- **Scheduler**: job định kỳ trước đây chỉ gieo một lần và chuỗi tự re-enqueue chết vĩnh viễn nếu một job vào dead-letter hoặc bot restart; nay `seed_recurring` gieo lại mỗi 15 giây theo khóa thời gian. Job `done` được dọn sau 3 ngày (tránh bảng `jobs` phình vô hạn).
- **`remind`** trước đây chỉ đánh dấu `done` mà **không gửi gì**; nay gửi thật (kênh, dự phòng DM), thử lại khi lỗi tạm thời, vô hiệu hóa `@everyone/@here`, giới hạn 25 nhắc nhở chờ/người.
- **`giveaway`** trước đây chỉ chọn 1 người, không ai tham gia được, không thông báo; nay có `gjoin`, chọn đúng `winner_count` người khác nhau bằng CSPRNG (rejection sampling), lưu `giveaway_winners`, thông báo thật, chỉ quản trị viên tạo, tối đa 10 giveaway hoạt động/server.
- **`restore`** trước đây là chuỗi giữ chỗ; nay là quy trình hai bước thật (xem OPERATIONS.md).
- **Lộ lỗi nội bộ**: 35 chỗ gửi `{err}` thẳng cho người dùng; nay đi qua `public_error` (ẩn SQL/đường dẫn/HTTP/panic, vô hiệu hóa mass-mention).
- **Web**: giới hạn tốc độ theo IP cho mọi route (trừ health), bảng theo dõi có giới hạn kích thước.
- **Test không ổn định**: DB `:memory:` dùng nhiều kết nối gây `database schema is locked`; nay dùng một kết nối.
- `.gitignore` không còn bỏ qua `Cargo.lock` (build tái lập được).
### Tính năng thật thay cho bản giả
- `duangua` (6 ngựa, tỷ lệ công bố) và `bongda` (trận cố định theo khung 10 phút) thay cho tung đồng xu 50/50.
- `serverinfo`, `userinfo`, `avatar`, `roleinfo`, `channelinfo`, `perms`, `emojiinfo` lấy dữ liệu thật từ Discord.
- `ticketsetup`/`ticketclose` tạo/xóa kênh riêng tư thật; `nuke` (xác nhận 60 giây, tạo kênh mới trước khi xóa kênh cũ); `clean`; `suggest` lưu DB (`suggest list` cho admin).
- `docs/COMMANDS.md` được sinh tự động và có test chặn lệch; thêm test tên lệnh không trùng.
### Dọn dẹp
- Xóa file trùng/lỗi thời và các lệnh giả (xem REMOVED.md); viết lại README, DEPLOYMENT, OPERATIONS, SECURITY, DECISIONS.

## 7.0 — Bản Rust
Viết lại hoàn toàn bằng Rust (workspace 9 crate), một database `kai.sqlite3`, scheduler, reset có xác nhận và migration từ Python. Lịch sử các bản Python (≤ 6.2) đã được lược bỏ khỏi repo.
