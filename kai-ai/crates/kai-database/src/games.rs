use crate::repositories::AtomicBalanceRepository;
use anyhow::{anyhow, Result};
use chrono::Utc;
use sqlx::{FromRow, SqlitePool};

pub const DAILY_COOLDOWN_SECS: i64 = 86_400; // 24 hours
pub const DAILY_MAX_INTERVAL_SECS: i64 = 172_800; // 48 hours for streak continuation
pub const WORK_COOLDOWN_SECS: i64 = 900; // 15 minutes
pub const DAILY_BASE_REWARD: i64 = 500_000; // 500,000 VND
pub const DAILY_STREAK_BONUS: i64 = 50_000; // 50,000 VND / day of streak
pub const DAILY_MAX_REWARD: i64 = 2_500_000; // 2,500,000 VND
pub const MIN_BET: i64 = 1_000;
pub const MAX_BET: i64 = 100_000_000;

const WORK_JOBS: &[(&str, i64, i64)] = &[
    ("👨‍💻 Lập trình viên Rust", 700_000, 2_500_000),
    ("🎨 Designer", 500_000, 1_800_000),
    ("🚚 Tài xế công nghệ", 350_000, 900_000),
    ("🍜 Chủ quán phở", 300_000, 1_500_000),
    ("🧑‍🚀 Kỹ sư AI", 800_000, 3_000_000),
    ("🎮 Game Developer", 600_000, 2_200_000),
    ("📈 Chuyên viên tài chính", 400_000, 3_500_000),
    ("🛠️ Kỹ thuật viên hệ thống", 350_000, 1_000_000),
    ("🩺 Bác sĩ đa khoa", 750_000, 2_800_000),
];

const SLOT_SYMBOLS: &[&str] = &["🍒", "🍋", "🍇", "🔔", "💎", "7️⃣", "🪙"];

fn secure_random_range(min: i64, max: i64) -> i64 {
    if min >= max {
        return min;
    }
    let range = (max - min + 1) as u64;
    let mut buf = [0u8; 8];
    let _ = getrandom::getrandom(&mut buf);
    let val = u64::from_le_bytes(buf);
    min + (val % range) as i64
}

fn payout_from_f64_multiplier(bet: i64, multiplier: f64) -> i64 {
    if bet <= 0 || !multiplier.is_finite() || multiplier <= 0.0 {
        return 0;
    }
    let multiplier_bps = (multiplier * 10_000.0).floor() as i128;
    let payout = i128::from(bet).saturating_mul(multiplier_bps) / 10_000;
    if payout > i128::from(i64::MAX) {
        i64::MAX
    } else if payout < i128::from(i64::MIN) {
        i64::MIN
    } else {
        payout as i64
    }
}

#[derive(Debug, Clone, FromRow, PartialEq)]
pub struct UserGameProfile {
    pub user_id: i64,
    pub last_daily: f64,
    pub streak: i64,
    pub last_work: f64,
    pub games_played: i64,
    pub games_won: i64,
    pub total_wagered: i64,
    pub total_profit: i64,
}

#[derive(Debug, Clone)]
pub struct DailyClaimResult {
    pub success: bool,
    pub reward: i64,
    pub streak: i64,
    pub balance_after: i64,
    pub cooldown_remaining_secs: i64,
}

#[derive(Debug, Clone)]
pub struct WorkClaimResult {
    pub success: bool,
    pub reward: i64,
    pub job: String,
    pub balance_after: i64,
    pub cooldown_remaining_secs: i64,
}

#[derive(Debug, Clone)]
pub struct GameOutcome {
    pub game: String,
    pub won: bool,
    pub bet: i64,
    pub multiplier: f64,
    pub payout: i64,
    pub profit: i64,
    pub balance_after: i64,
    pub details: String,
}

#[derive(Debug, Clone)]
pub struct GamesRepository {
    pool: SqlitePool,
}

impl GamesRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_game_profiles (
                user_id INTEGER PRIMARY KEY,
                last_daily REAL NOT NULL DEFAULT 0,
                streak INTEGER NOT NULL DEFAULT 0,
                last_work REAL NOT NULL DEFAULT 0,
                games_played INTEGER NOT NULL DEFAULT 0,
                games_won INTEGER NOT NULL DEFAULT 0,
                total_wagered INTEGER NOT NULL DEFAULT 0,
                total_profit INTEGER NOT NULL DEFAULT 0
            );",
        )
        .execute(&self.pool)
        .await?;

        // Ensure users and transactions tables exist
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS users (
                user_id INTEGER PRIMARY KEY,
                balance INTEGER NOT NULL DEFAULT 0,
                bank INTEGER NOT NULL DEFAULT 0
            );",
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS transactions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                kind TEXT NOT NULL,
                amount INTEGER NOT NULL,
                balance_after INTEGER NOT NULL,
                created_at REAL NOT NULL,
                note TEXT DEFAULT ''
            );",
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn get_profile(&self, user_id: i64) -> Result<UserGameProfile> {
        let row = sqlx::query_as::<_, UserGameProfile>(
            "SELECT user_id, last_daily, streak, last_work, games_played, games_won, total_wagered, total_profit
             FROM user_game_profiles WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(profile) = row {
            Ok(profile)
        } else {
            sqlx::query("INSERT OR IGNORE INTO user_game_profiles (user_id) VALUES (?)")
                .bind(user_id)
                .execute(&self.pool)
                .await?;

            Ok(UserGameProfile {
                user_id,
                last_daily: 0.0,
                streak: 0,
                last_work: 0.0,
                games_played: 0,
                games_won: 0,
                total_wagered: 0,
                total_profit: 0,
            })
        }
    }

    pub async fn claim_daily(&self, user_id: i64) -> Result<DailyClaimResult> {
        self.ensure_schema().await?;
        let now_sec = Utc::now().timestamp() as f64;

        let mut tx = self.pool.begin().await?;

        // Ensure user exists in users table
        sqlx::query("INSERT OR IGNORE INTO users (user_id, balance, bank) VALUES (?, 0, 0)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        // Ensure user game profile
        sqlx::query("INSERT OR IGNORE INTO user_game_profiles (user_id) VALUES (?)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        let profile = sqlx::query_as::<_, UserGameProfile>(
            "SELECT user_id, last_daily, streak, last_work, games_played, games_won, total_wagered, total_profit
             FROM user_game_profiles WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;

        let elapsed = (now_sec - profile.last_daily) as i64;
        if profile.last_daily > 0.0 && elapsed < DAILY_COOLDOWN_SECS {
            let remaining = DAILY_COOLDOWN_SECS - elapsed;
            let current_balance: i64 =
                sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                    .bind(user_id)
                    .fetch_one(&mut *tx)
                    .await?;
            tx.rollback().await?;
            return Ok(DailyClaimResult {
                success: false,
                reward: 0,
                streak: profile.streak,
                balance_after: current_balance,
                cooldown_remaining_secs: remaining,
            });
        }

        let new_streak = if profile.last_daily > 0.0 && elapsed <= DAILY_MAX_INTERVAL_SECS {
            profile.streak + 1
        } else {
            1
        };

        let reward =
            (DAILY_BASE_REWARD + new_streak.min(30) * DAILY_STREAK_BONUS).min(DAILY_MAX_REWARD);

        let (balance_after, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            reward,
            "daily",
            &format!("Daily reward - streak: {new_streak}"),
            Some(&format!("daily-{user_id}-{new_streak}-{now_sec}")),
        )
        .await?;

        sqlx::query("UPDATE user_game_profiles SET last_daily = ?, streak = ? WHERE user_id = ?")
            .bind(now_sec)
            .bind(new_streak)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;

        Ok(DailyClaimResult {
            success: true,
            reward,
            streak: new_streak,
            balance_after,
            cooldown_remaining_secs: 0,
        })
    }

    pub async fn claim_work(&self, user_id: i64) -> Result<WorkClaimResult> {
        self.ensure_schema().await?;
        let now_sec = Utc::now().timestamp() as f64;

        let mut tx = self.pool.begin().await?;

        sqlx::query("INSERT OR IGNORE INTO users (user_id, balance, bank) VALUES (?, 0, 0)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("INSERT OR IGNORE INTO user_game_profiles (user_id) VALUES (?)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        let profile = sqlx::query_as::<_, UserGameProfile>(
            "SELECT user_id, last_daily, streak, last_work, games_played, games_won, total_wagered, total_profit
             FROM user_game_profiles WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;

        let elapsed = (now_sec - profile.last_work) as i64;
        if profile.last_work > 0.0 && elapsed < WORK_COOLDOWN_SECS {
            let remaining = WORK_COOLDOWN_SECS - elapsed;
            let current_balance: i64 =
                sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                    .bind(user_id)
                    .fetch_one(&mut *tx)
                    .await?;
            tx.rollback().await?;
            return Ok(WorkClaimResult {
                success: false,
                reward: 0,
                job: String::new(),
                balance_after: current_balance,
                cooldown_remaining_secs: remaining,
            });
        }

        let job_idx = secure_random_range(0, (WORK_JOBS.len() - 1) as i64) as usize;
        let (job_name, min_pay, max_pay) = WORK_JOBS[job_idx];
        let reward = secure_random_range(min_pay, max_pay);

        let (balance_after, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            reward,
            "work",
            &format!("Work reward - {job_name}"),
            Some(&format!("work-{user_id}-{now_sec}")),
        )
        .await?;

        sqlx::query("UPDATE user_game_profiles SET last_work = ? WHERE user_id = ?")
            .bind(now_sec)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;

        Ok(WorkClaimResult {
            success: true,
            reward,
            job: job_name.to_string(),
            balance_after,
            cooldown_remaining_secs: 0,
        })
    }

    pub async fn play_taixiu(&self, user_id: i64, bet: i64, choice: &str) -> Result<GameOutcome> {
        let choice_upper = choice.trim().to_uppercase();
        let is_tai = choice_upper == "TAI" || choice_upper == "TÀI" || choice_upper == "T";
        let is_xiu = choice_upper == "XIU" || choice_upper == "XỈU" || choice_upper == "X";

        if !is_tai && !is_xiu {
            return Err(anyhow!(
                "Lựa chọn không hợp lệ: Vui lòng chọn TÀI hoặc XỈU."
            ));
        }

        let d1 = secure_random_range(1, 6);
        let d2 = secure_random_range(1, 6);
        let d3 = secure_random_range(1, 6);
        let total = d1 + d2 + d3;
        let result_str = if total >= 11 { "TÀI" } else { "XỈU" };
        let won = (is_tai && result_str == "TÀI") || (is_xiu && result_str == "XỈU");
        let multiplier = 1.92;
        let details = format!("🎲 {d1} • {d2} • {d3} = **{total}** → **{result_str}**");

        self.settle_bet(user_id, "Tài Xỉu", bet, multiplier, won, details)
            .await
    }

    pub async fn play_chanle(&self, user_id: i64, bet: i64, choice: &str) -> Result<GameOutcome> {
        let choice_upper = choice.trim().to_uppercase();
        let is_chan = choice_upper == "CHAN" || choice_upper == "CHẴN" || choice_upper == "C";
        let is_le = choice_upper == "LE" || choice_upper == "LẺ" || choice_upper == "L";

        if !is_chan && !is_le {
            return Err(anyhow!(
                "Lựa chọn không hợp lệ: Vui lòng chọn CHẴN hoặc LẺ."
            ));
        }

        let num = secure_random_range(1, 100);
        let result_str = if num % 2 == 0 { "CHẴN" } else { "LẺ" };
        let won = (is_chan && result_str == "CHẴN") || (is_le && result_str == "LẺ");
        let multiplier = 1.92;
        let details = format!("🔢 Số bí mật: **{num}** → **{result_str}**");

        self.settle_bet(user_id, "Chẵn Lẻ", bet, multiplier, won, details)
            .await
    }

    pub async fn play_coinflip(&self, user_id: i64, bet: i64, choice: &str) -> Result<GameOutcome> {
        let choice_upper = choice.trim().to_uppercase();
        let is_ngua = choice_upper == "NGUA"
            || choice_upper == "NGỬA"
            || choice_upper == "HEADS"
            || choice_upper == "H";
        let is_sap = choice_upper == "SAP"
            || choice_upper == "SẤP"
            || choice_upper == "TAILS"
            || choice_upper == "S";

        if !is_ngua && !is_sap {
            return Err(anyhow!(
                "Lựa chọn không hợp lệ: Vui lòng chọn NGỬA hoặc SẤP."
            ));
        }

        let roll = secure_random_range(1, 2);
        let result_str = if roll == 1 { "NGỬA" } else { "SẤP" };
        let won = (is_ngua && result_str == "NGỬA") || (is_sap && result_str == "SẤP");
        let multiplier = 1.90;
        let details = format!("🪙 Đồng xu rơi: **{result_str}**");

        self.settle_bet(user_id, "Đồng Xu", bet, multiplier, won, details)
            .await
    }

    pub async fn play_dice(&self, user_id: i64, bet: i64) -> Result<GameOutcome> {
        let user_roll = secure_random_range(1, 6);
        let bot_roll = secure_random_range(1, 6);

        if user_roll > bot_roll {
            let details = format!(
                "🎲 Bạn lắc **{user_roll}** 🆚 KaiAI lắc **{bot_roll}** → 🎉 **BẠN THẮNG**!"
            );
            self.settle_bet(user_id, "Xúc Xắc", bet, 2.0, true, details)
                .await
        } else if user_roll == bot_roll {
            let details = format!(
                "🎲 Bạn lắc **{user_roll}** 🆚 KaiAI lắc **{bot_roll}** → 🤝 **HÒA** (hoàn tiền)!"
            );
            self.settle_bet(user_id, "Xúc Xắc", bet, 1.0, true, details)
                .await
        } else {
            let details = format!(
                "🎲 Bạn lắc **{user_roll}** 🆚 KaiAI lắc **{bot_roll}** → 💸 **BẠN THUA**!"
            );
            self.settle_bet(user_id, "Xúc Xắc", bet, 0.0, false, details)
                .await
        }
    }

    pub async fn play_slots(&self, user_id: i64, bet: i64) -> Result<GameOutcome> {
        let s1 = SLOT_SYMBOLS[secure_random_range(0, (SLOT_SYMBOLS.len() - 1) as i64) as usize];
        let s2 = SLOT_SYMBOLS[secure_random_range(0, (SLOT_SYMBOLS.len() - 1) as i64) as usize];
        let s3 = SLOT_SYMBOLS[secure_random_range(0, (SLOT_SYMBOLS.len() - 1) as i64) as usize];

        let (multiplier, won) = if s1 == "7️⃣" && s2 == "7️⃣" && s3 == "7️⃣" {
            (15.0, true)
        } else if s1 == s2 && s2 == s3 {
            (8.0, true)
        } else if s1 == s2 || s2 == s3 || s1 == s3 {
            (2.0, true)
        } else if s1 == "💎" || s2 == "💎" || s3 == "💎" {
            (1.0, true)
        } else {
            (0.0, false)
        };

        let details = format!("🎰 [ {s1} | {s2} | {s3} ] (Hệ số: x{multiplier})");
        self.settle_bet(user_id, "Slots", bet, multiplier, won, details)
            .await
    }

    pub async fn play_baucua(&self, user_id: i64, bet: i64, choice: &str) -> Result<GameOutcome> {
        let normalized = choice.trim().to_lowercase();
        let target = match normalized.as_str() {
            "bau" | "bầu" => ("bau", "🍐 Bầu"),
            "cua" => ("cua", "🦀 Cua"),
            "tom" | "tôm" => ("tom", "🦐 Tôm"),
            "ca" | "cá" => ("ca", "🐟 Cá"),
            "ga" | "gà" => ("ga", "🐓 Gà"),
            "nai" => ("nai", "🦌 Nai"),
            _ => {
                return Err(anyhow!(
                    "Lựa chọn không hợp lệ: Chọn một trong `bau`, `cua`, `tom`, `ca`, `ga`, `nai`."
                ))
            }
        };
        const FACES: &[(&str, &str)] = &[
            ("bau", "🍐 Bầu"),
            ("cua", "🦀 Cua"),
            ("tom", "🦐 Tôm"),
            ("ca", "🐟 Cá"),
            ("ga", "🐓 Gà"),
            ("nai", "🦌 Nai"),
        ];
        let d1 = FACES[secure_random_range(0, 5) as usize];
        let d2 = FACES[secure_random_range(0, 5) as usize];
        let d3 = FACES[secure_random_range(0, 5) as usize];
        let matches = [d1.0, d2.0, d3.0]
            .into_iter()
            .filter(|face| *face == target.0)
            .count() as i64;
        let multiplier = if matches > 0 {
            (matches + 1) as f64
        } else {
            0.0
        };
        let won = matches > 0;
        let details = format!(
            "🎲 [ {} | {} | {} ] — Chọn **{}** (trúng **{matches}** mặt)",
            d1.1, d2.1, d3.1, target.1
        );
        self.settle_bet(user_id, "Bầu Cua", bet, multiplier, won, details)
            .await
    }

    pub async fn play_rps(&self, user_id: i64, bet: i64, choice: &str) -> Result<GameOutcome> {
        let normalized = choice.trim().to_lowercase();
        let player = match normalized.as_str() {
            "keo" | "kéo" | "scissors" => 0,
            "bua" | "búa" | "rock" => 1,
            "bao" | "paper" => 2,
            _ => {
                return Err(anyhow!(
                    "Lựa chọn không hợp lệ: Chọn `keo`, `bua` hoặc `bao`."
                ))
            }
        };
        const LABELS: &[&str] = &["✌️ Kéo", "✊ Búa", "✋ Bao"];
        let bot = secure_random_range(0, 2) as usize;
        let (multiplier, won, verdict) = if player == bot {
            (1.0, true, "🤝 **HÒA** (hoàn tiền)")
        } else if (player == 0 && bot == 2)
            || (player == 1 && bot == 0)
            || (player == 2 && bot == 1)
        {
            (1.95, true, "🎉 **BẠN THẮNG**")
        } else {
            (0.0, false, "💸 **BẠN THUA**")
        };
        let details = format!(
            "Bạn ra **{}** 🆚 KaiAI ra **{}** → {verdict}",
            LABELS[player], LABELS[bot]
        );
        self.settle_bet(user_id, "Oẳn Tù Tì", bet, multiplier, won, details)
            .await
    }

    pub async fn play_blackjack(&self, user_id: i64, bet: i64) -> Result<GameOutcome> {
        let mut player = secure_random_range(12, 21);
        let mut dealer = secure_random_range(13, 21);
        if player < 17 && secure_random_range(0, 1) == 1 {
            player += secure_random_range(1, 6);
        }
        if dealer < 17 && secure_random_range(0, 1) == 1 {
            dealer += secure_random_range(1, 6);
        }
        let (won, multiplier, verdict) = if player > 21 {
            (false, 0.0, "💥 **Quắc (Bust)** — Bạn thua!")
        } else if dealer > 21 || player > dealer {
            let mult = if player == 21 { 2.5 } else { 1.95 };
            (true, mult, "🎉 **Bạn thắng!**")
        } else if player == dealer {
            (true, 1.0, "🤝 **Hòa — Hoàn tiền**")
        } else {
            (false, 0.0, "💸 **Nhà cái thắng**")
        };
        let details = format!("🃏 Bạn: **{player}** | Nhà cái: **{dealer}** → {verdict}");
        self.settle_bet(user_id, "Blackjack", bet, multiplier, won, details)
            .await
    }

    pub async fn play_roulette(&self, user_id: i64, bet: i64, choice: &str) -> Result<GameOutcome> {
        let normalized = choice.trim().to_ascii_lowercase();
        let spin = secure_random_range(0, 36);
        let color = if spin == 0 {
            "xanh"
        } else if spin % 2 == 0 {
            "den"
        } else {
            "do"
        };
        let (won, multiplier) = match normalized.as_str() {
            "red" | "do" | "đỏ" => (color == "do", 1.92),
            "black" | "den" | "đen" => (color == "den", 1.92),
            "green" | "xanh" | "0" => (spin == 0, 14.0),
            "even" | "chan" | "chẵn" => (spin > 0 && spin % 2 == 0, 1.92),
            "odd" | "le" | "lẻ" => (spin % 2 == 1, 1.92),
            other => {
                let Ok(num) = other.parse::<i64>() else {
                    return Err(anyhow!(
                        "Chọn `red`/`black`/`green`/`even`/`odd` hoặc số `0..36`."
                    ));
                };
                if !(0..=36).contains(&num) {
                    return Err(anyhow!("Số roulette phải từ `0` đến `36`."));
                }
                (spin == num, 18.0)
            }
        };
        let color_label = match color {
            "do" => "🔴 Đỏ",
            "den" => "⚫ Đen",
            _ => "🟢 Xanh",
        };
        let details = format!("🎡 Quay trúng số **{spin}** ({color_label})");
        self.settle_bet(user_id, "Roulette", bet, multiplier, won, details)
            .await
    }

    pub async fn play_fish(&self, user_id: i64) -> Result<(String, i64, i64)> {
        self.ensure_schema().await?;
        let roll = secure_random_range(1, 100);
        let (fish_name, reward) = if roll <= 45 {
            ("🐟 Cá Rô", 25_000)
        } else if roll <= 80 {
            ("🐠 Cá Hồi", 65_000)
        } else if roll <= 95 {
            ("🦈 Cá Mập", 150_000)
        } else {
            ("🐋 Cá Voi Vàng", 350_000)
        };
        let balance_after = self
            .credit_activity(user_id, "fish", reward, &format!("Câu được {fish_name}"))
            .await?;
        Ok((fish_name.to_string(), reward, balance_after))
    }

    pub async fn play_mine(&self, user_id: i64) -> Result<(String, i64, i64)> {
        self.ensure_schema().await?;
        let roll = secure_random_range(1, 100);
        let (ore_name, reward) = if roll <= 50 {
            ("🪨 Quặng Sắt", 30_000)
        } else if roll <= 82 {
            ("🪙 Vàng Thô", 80_000)
        } else if roll <= 96 {
            ("💎 Kim Cương", 200_000)
        } else {
            ("✨ Tinh Thể Cổ Đại", 450_000)
        };
        let balance_after = self
            .credit_activity(user_id, "mine", reward, &format!("Đào được {ore_name}"))
            .await?;
        Ok((ore_name.to_string(), reward, balance_after))
    }

    pub async fn play_crime(&self, user_id: i64) -> Result<(bool, i64, i64)> {
        self.ensure_schema().await?;
        let success = secure_random_range(1, 100) <= 55;
        if success {
            let reward = secure_random_range(50_000, 180_000);
            let bal = self
                .credit_activity(user_id, "crime", reward, "Phi vụ thành công")
                .await?;
            Ok((true, reward, bal))
        } else {
            let fine = 40_000_i64;
            let mut tx = self.pool.begin().await?;
            sqlx::query("INSERT OR IGNORE INTO users(user_id, balance, bank) VALUES(?, 0, 0)")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            let current: i64 = sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;
            let actual_fine = fine.min(current.max(0));
            let now = Utc::now().timestamp();
            let (bal, _) = AtomicBalanceRepository::apply_delta(
                &mut tx,
                user_id,
                -actual_fine,
                "crime_fine",
                "Bị cảnh sát phạt",
                Some(&format!("crime-fine-{user_id}-{now}-{actual_fine}")),
            )
            .await?;
            tx.commit().await?;
            Ok((false, actual_fine, bal))
        }
    }

    async fn credit_activity(
        &self,
        user_id: i64,
        kind: &str,
        reward: i64,
        note: &str,
    ) -> Result<i64> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT OR IGNORE INTO users(user_id, balance, bank) VALUES(?, 0, 0)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        let now = Utc::now().timestamp();
        let (bal, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            reward,
            kind,
            note,
            Some(&format!("game-{kind}-{user_id}-{now}-{reward}")),
        )
        .await?;
        tx.commit().await?;
        Ok(bal)
    }

    pub async fn top_game_profit(&self, limit: i64) -> Result<Vec<UserGameProfile>> {
        self.ensure_schema().await?;
        let rows = sqlx::query_as::<_, UserGameProfile>(
            "SELECT user_id, last_daily, streak, last_work, games_played, games_won, total_wagered, total_profit
             FROM user_game_profiles
             WHERE games_played > 0
             ORDER BY total_profit DESC
             LIMIT ?",
        )
        .bind(limit.clamp(1, 25))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    async fn settle_bet(
        &self,
        user_id: i64,
        game: &str,
        bet: i64,
        multiplier: f64,
        won: bool,
        details: String,
    ) -> Result<GameOutcome> {
        if bet < MIN_BET {
            return Err(anyhow!("Số tiền cược tối thiểu là {MIN_BET} VNĐ."));
        }
        if bet > MAX_BET {
            return Err(anyhow!("Số tiền cược tối đa mỗi ván là {MAX_BET} VNĐ."));
        }

        self.ensure_schema().await?;
        let now_sec = Utc::now().timestamp() as f64;

        let mut tx = self.pool.begin().await?;

        // Ensure user exists
        sqlx::query("INSERT OR IGNORE INTO users (user_id, balance, bank) VALUES (?, 0, 0)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("INSERT OR IGNORE INTO user_game_profiles (user_id) VALUES (?)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        let current_balance: i64 =
            sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;

        if current_balance < bet {
            tx.rollback().await?;
            return Err(anyhow!(
                "Số dư ví không đủ (hiện có: {current_balance} VNĐ, cần: {bet} VNĐ). Dùng `!daily`, `!work` hoặc `!with <tiền>` từ ngân hàng."
            ));
        }

        let payout = if won {
            payout_from_f64_multiplier(bet, multiplier)
        } else {
            0
        };
        let profit = payout - bet;

        let (new_balance, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            profit,
            &format!("game:{game}"),
            &details,
            Some(&format!("game-{game}-{user_id}-{now_sec}-{bet}-{payout}")),
        )
        .await?;

        let win_increment = if profit > 0 { 1 } else { 0 };
        sqlx::query(
            "UPDATE user_game_profiles
             SET games_played = games_played + 1,
                 games_won = games_won + ?,
                 total_wagered = total_wagered + ?,
                 total_profit = total_profit + ?
             WHERE user_id = ?",
        )
        .bind(win_increment)
        .bind(bet)
        .bind(profit)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(GameOutcome {
            game: game.to_string(),
            won: profit >= 0,
            bet,
            multiplier,
            payout,
            profit,
            balance_after: new_balance,
            details,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_sqlite_db;

    #[tokio::test]
    async fn daily_claim_awards_money_and_enforces_cooldown() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = GamesRepository::new(pool);

        let res1 = repo.claim_daily(12345).await.unwrap();
        assert!(res1.success);
        assert_eq!(res1.streak, 1);
        assert_eq!(res1.reward, DAILY_BASE_REWARD + DAILY_STREAK_BONUS);
        assert_eq!(res1.balance_after, res1.reward);

        // Immediate retry should be rejected due to cooldown
        let res2 = repo.claim_daily(12345).await.unwrap();
        assert!(!res2.success);
        assert!(res2.cooldown_remaining_secs > 80_000);
        assert_eq!(res2.balance_after, res1.balance_after);
    }

    #[tokio::test]
    async fn work_claim_awards_salary_and_enforces_cooldown() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = GamesRepository::new(pool);

        let res1 = repo.claim_work(12345).await.unwrap();
        assert!(res1.success);
        assert!(res1.reward >= 300_000);
        assert!(!res1.job.is_empty());

        let res2 = repo.claim_work(12345).await.unwrap();
        assert!(!res2.success);
        assert!(res2.cooldown_remaining_secs > 0);
    }

    #[tokio::test]
    async fn bet_rejects_insufficient_balance() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = GamesRepository::new(pool);

        // User starts with 0 balance
        let err = repo.play_taixiu(999, 100_000, "tai").await;
        assert!(err.is_err());
        assert!(err.unwrap_err().to_string().contains("Số dư ví không đủ"));
    }

    #[tokio::test]
    async fn bet_settlement_is_atomic_and_tracks_stats() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = GamesRepository::new(pool.clone());
        repo.ensure_schema().await.unwrap();

        // Fund user with 1,000,000 VND
        sqlx::query("INSERT INTO users (user_id, balance, bank) VALUES (777, 1000000, 0)")
            .execute(&pool)
            .await
            .unwrap();

        let outcome = repo.play_dice(777, 100_000).await.unwrap();
        assert!(outcome.balance_after >= 900_000);

        let profile = repo.get_profile(777).await.unwrap();
        assert_eq!(profile.games_played, 1);
        assert_eq!(profile.total_wagered, 100_000);
    }
}
