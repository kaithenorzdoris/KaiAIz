# Thành phần đã loại bỏ

- Runtime Python `main.py`, `keep_alive.py`, `cogs/`, `kai_core/`, `web/`.
- Môi trường `.venv/`, `uv.lock`, `pyproject.toml`, các `requirements*.txt`.
- Dockerfile Python và các file audit/plan trùng lặp.
- `target/` và output build không phát hành.
- Entry `reload/loadcog/unloadcog`: không tương thích binary tĩnh; thay bằng reload cấu hình/restart kiểm soát.
