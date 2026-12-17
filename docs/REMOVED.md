# Thành phần đã loại bỏ

- Runtime Python `main.py`, `keep_alive.py`, `cogs/`, `kai_core/`, `web/`; `.venv/`, `uv.lock`, `pyproject.toml`, `requirements*.txt`, Dockerfile Python.
- Gói lồng `KaiAI-Rust-R0-R8.zip` và các file audit/báo cáo trùng lặp: `AUDIT.md`, `AUDIT_R.md`, `BASELINE.md`, `R_STAGE_REPORTS.md`, `UPGRADE_V5.md`, `RELEASE_NOTES_V5.md`, `ROADMAP.md`, `ECONOMY_ULTIMATE.md` (mô tả bản Python), `kai-ai/README.md` (trùng README gốc).
- `target/` và output build.
- `reload/loadcog/unloadcog`: không phù hợp binary tĩnh; thay bằng restart có kiểm soát.
- Lệnh **giả** (trả lời cho có, không làm gì thật) đã bị bỏ khỏi danh mục: `embedbuilder` (không có handler), `setuplogs` và `case` (không có hạ tầng log; dùng `cases`, `warn`, `warnings`).
- Cơ chế job tự re-enqueue trong từng handler: thay bằng `seed_recurring` (một nguồn duy nhất, tự phục hồi).
