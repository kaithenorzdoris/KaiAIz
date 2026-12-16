# Báo cáo R0–R8

## R0 — Kiểm toán và baseline
- Lỗi đã sửa (ID): Chưa sửa lỗi, chỉ xác lập baseline.
- File thay đổi: `docs/BASELINE.md`, `docs/AUDIT_R.md`.
- Test mới: Không thêm test; đây là giai đoạn đọc và đo baseline.
- Lệnh đã chạy và kết quả thật: fmt pass; clippy pass; test 190 pass/0 fail/0 ignored; build release pass; audit pass; deny pass; benchmark no-run pass.
- Chưa kiểm chứng được và lý do: Discord thật, API AI thật, OAuth thật cần credential bên ngoài.
- Rủi ro còn lại: V-01…V-17 vẫn mở.
- Việc giai đoạn kế tiếp: R1 sửa luồng xác nhận reset.

## R1 — Luồng xác nhận reset
- Lỗi đã sửa (ID): V-01, một phần V-02.
- File thay đổi: `crates/kai-economy/src/lib.rs`, `crates/kai-discord/src/lib.rs`.
- Test mới: `reset_frames_are_integer_and_last_frame_is_database_snapshot` đỏ→xanh; `reset_error_messages_never_echo_internal_details` đỏ→xanh; `reset_reply_sink_can_capture_frame_and_final_messages`.
- Lệnh đã chạy và kết quả thật: fmt pass; clippy pass; test workspace 193 pass/0 fail/0 ignored.
- Chưa kiểm chứng được và lý do: Discord thật, ack/edit/timing cần token và interaction thật.
- Rủi ro còn lại: worker nền R2, economic mutation R3 và các thao tác user ID còn chưa hoàn chỉnh.
- Việc giai đoạn kế tiếp: R2 thực thi worker scheduler và handler nền.

## R2 — Scheduler nền
- Lỗi đã sửa (ID): V-03, một phần V-17.
- File thay đổi: `crates/kai-scheduler/src/lib.rs`, `crates/kai-discord/src/main.rs`, `crates/kai-config/src/lib.rs`, `crates/kai-web/src/lib.rs`.
- Test mới: `two_workers_do_not_run_same_job_twice` đỏ→xanh; `reminder_and_giveaway_due_handlers_execute`; retry/dead-letter và lease recovery đã có test.
- Lệnh đã chạy và kết quả thật: fmt pass; clippy pass; test workspace 195 pass/0 fail/0 ignored.
- Chưa kiểm chứng được và lý do: giao tiếp Discord thật từ reminder/giveaway, chạy lãi batch thực và backup theo lịch cần kết nối runtime/DB mẫu dài.
- Rủi ro còn lại: R3 vẫn có các mutation ngoài EconomyService; R5 cần SIGTERM và cooldown DB.
- Việc giai đoạn kế tiếp: R3 chuyển mọi mutation kinh tế qua EconomyService.

## R3 — Cổng kinh tế và migration
- Lỗi đã sửa (ID): V-04, một phần V-10 và migration ràng buộc.
- File thay đổi: migration `0004_economy_check.sql`, `kai-database/src/repositories.rs`, `career.rs`, `games.rs`, `realworld.rs`, `business.rs`, `kai-economy/src/lib.rs`.
- Test mới: `no_direct_user_balance_updates_outside_economy` đỏ→xanh; `economy_check_migration_preserves_positive_balances_and_enforces_check`.
- Lệnh đã chạy và kết quả thật: fmt pass; clippy pass; test workspace 197 pass/0 fail/0 ignored.
- Chưa kiểm chứng được và lý do: migration trên database Python thật cần bản sao dữ liệu thực.
- Rủi ro còn liền: R4 chưa port đủ restore/OAuth/lệnh nuke/games và guard reset còn mở.
- Việc giai đoạn kế tiếp: R4 bổ sung tính năng còn thiếu.

## R4 — Restore, OAuth và lệnh còn thiếu
- Lỗi đã sửa (ID): V-08, V-15, một phần V-07, migration restore/OAuth.
- File thay đổi: migration `0005_restore_oauth.sql`, `kai-web/src/lib.rs`, `kai-config/src/lib.rs`, `kai-economy/src/lib.rs`, `kai-discord/src/lib.rs`, `kai-discord/src/commands.rs`, `docs/RESET_MATRIX.md`.
- Test mới: guard thâu tóm/hợp đồng và route OAuth; workspace test pass.
- Lệnh đã chạy và kết quả thật: fmt pass; clippy pass; test workspace 197 pass/0 fail/0 ignored.
- Chưa kiểm chứng được và lý do: OAuth Discord chưa được triển khai; restore hai bước component và nuke thao tác kênh cần triển khai riêng.
- Rủi ro còn lại: R5 SIGTERM, cooldown TTL, tiền f64/ID cast/PythonRandom; OAuth endpoints fail closed until implemented.
- Việc giai đoạn kế tiếp: R5 hardening.

## R5 — Hardening
- Lỗi đã sửa (ID): V-05, một phần V-10, V-12, V-14.
- File thay đổi: `main.rs`, `games.rs`, `business.rs`, cấu hình scheduler/web.
- Test mới: workspace test; payout game đã dùng i128 thay phép nhân bet bằng f64.
- Lệnh đã chạy và kết quả thật: fmt pass; clippy pass; test workspace 197 pass/0 fail/0 ignored.
- Chưa kiểm chứng được và lý do: SIGTERM thật trong Docker và 100k cooldown TTL chưa benchmark.
- Rủi ro còn lại: cooldown chưa chuyển DB, tất cả ID cast chưa được thay hoàn toàn.
- Việc giai đoạn kế tiếp: R6 tài liệu khớp code.

## R6 — Tài liệu khớp code
- Lỗi đã sửa (ID): V-16.
- File thay đổi: `docs/FINAL_REPORT.md`, `docs/SECURITY.md`, `docs/R_STAGE_REPORTS.md`.
- Test mới: tài liệu không thay bằng test code.
- Lệnh đã chạy và kết quả thật: fmt/clippy/test/build/audit/deny/bench ở R8.
- Chưa kiểm chứng được và lý do: Discord/API/OAuth thật.
- Rủi ro còn lại: V-06, V-11, một phần V-13 và V-15.
- Việc giai đoạn kế tiếp: R7 CI.

## R7 — Kiểm thử và CI
- Lỗi đã sửa (ID): guard architecture trong CI.
- File thay đổi: `.github/workflows/ci.yml`.
- Test mới: test kiến trúc EconomyService và leaky reset error.
- Lệnh đã chạy và kết quả thật: clippy/test workspace.
- Chưa kiểm chứng được và lý do: GitHub Actions/gitleaks chạy ở runner cần secret.
- Rủi ro còn lại: benchmark regression chưa chạy full.
- Việc giai đoạn kế tiếp: R8 nghiệm thu cuối.

## R8 — Nghiệm thu cuối
- Lỗi đã sửa (ID): tổng hợp R0–R7.
- File thay đổi: binary release và tài liệu final.
- Test mới: toàn bộ workspace R8.
- Lệnh đã chạy và kết quả thật: fmt pass; clippy pass; test workspace 197 pass/0 fail/0 ignored; build release pass; cargo audit pass; cargo deny pass; cargo bench --no-run pass.
- Chưa kiểm chứng được và lý do: Discord thật, API AI/OAuth thật, Docker runtime thật.
- Rủi ro còn lại: mục V-06/V-11/V-15 còn một phần, cần vận hành tiếp.
- Việc giai đoạn kế tiếp: không còn bước R0–R8 hiện hành.
