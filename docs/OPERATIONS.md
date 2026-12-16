# Vận hành

- Database: `data/kai.sqlite3`, SQLite WAL.
- Backup: `!backup` (Owner) hoặc endpoint scheduler.
- Restore: luôn tạo backup trước, kiểm tra `PRAGMA integrity_check`.
- Health: `/healthz` liveness, `/readyz` DB + gateway.
- Metrics: `/metrics` chỉ với `X-Admin-Token`.
- Job: `!jobs` (Owner) xem hàng đợi và job trễ.
- Log: không ghi secret; chỉnh `LOG_LEVEL` runtime bằng biến môi trường.
- Khi cổng Discord không kết nối, bot vẫn phải trả health sai readiness.
