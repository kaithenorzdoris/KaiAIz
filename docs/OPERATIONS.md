# Vận hành

## Dữ liệu
- Database: `data/kai.sqlite3` (SQLite, WAL). Backup: `data/backups/kai.<thời gian>.sqlite3.bak` (+ file `.sha256`), giữ 7 bản mới nhất.
- Bot tự sao lưu mỗi ngày (job `backup_due`) và có `!backup` (Owner) để sao lưu ngay. Mọi bản backup đều qua `PRAGMA integrity_check`.

## Khôi phục (`!restore`, chỉ Owner)
1. `!restore` → liệt kê các bản backup.
2. `!restore <tên file>` → kiểm tra tên file, SHA-256, `integrity_check` và in **mã xác nhận** dạng `XACNHAN-XXXXXXXX`.
3. `!restore <tên file> XACNHAN-XXXXXXXX` → dàn dựng file `data/restore_pending.sqlite3` và tạo thêm một bản sao lưu an toàn của DB hiện tại.
4. **Khởi động lại bot**: trước khi mở database, bot thay file nguyên tử và giữ DB cũ ở `data/backups/pre_restore.<thời gian>.sqlite3.old`.
Không bao giờ ghi đè DB đang mở; nếu thay file lỗi, DB cũ được trả về chỗ cũ.

## Scheduler
- Hàng đợi `jobs` bền vững (lease, retry có backoff, dead-letter). Job định kỳ được gieo lại mỗi 15 giây nên tự phục hồi sau restart.
- `!jobs` (Owner) xem hàng đợi; `!health` hiển thị số job trễ/chết. Job `done` cũ hơn 3 ngày được dọn tự động.
- Tắt bằng `SCHEDULER_ENABLED=false` (khi đó nhắc nhở/giveaway/backup tự động không chạy).

## Giám sát
`/healthz`, `/readyz`, `/metrics` (cần `X-Admin-Token`). Log dùng `tracing`, mức chỉnh bằng `LOG_LEVEL`/`RUST_LOG`; secret không được ghi log.

## Lỗi hiển thị cho người dùng
Lỗi nội bộ được ẩn và thay bằng mã `CMD-5000`; chi tiết nằm trong log (tìm `internal error hidden from user`).
