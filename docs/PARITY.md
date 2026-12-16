# Ma trận Parity Lệnh Python ↔ Rust (`PARITY.md`)

**Chú thích trạng thái:**
- `✅` Tương đương (đã có trong Rust)
- `🔁` Gộp vào lệnh chuẩn + alias
- `🗑` Bỏ (thay thế bằng cơ chế Rust tốt hơn)

## 1. Kinh tế & Games (`cogs/games.py` → `kai-discord`)
| Lệnh Python | File:Line | Lệnh Rust tương ứng | Trạng thái | Ghi chú |
| --- | --- | --- | --- | --- |
| `cash` / `bal` | `games.py` | `cash` (`lib.rs:1163`) | ✅ | |
| `dep` / `with` | `games.py` | `dep`, `with` (`lib.rs:1199`) | ✅ | |
| `pay` / `chuyentien` | `games.py` | `pay` (`lib.rs:1242`) | ✅ | Cần nối `EconomyService` + `idempotency_key` ở GĐ2 |
| `daily` / `work` | `games.py` | `daily`, `work` (`lib.rs:1286,1309`) | ✅ | |
| `taixiu`, `chanle`, `coinflip`, `dice`, `slots`, `baucua`, `rps` | `games.py` | `taixiu`..`rps` (`lib.rs:1332-1452`) | ✅ | |
| `gamestats`, `topgame`, `top` | `games.py` | `gamestats`, `topgame`, `top` (`lib.rs:1472-1526`) | ✅ | |
| `blackjack` (`bj`) | `games.py` | `blackjack` / `bj` (`lib.rs`) | ✅ | Economy-service-backed |
| `roulette`, `duangua`, `bongda`, `fish`, `mine`, `crime` | `games.py` | `roulette`, `fish`, `mine`, `crime` (`lib.rs`) | 🔁 | Duangua/bongda thuộc game arena GĐ5–6 |
| `reset` (`resetcuocdoi`, `vaymua`) | `games.py:1663` | `reset` (`lib.rs`) | ✅ | Xác nhận bằng nút, pending-action DB, reset atomic |

## 2. Doanh nghiệp & Công ty (`cogs/business.py`, `cogs/company.py`)
| Lệnh Python | File:Line | Lệnh Rust tương ứng | Trạng thái | Ghi chú |
| --- | --- | --- | --- | --- |
| `ctytao`, `ctyinfo`, `ctydautu`, `ctycotuc`, `ctyban`, `lamvieccty` | `company.py` | `lib.rs:3468-3570,4044` | ✅ | |
| `nganhnghe`, `chonnganh`, `tuyennv`, `baotri`, `nhanviencty`, `bannpc`, `chuonhhdt`, `bautich`, `ctytongquan` | `company.py:249+` | `lib.rs:3593-3742` | ✅ | |
| `phasan`, `hopdong`, `dshopdong`, `sapnha`, `cpuudai`, `danhchicpuudai`, `niemyet`, `giacpcty`, `vaycty`, `trannocty`, `nocty`, `esop`, `danhsachesop`, `datgiacp`, `huygia`, `dsdatgia`, `baocaocty`, `thuedailai` | `business.py:353-1548` | `lib.rs:3762-4040` | ✅ | Cần kiểm tra bằng property test ở GĐ4 |

## 3. Nghề nghiệp & Đời sống (`cogs/career.py`, `cogs/realworld.py`, `cogs/love.py`)
| Lệnh Python | File:Line | Lệnh Rust tương ứng | Trạng thái | Ghi chú |
| --- | --- | --- | --- | --- |
| `trongtruong`, `nhaphoc`, `tophoc` (`totnghiep`) | `career.py:185-287` | `truonghoc`, `nhaphoc`, `totnghiep` (`lib.rs:1572-1623`) | ✅ | Bổ sung alias `trongtruong`, `tophoc` |
| `vieclam`, `ungtuyen`, `thangchuc`, `nghiviec`, `hoso` | `career.py:343-619` | `lib.rs:1635-1688` | ✅ | |
| `dilam` | `career.py:459` | `work` (`lib.rs`) | 🔁 | Gộp vào ca làm nghề hiện tại |
| `giatham`, `muadi`, `tudon`, `an`, `moso`, `rutso`, `socuatoa` (`socuatoi`) | `realworld.py:209-698` | `lib.rs:1729-1875` | ✅ | Bổ sung `banra` + `guitien` alias |
| `love` (`profile`, `setbio`, `marry`, `divorce`, `daily`, `work`, `care`, `date`, `baby`, `lovetest`, `kiss/hug/...`, `top`) | `love.py:236` | `lib.rs:3313-3439` | ✅ | |

## 4. AI & Lập kế hoạch (`cogs/ai_chat.py`)
| Lệnh Python | File:Line | Lệnh Rust tương ứng | Trạng thái | Ghi chú |
| --- | --- | --- | --- | --- |
| `ai`, `menu`, `mood`, `clearai`, `forget`, `stats`, `aimemory`, `taoanh` | `ai_chat.py:678-706` | `commands.rs:412-454` | ✅ | |
| `datlich`, `danhsachlich`, `huylich`, `chaylich` | `ai_chat.py:284-339` | `commands.rs:502-520`, `lib.rs:2727-2840` | ✅ | Nối `kai-scheduler` bền vững ở GĐ3 |
| `kehoach`, `xemkehoach`, `chaykehoach`, `huykehoach` | `ai_chat.py:393-437` | `commands.rs:478-496`, `lib.rs:2488-2556` | ✅ | |
| `duyety`, `xacnhan`, `huyxacnhan` | `ai_chat.py:451-487` | `commands.rs:460-472` | ✅ | |

## 5. Quản trị, Logs, Tiện ích & Hệ thống (`admin.py`, `kai_premium.py`, `utility_pro.py`, `logs*.py`, `system.py`, `database.py`)
| Lệnh Python | File:Line | Lệnh Rust tương ứng | Trạng thái | Ghi chú |
| --- | --- | --- | --- | --- |
| `warn`, `warnings`, `delwarn`, `ban`, `unban`, `kick`, `mute`, `unmute`, `xoa`/`purge`, `lock`, `unlock`, `slowmode` | `admin.py:189-362` | `lib.rs:3115-3208,4794-4896` | ✅ | |
| `nuke`, `lockdown`, `unlockdown`, `role`, `setmod`, `setadmin`, `delperm` | `admin.py:375-521` | `lock`, `unlock`, `slowmode`, `admin` | 🔁 | Không chấp nhận nuke không xác nhận; RBAC giữ cho subcommand |
| `help`, `status`, `uptime`, `ping`, `math`, `timestamp`, `color`, `random`, `id`, `inviteinfo`, `choose`, `roll`, `8ball`, `say`, `embed`, `poll`, `afk`, `health` | `system.py`, `utility_pro.py`, `kai_premium.py` | `lib.rs:1938-2225` | ✅ | Gộp `ping` trùng ở `system` + `kai_premium` thành 1 |
| `giveaway`, `remind`, `rank`, `levels`, `suggest`, `ticketsetup`, `backupkai`, `embedbuilder`, `serverinfo`, `userinfo`, `avatar`, `roleinfo`, `channelinfo`, `perms`, `emojiinfo`, `clean`, `announce`, `countdown`, `todo`, `tag`, `kaiconfig` | `kai_premium.py:741-1234`, `utility_pro.py:259-426` | `lib.rs` utility handlers | 🔁 | Các handler ưu tiên dữ liệu; todo/tag/kaiconfig còn là alias cấu hình |
| `setup` (`logs.py:98`) vs `setup-logs` (`logs_center.py:192`), `logstatus`, `loginfo`, `case`, `cases` | `logs*.py` | `setuplogs`, `case`, `cases` (`lib.rs`) | 🔁 | Đã gộp setup thành `setuplogs`; case/cases có handler |
| `reload`, `loadcog`, `unloadcog` | `system.py:502-536` | `config` hot-reload | 🗑 | Không áp dụng cho binary Rust tĩnh (thay bằng hot-reload config) |
| `sync`, `shutdown`, `invite`, `sysinfo` | `system.py:232-566` | `status`, `botinfo`, `invite` | 🔁 | `sync` được thực thi khi khởi động; `shutdown` chỉ Owner qua quy trình vận hành |
