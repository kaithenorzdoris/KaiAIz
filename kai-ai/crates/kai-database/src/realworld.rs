use crate::repositories::AtomicBalanceRepository;
use anyhow::{anyhow, Result};
use chrono::Utc;
use sqlx::{FromRow, SqlitePool};

pub const MARKET_CATALOG: &[(&str, &str, &str, i64, i64)] = &[
    (
        "gao_st25",
        "Gạo ST25 Thượng Hạng (5kg)",
        "Lương thực",
        180_000,
        30,
    ),
    (
        "mi_tom",
        "Thùng Mì Tôm Hảo Hảo (30 gói)",
        "Lương thực",
        130_000,
        60,
    ),
    (
        "trung_ga",
        "Trứng Gà Ta (Vỉ 10 quả)",
        "Thực phẩm",
        35_000,
        14,
    ),
    ("thit_bo", "Thịt Bò Tươi (1kg)", "Thực phẩm", 280_000, 5),
    ("thit_heo", "Thịt Ba Chỉ Heo (1kg)", "Thực phẩm", 140_000, 5),
    (
        "rau_dalat",
        "Rau Củ Tươi Đà Lạt (combo 2kg)",
        "Rau quả",
        45_000,
        7,
    ),
    ("pho_bo", "Tô Phở Bò Tái Nạm Đặc Biệt", "Món ăn", 65_000, 1),
    ("com_tam", "Dĩa Cơm Tấm Sườn Bì Chả", "Món ăn", 55_000, 1),
    ("banh_mi", "Ổ Bánh Mì Thịt Nướng Giòn", "Món ăn", 25_000, 1),
    ("ca_phe", "Ly Cà Phê Sữa Đá Sài Gòn", "Đồ uống", 25_000, 1),
    (
        "tra_sua",
        "Trà Sữa Trân Châu Đường Đen",
        "Đồ uống",
        45_000,
        1,
    ),
    (
        "nuoc_khoang",
        "Thùng Nước Khoáng Lavie (24 chai)",
        "Đồ uống",
        110_000,
        180,
    ),
];

pub const SAVINGS_PLANS: &[(&str, &str, i64, f64)] = &[
    ("1m", "Tiết Kiệm 1 Tháng", 30, 0.045),     // 4.5%/year
    ("3m", "Tiết Kiệm 3 Tháng", 90, 0.052),     // 5.2%/year
    ("6m", "Tiết Kiệm 6 Tháng", 180, 0.062),    // 6.2%/year
    ("12m", "Tiết Kiệm 12 Tháng", 365, 0.075),  // 7.5%/year
    ("24m", "Tiết Kiệm 24 Tháng", 730, 0.082),  // 8.2%/year
    ("36m", "Tiết Kiệm 36 Tháng", 1095, 0.088), // 8.8%/year
];

#[derive(Debug, Clone, FromRow, PartialEq)]
pub struct PantryItemRow {
    pub id: i64,
    pub user_id: i64,
    pub item_key: String,
    pub name: String,
    pub quantity: i64,
    pub expires_at: f64,
}

#[derive(Debug, Clone, FromRow, PartialEq)]
pub struct SavingsAccountRow {
    pub id: i64,
    pub user_id: i64,
    pub plan_key: String,
    pub plan_name: String,
    pub principal: i64,
    pub interest_rate: f64,
    pub term_days: i64,
    pub started_at: f64,
    pub matures_at: f64,
    pub is_closed: i64,
}

#[derive(Debug, Clone, FromRow, PartialEq)]
pub struct UserLifeRow {
    pub user_id: i64,
    pub health: i64,
    pub energy: i64,
    pub meals_today: i64,
    pub last_meal_day: f64,
}

#[derive(Debug, Clone)]
pub struct RealWorldRepository {
    pool: SqlitePool,
}

impl RealWorldRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_pantry (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                item_key TEXT NOT NULL,
                name TEXT NOT NULL,
                quantity INTEGER NOT NULL DEFAULT 1,
                expires_at REAL NOT NULL
            );",
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_savings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                plan_key TEXT NOT NULL,
                plan_name TEXT NOT NULL,
                principal INTEGER NOT NULL,
                interest_rate REAL NOT NULL,
                term_days INTEGER NOT NULL,
                started_at REAL NOT NULL,
                matures_at REAL NOT NULL,
                is_closed INTEGER NOT NULL DEFAULT 0
            );",
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_life (
                user_id INTEGER PRIMARY KEY,
                health INTEGER NOT NULL DEFAULT 100,
                energy INTEGER NOT NULL DEFAULT 100,
                meals_today INTEGER NOT NULL DEFAULT 0,
                last_meal_day REAL NOT NULL DEFAULT 0
            );",
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn buy_market_item(
        &self,
        user_id: i64,
        item_key: &str,
        quantity: i64,
    ) -> Result<(String, i64, i64)> {
        if quantity <= 0 {
            return Err(anyhow!("Số lượng phải lớn hơn 0."));
        }
        self.ensure_schema().await?;

        let item = MARKET_CATALOG
            .iter()
            .find(|(k, _, _, _, _)| k.eq_ignore_ascii_case(item_key))
            .ok_or_else(|| {
                anyhow!("Món hàng không tồn tại trên chợ. Dùng `!giatham` để xem danh mục.")
            })?;

        let (key, name, _, price, shelf_life_days) = *item;
        let total_cost = price
            .checked_mul(quantity)
            .ok_or_else(|| anyhow!("Số lượng quá lớn."))?;

        let now_sec = Utc::now().timestamp() as f64;
        let expires_at = now_sec + (shelf_life_days * 86_400) as f64;

        let mut tx = self.pool.begin().await?;

        let current_balance: i64 =
            sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;

        if current_balance < total_cost {
            tx.rollback().await?;
            return Err(anyhow!(
                "Ví không đủ tiền: Cần {total_cost} VNĐ, hiện có {current_balance} VNĐ."
            ));
        }

        let (new_balance, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            -total_cost,
            "realworld_buy",
            item_key,
            Some(&format!("realworld-buy-{user_id}-{item_key}-{now_sec}")),
        )
        .await?;

        // Add to pantry
        let existing: Option<(i64, i64)> = sqlx::query_as(
            "SELECT id, quantity FROM user_pantry WHERE user_id = ? AND item_key = ? AND expires_at > ?",
        )
        .bind(user_id)
        .bind(key)
        .bind(now_sec)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some((pantry_id, curr_qty)) = existing {
            sqlx::query("UPDATE user_pantry SET quantity = ? WHERE id = ?")
                .bind(curr_qty + quantity)
                .bind(pantry_id)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query(
                "INSERT INTO user_pantry (user_id, item_key, name, quantity, expires_at)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(user_id)
            .bind(key)
            .bind(name)
            .bind(quantity)
            .bind(expires_at)
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            "INSERT INTO transactions (user_id, kind, amount, balance_after, created_at, note)
             VALUES (?, 'market_buy', ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(-total_cost)
        .bind(new_balance)
        .bind(now_sec)
        .bind(format!("Mua chợ: {quantity}x {name}"))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok((name.to_string(), total_cost, new_balance))
    }

    pub async fn get_pantry(&self, user_id: i64) -> Result<Vec<PantryItemRow>> {
        self.ensure_schema().await?;
        let now_sec = Utc::now().timestamp() as f64;

        let items = sqlx::query_as::<_, PantryItemRow>(
            "SELECT id, user_id, item_key, name, quantity, expires_at
             FROM user_pantry WHERE user_id = ? AND quantity > 0 AND expires_at > ?
             ORDER BY expires_at ASC",
        )
        .bind(user_id)
        .bind(now_sec)
        .fetch_all(&self.pool)
        .await?;

        Ok(items)
    }

    pub async fn eat(&self, user_id: i64, item_key: &str) -> Result<(String, i64, i64)> {
        self.ensure_schema().await?;
        let now_sec = Utc::now().timestamp() as f64;

        let mut tx = self.pool.begin().await?;

        sqlx::query("INSERT OR IGNORE INTO user_life (user_id) VALUES (?)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        let mut life = sqlx::query_as::<_, UserLifeRow>(
            "SELECT user_id, health, energy, meals_today, last_meal_day FROM user_life WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;

        if (now_sec - life.last_meal_day) >= 86_400.0 {
            life.meals_today = 0;
        }

        if life.meals_today >= 3 {
            tx.rollback().await?;
            return Err(anyhow!("Bạn đã ăn đủ 3 bữa hôm nay rồi! Đừng ăn quá no."));
        }

        let pantry_item: Option<PantryItemRow> = sqlx::query_as(
            "SELECT id, user_id, item_key, name, quantity, expires_at
             FROM user_pantry WHERE user_id = ? AND item_key = ? AND quantity > 0 AND expires_at > ?
             LIMIT 1",
        )
        .bind(user_id)
        .bind(item_key)
        .bind(now_sec)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(item) = pantry_item else {
            tx.rollback().await?;
            return Err(anyhow!(
                "Không tìm thấy món đồ ăn này trong tủ đồ hoặc đã hết hạn!"
            ));
        };

        if item.quantity > 1 {
            sqlx::query("UPDATE user_pantry SET quantity = quantity - 1 WHERE id = ?")
                .bind(item.id)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("DELETE FROM user_pantry WHERE id = ?")
                .bind(item.id)
                .execute(&mut *tx)
                .await?;
        }

        let new_health = (life.health + 20).min(100);
        let new_energy = (life.energy + 30).min(100);
        let new_meals = life.meals_today + 1;

        sqlx::query(
            "UPDATE user_life
             SET health = ?, energy = ?, meals_today = ?, last_meal_day = ?
             WHERE user_id = ?",
        )
        .bind(new_health)
        .bind(new_energy)
        .bind(new_meals)
        .bind(now_sec)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok((item.name, new_health, new_energy))
    }

    pub async fn open_savings(
        &self,
        user_id: i64,
        plan_key: &str,
        principal: i64,
    ) -> Result<SavingsAccountRow> {
        if principal < 1_000_000 {
            return Err(anyhow!("Số tiền gửi tiết kiệm tối thiểu là 1,000,000 VNĐ."));
        }
        self.ensure_schema().await?;

        let plan = SAVINGS_PLANS
            .iter()
            .find(|(k, _, _, _)| k.eq_ignore_ascii_case(plan_key))
            .ok_or_else(|| {
                anyhow!("Kỳ hạn không hợp lệ. Các kỳ hạn: 1m, 3m, 6m, 12m, 24m, 36m.")
            })?;

        let (key, name, term_days, rate) = *plan;
        let now_sec = Utc::now().timestamp() as f64;
        let matures_at = now_sec + (term_days * 86_400) as f64;

        let mut tx = self.pool.begin().await?;

        let current_balance: i64 =
            sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;

        if current_balance < principal {
            tx.rollback().await?;
            return Err(anyhow!(
                "Ví không đủ tiền: Cần {principal} VNĐ, hiện có {current_balance} VNĐ."
            ));
        }

        let (new_balance, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            -principal,
            "savings_open",
            "Mở sổ tiết kiệm",
            Some(&format!("savings-open-{user_id}-{now_sec}-{principal}")),
        )
        .await?;

        let res = sqlx::query(
            "INSERT INTO user_savings (user_id, plan_key, plan_name, principal, interest_rate, term_days, started_at, matures_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(key)
        .bind(name)
        .bind(principal)
        .bind(rate)
        .bind(term_days)
        .bind(now_sec)
        .bind(matures_at)
        .execute(&mut *tx)
        .await?;

        let inserted_id = res.last_insert_rowid();

        sqlx::query(
            "INSERT INTO transactions (user_id, kind, amount, balance_after, created_at, note)
             VALUES (?, 'savings_open', ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(-principal)
        .bind(new_balance)
        .bind(now_sec)
        .bind(format!("Gửi tiết kiệm: {name} #{inserted_id}"))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(SavingsAccountRow {
            id: inserted_id,
            user_id,
            plan_key: key.to_string(),
            plan_name: name.to_string(),
            principal,
            interest_rate: rate,
            term_days,
            started_at: now_sec,
            matures_at,
            is_closed: 0,
        })
    }

    pub async fn list_user_savings(&self, user_id: i64) -> Result<Vec<SavingsAccountRow>> {
        self.ensure_schema().await?;
        let list = sqlx::query_as::<_, SavingsAccountRow>(
            "SELECT id, user_id, plan_key, plan_name, principal, interest_rate, term_days, started_at, matures_at, is_closed
             FROM user_savings WHERE user_id = ? AND is_closed = 0
             ORDER BY id DESC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(list)
    }

    pub async fn withdraw_savings(
        &self,
        user_id: i64,
        savings_id: i64,
    ) -> Result<(i64, i64, i64, bool)> {
        self.ensure_schema().await?;
        let now_sec = Utc::now().timestamp() as f64;

        let mut tx = self.pool.begin().await?;

        let account = sqlx::query_as::<_, SavingsAccountRow>(
            "SELECT id, user_id, plan_key, plan_name, principal, interest_rate, term_days, started_at, matures_at, is_closed
             FROM user_savings WHERE id = ? AND user_id = ? AND is_closed = 0",
        )
        .bind(savings_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(acc) = account else {
            tx.rollback().await?;
            return Err(anyhow!(
                "Không tìm thấy sổ tiết kiệm #{savings_id} hoặc sổ đã tất toán."
            ));
        };

        let is_matured = now_sec >= acc.matures_at;
        let elapsed_days = ((now_sec - acc.started_at) / 86_400.0).floor().max(1.0) as i128;

        // If matured -> full rate in basis points; if early -> demand rate 50 bps (0.5%/year).
        let rate_bps: i128 = if is_matured {
            (acc.interest_rate * 10_000.0).round().max(0.0) as i128
        } else {
            50
        };

        let interest = ((acc.principal as i128) * rate_bps * elapsed_days / (10_000 * 365)) as i64;
        let total_payout = acc.principal + interest;

        sqlx::query("UPDATE user_savings SET is_closed = 1 WHERE id = ?")
            .bind(acc.id)
            .execute(&mut *tx)
            .await?;

        let now = Utc::now().timestamp();
        AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            total_payout,
            "savings_withdraw",
            "Rút sổ tiết kiệm",
            Some(&format!("savings-withdraw-{user_id}-{}-{now}", acc.id)),
        )
        .await?;

        let new_balance: i64 = sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;

        sqlx::query(
            "INSERT INTO transactions (user_id, kind, amount, balance_after, created_at, note)
             VALUES (?, 'savings_withdraw', ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(total_payout)
        .bind(new_balance)
        .bind(now_sec)
        .bind(format!(
            "Tất toán sổ tiết kiệm #{savings_id} (gốc: {}, lãi: {})",
            acc.principal, interest
        ))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok((acc.principal, interest, total_payout, is_matured))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_sqlite_db;

    #[tokio::test]
    async fn pantry_buy_and_eat_flow() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = RealWorldRepository::new(pool.clone());
        repo.ensure_schema().await.unwrap();

        sqlx::query(
            "CREATE TABLE users (user_id INTEGER PRIMARY KEY, balance INTEGER, bank INTEGER);",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("CREATE TABLE transactions (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER, kind TEXT, amount INTEGER, balance_after INTEGER, created_at REAL, note TEXT);")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users (user_id, balance, bank) VALUES (555, 1000000, 0)")
            .execute(&pool)
            .await
            .unwrap();

        let (name, cost, balance_after) = repo.buy_market_item(555, "gao_st25", 2).await.unwrap();
        assert_eq!(cost, 360_000);
        assert_eq!(balance_after, 640_000);
        assert!(name.contains("Gạo ST25"));

        let pantry = repo.get_pantry(555).await.unwrap();
        assert_eq!(pantry.len(), 1);
        assert_eq!(pantry[0].quantity, 2);

        let (ate_name, hp, energy) = repo.eat(555, "gao_st25").await.unwrap();
        assert!(ate_name.contains("Gạo ST25"));
        assert_eq!(hp, 100);
        assert_eq!(energy, 100);

        let updated_pantry = repo.get_pantry(555).await.unwrap();
        assert_eq!(updated_pantry[0].quantity, 1);
    }

    #[tokio::test]
    async fn savings_open_and_early_withdrawal() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = RealWorldRepository::new(pool.clone());
        repo.ensure_schema().await.unwrap();

        sqlx::query(
            "CREATE TABLE users (user_id INTEGER PRIMARY KEY, balance INTEGER, bank INTEGER);",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("CREATE TABLE transactions (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER, kind TEXT, amount INTEGER, balance_after INTEGER, created_at REAL, note TEXT);")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users (user_id, balance, bank) VALUES (666, 10000000, 0)")
            .execute(&pool)
            .await
            .unwrap();

        let acc = repo.open_savings(666, "6m", 5_000_000).await.unwrap();
        assert_eq!(acc.principal, 5_000_000);
        assert_eq!(acc.term_days, 180);

        let (principal, _interest, payout, is_matured) =
            repo.withdraw_savings(666, acc.id).await.unwrap();
        assert_eq!(principal, 5_000_000);
        assert!(!is_matured); // Early withdraw
        assert!(payout >= principal);
    }
}
