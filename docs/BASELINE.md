# R0 — Baseline thật

Ngày kiểm tra: 2026-12-16

Toolchain:
- `rustc 1.100.0`
- `cargo 1.100.0`
- Toolchain workspace: `stable`

Lệnh đã chạy:
- `cargo fmt --all -- --check` — pass.
- `cargo clippy --workspace --all-targets -- -D warnings` — pass.
- `cargo test --workspace` — pass: 190 test passed, 0 failed, 0 ignored.
- `cargo build --release` — pass.
- `cargo audit` — pass.
- `cargo deny check` — pass, với cảnh báo duplicate license/long-tail được ghi ở `docs/SECURITY.md`.
- `cargo bench --no-run` — pass; target benchmark workspace đã compile.

Không có kết luận khác của giai đoạn cũ được dùng thay cho kết quả ở file này.
