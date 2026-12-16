# R0 — Danh sách audit

## Update users ngoài EconomyService

Các điểm sau vẫn cần chuyển sang `kai-economy` ở R3:

- `crates/kai-database/src/career.rs:262`
- `crates/kai-database/src/career.rs:467`
- `crates/kai-database/src/games.rs:218`
- `crates/kai-database/src/games.rs:305`
- `crates/kai-database/src/games.rs:660`
- `crates/kai-database/src/games.rs:693`
- `crates/kai-database/src/games.rs:787`
- `crates/kai-database/src/repositories.rs:146`
- `crates/kai-database/src/repositories.rs:183`
- `crates/kai-database/src/repositories.rs:277`
- `crates/kai-database/src/repositories.rs:289`
- `crates/kai-database/src/repositories.rs:365`
- `crates/kai-database/src/repositories.rs:430`
- `crates/kai-database/src/realworld.rs:196`
- `crates/kai-database/src/realworld.rs:383`
- `crates/kai-database/src/realworld.rs:492`
- `crates/kai-database/src/business.rs:247`
- `crates/kai-database/src/business.rs:1504`
- `crates/kai-database/src/business.rs:2301`
- `crates/kai-database/src/business.rs:2338`

Các `INSERT INTO users` trong test không thuộc đường chạy production, không tính là thay đổi kinh tế.

## Spawn production

- `kai-ai/src/router.rs:604`
- `kai-discord/src/lib.rs` có các task Discord/message handling; cần rà theo R5.

## Bỏ qua kết quả Result trong production

Các vị trí reset/interaction đã biết cần sửa ở R1/R5:

- `kai-discord/src/lib.rs:4616`
- `kai-discord/src/lib.rs:4622`
- `kai-discord/src/lib.rs:4635`
- `kai-discord/src/lib.rs:4670`
- `kai-discord/src/lib.rs:4684`
- `kai-discord/src/lib.rs:4692`
- `kai-discord/src/lib.rs:4855`
- `kai-discord/src/lib.rs:4892`
- `kai-discord/src/lib.rs:4900`
- `kai-discord/src/lib.rs:4911`
- `kai-discord/src/lib.rs:5054`
- `kai-discord/src/lib.rs:5066`
- `kai-discord/src/lib.rs:5142`
- `kai-discord/src/lib.rs:5289`
- `kai-discord/src/lib.rs:5299`
- `kai-web/src/lib.rs:335`

## Ép kiểu tiền và ID

Ví dụ còn tồn tại:

- Tiền/game: `kai-database/src/games.rs:780`
- Doanh thu/chi phí công ty: `kai-database/src/business.rs:1210-1211`
- ID Discord Discord: `kai-discord/src/lib.rs:2133`, `:2135`, `:2488`, `:2556-2621`
- Timestamp: nhiều `as i64/as u64/as f64` trong database và Discord.
