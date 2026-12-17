# Danh mục lệnh KaiAI

> File này được **sinh tự động** từ `default_commands()` và được test kiểm tra.
> Cập nhật bằng: `UPDATE_DOCS=1 cargo test -p kai-discord catalog_matches_docs`.

Tổng cộng **153** lệnh. Dùng prefix (`!`, `.`, `?`) hoặc slash `/`. Gõ `!help` để xem hướng dẫn trong Discord.

## admin (16)
- `admin` — Administrative controls *(chỉ trong server)*
- `ban` — Ban a member from the server. *(chỉ trong server)*
- `cases` — List recent moderation cases in this server. *(chỉ trong server)*
- `clean` — Dọn tin nhắn gần đây (mặc định 10, tối đa 100). *(chỉ trong server)*
- `delwarn` — Delete a moderation warning by case ID. *(chỉ trong server)*
- `kick` — Kick a member from the server. *(chỉ trong server)*
- `lock` — Lock the current channel for @everyone. *(chỉ trong server)*
- `mute` — Timeout a member for a number of minutes. *(chỉ trong server)*
- `nuke` — Xóa và tạo lại kênh hiện tại (cần xác nhận trong 60 giây). *(chỉ trong server)*
- `purge` — Bulk delete recent messages in this channel. *(chỉ trong server)*
- `slowmode` — Set channel slowmode delay in seconds. *(chỉ trong server)*
- `unban` — Unban a user by ID. *(chỉ trong server)*
- `unlock` — Unlock the current channel for @everyone. *(chỉ trong server)*
- `unmute` — Remove timeout from a member. *(chỉ trong server)*
- `warn` — Warn a member and record a moderation case. *(chỉ trong server)*
- `warnings` — List moderation warnings for a member. *(chỉ trong server)*

## ai (19)
- `ai` — AI chat and assistant actions
- `aimemory` — Inspect your private saved AI memory
- `chaykehoach` — Dry-run or explicitly execute one of your plans
- `chaylich` — Run one of your AI schedules immediately
- `clearai` — Clear your saved AI conversation history
- `danhsachlich` — List your enabled AI schedules
- `datlich` — Schedule an AI plan to run automatically
- `duyety` — List your pending AI actions
- `forget` — Clear your saved AI conversation history
- `huykehoach` — Cancel one of your pending AI plans
- `huylich` — Cancel one of your AI schedules
- `huyxacnhan` — Cancel one or all of your pending AI actions
- `kehoach` — List your pending AI plans
- `menu` — Show AI commands and features
- `mood` — Choose your personal AI response style
- `stats` — Show your saved AI memory statistics
- `taoanh` — Generate an image from a prompt using OpenAI Images
- `xacnhan` — Confirm one of your pending AI actions
- `xemkehoach` — Inspect one of your pending AI plans

## business (33)
- `bannpc` — Sell company shares to the company treasury NPC.
- `baocaocty` — View a company financial report.
- `baotri` — Remove an employee from a company roster.
- `bautich` — Vote for a shareholder to chair the company board.
- `chonnganh` — Set a company's industry.
- `chuonhhdt` — View the company board chair and leading shareholders.
- `cpuudai` — Buy preferred shares using your wallet.
- `ctyban` — Sell company ownership to another user.
- `ctycotuc` — Distribute company cash to its shareholders.
- `ctydautu` — Invest wallet funds in newly issued company shares.
- `ctyinfo` — View company ownership, share price, cash, and holders.
- `ctytao` — Create a company using wallet funds as its initial capital.
- `ctytongquan` — View a company's capital, staff, and financial overview.
- `danhchicpuudai` — List a company's preferred shareholders.
- `danhsachesop` — List employee ESOP grants.
- `datgiacp` — Place a bid secured by wallet escrow.
- `dsdatgia` — List active bids.
- `dshopdong` — View a company's service contract.
- `esop` — Grant new shares to an active company employee.
- `giacpcty` — View listed-company price and financial summary.
- `hopdong` — Buy a seven-day company service contract.
- `huygia` — Cancel the latest active bid and reclaim escrow.
- `lamvieccty` — Run a company's daily revenue, payroll, tax, and repricing cycle.
- `nganhnghe` — List supported company industries.
- `nhanviencty` — List a company's staff and salaries.
- `niemyet` — List an eligible company on the market.
- `nocty` — View a company's debt.
- `phasan` — Check bankruptcy status and liquidate eligible companies.
- `sapnha` — Buy another company's shares and attempt a takeover.
- `thuedailai` — Explain the savings-interest tax rule.
- `trannocty` — Repay company debt from the chair's wallet.
- `tuyennv` — Hire a company employee and pay the signing bonus.
- `vaycty` — Borrow from the system pool for a company.

## career (8)
- `hoso` — View your comprehensive career CV, degree, salary, and reputation.
- `nghiviec` — Resign from current job.
- `nhaphoc` — Enroll in an academic degree program (bachelor, master, doctor).
- `thangchuc` — Seek career promotion to the next tier.
- `totnghiep` — Graduate and receive your official degree after studying.
- `truonghoc` — Check education status, degree catalog, and tuition fees.
- `ungtuyen` — Apply for an open career profession matching your degree.
- `vieclam` — Browse job board and career profession requirements.

## economy (24)
- `baucua` — Play Bầu Cua (up to 4x). Usage: baucua <amount> <bau/cua/tom/ca/ga/nai>
- `blackjack` — Chơi Blackjack bằng tiền ví.
- `bongda` — Dự đoán bóng đá có cược bằng tiền ví.
- `cash` — View wallet and bank balances for yourself or a member.
- `chanle` — Play Chẵn Lẻ (1-100, 1.92x). Usage: chanle <amount> <chan/le>
- `coinflip` — Flip a coin (1.90x). Usage: coinflip <amount> <ngua/sap>
- `crime` — Thực hiện phi vụ trộm cắp có rủi ro.
- `daily` — Claim daily reward (24h cooldown, streak bonus).
- `dep` — Move wallet funds into your bank.
- `dice` — Roll dice 1v1 against KaiAI (2.0x). Usage: dice <amount>
- `duangua` — Đua ngựa có cược bằng tiền ví.
- `economy` — Economy overview
- `fish` — Câu cá và nhận thưởng.
- `gamestats` — View your personal game statistics, win rate, and net profit.
- `mine` — Đào mỏ và nhận tài nguyên/tiền.
- `pay` — Transfer wallet funds to another member.
- `roulette` — Chơi roulette bằng tiền ví.
- `rps` — Play Rock-Paper-Scissors (1.95x). Usage: rps <amount> <keo/bua/bao>
- `slots` — Spin Kai Slots (up to 15x). Usage: slots <amount>
- `taixiu` — Play Tài Xỉu (3 dice, 1.92x). Usage: taixiu <amount> <tai/xiu>
- `top` — Leaderboard of top wealthiest members on the server.
- `topgame` — Leaderboard of top game profit earners.
- `with` — Move bank funds into your wallet.
- `work` — Work a shift for income (15m cooldown).

## love (1)
- `love` — Love & marriage system (profile, marry, divorce, daily, work, date, top).

## ops (1)
- `diagnostics` — System health and diagnostics

## profile (1)
- `profile` — User profile summary

## realworld (8)
- `an` — Eat meals to recover health, energy, and reputation (max 3/day).
- `giatham` — Check today's real grocery and market prices.
- `laisuat` — View bank term savings deposit interest rates catalog.
- `moso` — Open a term savings account (1m to 36m) to earn bank interest.
- `muadi` — Buy groceries or necessities into your pantry.
- `rutso` — Withdraw and settle a term savings account with accrued interest.
- `socuatoi` — List all active savings accounts owned by you.
- `tudon` — Inspect items stored in your food pantry and expiration dates.

## system (2)
- `backup` — Tạo bản sao lưu SQLite trực tuyến và kiểm tra toàn vẹn
- `jobs` — Xem trạng thái hàng đợi scheduler nền

## utility (40)
- `8ball` — Ask the magic 8-ball a question.
- `afk` — Set or clear your AFK status.
- `announce` — Gửi thông báo chuẩn.
- `avatar` — Xem avatar người dùng.
- `botinfo` — Show detailed information about KaiAI.
- `channelinfo` — Xem thông tin kênh.
- `choose` — Choose randomly between options separated by | or comma.
- `color` — Inspect a six-digit HEX color.
- `countdown` — Bắt đầu đếm ngược.
- `embed` — Create a clean formatted embed message.
- `emojiinfo` — Xem thông tin emoji.
- `giveaway` — Tạo giveaway, ghi danh và chọn người thắng công bằng.
- `gjoin` — Tham gia giveaway đang diễn ra: gjoin <id>.
- `health` — Check database, AI provider, and runtime health.
- `help` — List Rust command handlers or inspect one command.
- `id` — Show your Discord user ID or a mentioned member's ID.
- `invite` — Show the bot invite link with limited permissions.
- `inviteinfo` — Parse an invite code without joining or fetching it.
- `levels` — Xem bảng xếp hạng cấp độ.
- `math` — Safely evaluate a bounded arithmetic expression.
- `perms` — Kiểm tra quyền.
- `ping` — Confirm that the Rust runtime is responding.
- `poll` — Create a quick poll (question | option1 | option2).
- `random` — Choose a random integer from a bounded range.
- `rank` — Xem cấp độ và kinh nghiệm.
- `remind` — Tạo nhắc nhở bền vững qua scheduler.
- `reset` — Reset tài khoản bằng xác nhận hai nút, có lịch sử và cooldown
- `resetinfo` — Admin xem lịch sử reset của người dùng.
- `restore` — Khôi phục database từ bản sao lưu bằng xác nhận hai bước.
- `roleinfo` — Xem thông tin vai trò.
- `roll` — Roll dice in NdM format (e.g. 2d6).
- `say` — Make the bot repeat a message.
- `serverinfo` — Xem thông tin server.
- `status` — Show Rust runtime status and registered command counts.
- `suggest` — Gửi đề xuất (admin dùng `suggest list` để xem).
- `ticketclose` — Đóng ticket hiện tại (chủ ticket hoặc admin).
- `ticketsetup` — Mở ticket hỗ trợ riêng tư: ticketsetup [chủ đề].
- `timestamp` — Convert an ISO 8601 date to a Discord timestamp.
- `uptime` — Show how long the Rust runtime has been running.
- `userinfo` — Xem thông tin người dùng.
