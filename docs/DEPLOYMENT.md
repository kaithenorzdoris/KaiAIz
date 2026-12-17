# Triển khai

## Yêu cầu
- Rust stable (`rust-toolchain.toml`) hoặc Docker.
- Token bot Discord; bật **Message Content Intent** nếu dùng lệnh prefix/AI.
- Không cấp quyền Administrator cho bot nếu không cần. `ticketsetup` cần *Manage Channels*; `nuke`/`clean`/`purge` cần quyền tương ứng.

## Chạy trực tiếp
```sh
cd kai-ai
cp .env.example .env        # điền DISCORD_TOKEN, BOT_OWNER_ID
cargo run --release --bin kai
```
Lần đầu bot tự tạo `data/`, chạy migration, đăng ký slash command (đặt `SYNC_GUILD_ID` để đồng bộ nhanh theo server).

## Docker
```sh
cd kai-ai
docker compose up -d --build
```
Volume `./data` giữ database và backup. Container chạy user không root, filesystem chỉ đọc (trừ `data/`).
Container nhận `SIGTERM` khi `docker stop`: bot dừng nhận lệnh, dừng scheduler rồi đóng database sạch.

## Web dashboard
- `WEB_ENABLED=true`, `PORT=8080`. Đặt sau reverse proxy HTTPS và để `DASHBOARD_COOKIE_SECURE=true`.
- `DASHBOARD_ADMIN_TOKEN`: tối thiểu 32 ký tự ngẫu nhiên (`openssl rand -hex 32`), gửi trong header `X-Admin-Token` cho `/metrics`.
- Giới hạn tốc độ tính theo IP kết nối (240 yêu cầu/phút). Phía sau proxy, mọi người dùng chung IP proxy; hãy giới hạn ở proxy nếu cần chi tiết hơn.
- `/healthz` (liveness) và `/readyz` (database + gateway) không bị giới hạn tốc độ.

## Nền tảng có filesystem tạm (Render, Railway, Replit…)
Phải gắn persistent disk vào `KAI_DATA_DIR`; nếu không, database và backup mất sau mỗi lần deploy.

## Sao lưu & khôi phục
Xem [OPERATIONS.md](OPERATIONS.md).
