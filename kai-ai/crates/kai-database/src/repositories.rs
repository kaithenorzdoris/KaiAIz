use anyhow::{anyhow, Result};
use sqlx::{FromRow, SqlitePool};

pub struct AtomicBalanceRepository;

impl AtomicBalanceRepository {
    async fn ensure_transaction_schema(conn: &mut sqlx::SqliteConnection) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS transactions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                kind TEXT NOT NULL,
                amount INTEGER NOT NULL,
                balance_after INTEGER NOT NULL,
                created_at REAL NOT NULL,
                note TEXT DEFAULT '',
                idempotency_key TEXT
            )",
        )
        .execute(&mut *conn)
        .await?;
        let has_idempotency: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('transactions') WHERE name='idempotency_key'",
        )
        .fetch_one(&mut *conn)
        .await?;
        if has_idempotency == 0 {
            sqlx::query("ALTER TABLE transactions ADD COLUMN idempotency_key TEXT")
                .execute(&mut *conn)
                .await?;
        }
        Ok(())
    }

    pub async fn apply_bank_delta(
        conn: &mut sqlx::SqliteConnection,
        user_id: i64,
        wallet_delta: i64,
        bank_delta: i64,
        kind: &str,
        note: &str,
    ) -> Result<(i64, i64)> {
        Self::ensure_transaction_schema(conn).await?;
        let (balance, bank): (i64, i64) =
            sqlx::query_as("SELECT balance, bank FROM users WHERE user_id=?")
                .bind(user_id)
                .fetch_one(&mut *conn)
                .await?;
        let next_balance = balance
            .checked_add(wallet_delta)
            .ok_or_else(|| anyhow!("Số dư ví vượt giới hạn"))?;
        let next_bank = bank
            .checked_add(bank_delta)
            .ok_or_else(|| anyhow!("Số dư ngân hàng vượt giới hạn"))?;
        if next_balance < 0 || next_bank < 0 {
            return Err(anyhow!("Số dư không được âm"));
        }
        sqlx::query("UPDATE users SET balance=?, bank=? WHERE user_id=?")
            .bind(next_balance)
            .bind(next_bank)
            .bind(user_id)
            .execute(&mut *conn)
            .await?;
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1_000.0;
        sqlx::query(
            "INSERT INTO transactions(user_id,kind,amount,balance_after,created_at,note)
             VALUES(?,?,?,?,?,?)",
        )
        .bind(user_id)
        .bind(kind)
        .bind(wallet_delta)
        .bind(next_balance)
        .bind(now)
        .bind(note)
        .execute(&mut *conn)
        .await?;
        Ok((next_balance, next_bank))
    }
    pub async fn apply_delta(
        conn: &mut sqlx::SqliteConnection,
        user_id: i64,
        delta: i64,
        kind: &str,
        note: &str,
        idempotency_key: Option<&str>,
    ) -> Result<(i64, i64)> {
        Self::ensure_transaction_schema(conn).await?;
        if let Some(key) = idempotency_key.filter(|key| !key.trim().is_empty()) {
            let existing: Option<i64> =
                sqlx::query_scalar("SELECT id FROM transactions WHERE idempotency_key=?")
                    .bind(key)
                    .fetch_optional(&mut *conn)
                    .await?;
            if existing.is_some() {
                let row: (i64, i64) =
                    sqlx::query_as("SELECT balance, bank FROM users WHERE user_id=?")
                        .bind(user_id)
                        .fetch_one(&mut *conn)
                        .await?;
                return Ok(row);
            }
        }
        let (balance, bank): (i64, i64) =
            sqlx::query_as("SELECT balance, bank FROM users WHERE user_id=?")
                .bind(user_id)
                .fetch_one(&mut *conn)
                .await?;
        let next = balance
            .checked_add(delta)
            .ok_or_else(|| anyhow!("Số dư vượt giới hạn"))?;
        if next < 0 {
            return Err(anyhow!("Số dư không đủ"));
        }
        sqlx::query("UPDATE users SET balance=? WHERE user_id=?")
            .bind(next)
            .bind(user_id)
            .execute(&mut *conn)
            .await?;
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1_000.0;
        sqlx::query(
            "INSERT INTO transactions(user_id,kind,amount,balance_after,created_at,note,idempotency_key)
             VALUES(?,?,?,?,?,?,?)",
        )
        .bind(user_id)
        .bind(kind)
        .bind(delta)
        .bind(next)
        .bind(now)
        .bind(note)
        .bind(idempotency_key)
        .execute(&mut *conn)
        .await?;
        Ok((next, bank))
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct UserBalanceRow {
    pub user_id: i64,
    pub balance: i64,
    pub bank: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct GuildRow {
    pub guild_id: i64,
    pub name: String,
    pub prefix: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserProfileRow {
    pub user_id: i64,
    pub guild_id: i64,
    pub display_name: String,
    pub xp: i64,
    pub level: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct ModWarningRow {
    pub id: i64,
    pub guild_id: i64,
    pub user_id: i64,
    pub moderator_id: i64,
    pub reason: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct LoveProfileRow {
    pub user_id: i64,
    pub partner_id: Option<i64>,
    pub love_points: i64,
    pub bio: String,
    pub baby_count: i64,
    pub last_daily: i64,
    pub last_work: i64,
    pub last_care: i64,
    pub last_date: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct AfkRow {
    pub user_id: i64,
    pub reason: String,
    pub since: i64,
}

#[derive(Debug, Clone)]
pub struct UserRepository {
    pool: SqlitePool,
}

impl UserRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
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
                note TEXT DEFAULT '',
                idempotency_key TEXT
            );",
        )
        .execute(&self.pool)
        .await?;
        let has_idempotency_col = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM pragma_table_info('transactions') WHERE name = 'idempotency_key'",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0)
            > 0;
        if !has_idempotency_col {
            sqlx::query("ALTER TABLE transactions ADD COLUMN idempotency_key TEXT")
                .execute(&self.pool)
                .await?;
        }
        sqlx::query(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_transactions_idempotency
             ON transactions(idempotency_key)
             WHERE idempotency_key IS NOT NULL;",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn ensure_user(&self, user_id: i64) -> Result<()> {
        self.ensure_schema().await?;
        sqlx::query("INSERT OR IGNORE INTO users(user_id, balance, bank) VALUES(?, 0, 0)")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn get_balance(&self, user_id: i64) -> Result<Option<UserBalanceRow>> {
        let row = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    pub async fn get_top_wealth(&self, limit: i64) -> Result<Vec<UserBalanceRow>> {
        self.ensure_schema().await?;
        let rows = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users
             ORDER BY (balance + bank) DESC LIMIT ?",
        )
        .bind(limit.clamp(1, 50))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn set_balance(&self, user_id: i64, balance: i64, bank: i64) -> Result<()> {
        self.ensure_schema().await?;
        sqlx::query("UPDATE users SET balance = ?, bank = ? WHERE user_id = ?")
            .bind(balance)
            .bind(bank)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn adjust_balance(&self, user_id: i64, delta: i64) -> Result<UserBalanceRow> {
        self.ensure_schema().await?;

        if delta == 0 {
            return self
                .get_balance(user_id)
                .await?
                .ok_or_else(|| anyhow!("user {user_id} not found"));
        }

        let mut tx = self.pool.begin().await?;
        let current = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| anyhow!("user {user_id} not found"))?;

        let next_balance = current.balance + delta;
        if next_balance < 0 {
            return Err(anyhow!(
                "insufficient funds for user {user_id}: current={}; requested_delta={}",
                current.balance,
                delta
            ));
        }

        sqlx::query("UPDATE users SET balance = ? WHERE user_id = ?")
            .bind(next_balance)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        let updated = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(updated)
    }

    pub async fn transfer_balance(
        &self,
        sender_id: i64,
        receiver_id: i64,
        amount: i64,
    ) -> Result<(UserBalanceRow, UserBalanceRow)> {
        self.transfer_balance_idempotent(sender_id, receiver_id, amount, None)
            .await
    }

    pub async fn transfer_balance_idempotent(
        &self,
        sender_id: i64,
        receiver_id: i64,
        amount: i64,
        idempotency_key: Option<&str>,
    ) -> Result<(UserBalanceRow, UserBalanceRow)> {
        self.ensure_schema().await?;

        if amount <= 0 {
            return Err(anyhow!("transfer amount must be positive"));
        }
        if sender_id == receiver_id {
            return Err(anyhow!("cannot transfer a balance to the same user"));
        }

        let clean_key = idempotency_key.map(str::trim).filter(|key| !key.is_empty());

        let mut tx = self.pool.begin().await?;
        if let Some(key) = clean_key {
            let existing = sqlx::query_scalar::<_, i64>(
                "SELECT id FROM transactions WHERE idempotency_key = ? LIMIT 1",
            )
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?;
            if existing.is_some() {
                return Err(anyhow!("duplicate transfer idempotency key: {key}"));
            }
        }
        for user_id in [sender_id, receiver_id] {
            sqlx::query("INSERT OR IGNORE INTO users(user_id, balance, bank) VALUES(?, 0, 0)")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
        }
        let sender = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(sender_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| anyhow!("user {sender_id} not found"))?;

        if sender.balance < amount {
            return Err(anyhow!(
                "insufficient funds for sender {sender_id}: has={}, needs={}",
                sender.balance,
                amount
            ));
        }

        let _ = AtomicBalanceRepository::apply_delta(
            &mut tx,
            sender_id,
            -amount,
            "transfer_out",
            &format!("to:{receiver_id}"),
            clean_key,
        )
        .await?;
        let _ = AtomicBalanceRepository::apply_delta(
            &mut tx,
            receiver_id,
            amount,
            "transfer_in",
            &format!("from:{sender_id}"),
            None,
        )
        .await?;

        let updated_sender = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(sender_id)
        .fetch_one(&mut *tx)
        .await?;
        let updated_receiver = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(receiver_id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok((updated_sender, updated_receiver))
    }

    pub async fn deposit_to_bank(&self, user_id: i64, amount: i64) -> Result<UserBalanceRow> {
        self.ensure_schema().await?;
        if amount <= 0 {
            return Err(anyhow!("deposit amount must be positive"));
        }

        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT OR IGNORE INTO users(user_id, balance, bank) VALUES(?, 0, 0)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        let current = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        if current.balance < amount {
            return Err(anyhow!(
                "insufficient wallet balance for user {user_id}: has={}, needs={amount}",
                current.balance
            ));
        }
        AtomicBalanceRepository::apply_bank_delta(
            &mut tx, user_id, -amount, amount, "deposit", "to:bank",
        )
        .await?;
        let updated = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(updated)
    }

    pub async fn withdraw_from_bank(&self, user_id: i64, amount: i64) -> Result<UserBalanceRow> {
        self.ensure_schema().await?;
        if amount <= 0 {
            return Err(anyhow!("withdrawal amount must be positive"));
        }

        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT OR IGNORE INTO users(user_id, balance, bank) VALUES(?, 0, 0)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        let current = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        if current.bank < amount {
            return Err(anyhow!(
                "insufficient bank balance for user {user_id}: has={}, needs={amount}",
                current.bank
            ));
        }
        AtomicBalanceRepository::apply_bank_delta(
            &mut tx,
            user_id,
            amount,
            -amount,
            "withdraw",
            "from:bank",
        )
        .await?;
        let updated = sqlx::query_as::<_, UserBalanceRow>(
            "SELECT user_id, balance, bank FROM users WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(updated)
    }
}

#[derive(Debug, Clone)]
pub struct GuildRepository {
    pool: SqlitePool,
}

impl GuildRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS guilds (
                guild_id INTEGER PRIMARY KEY,
                name TEXT NOT NULL DEFAULT '',
                prefix TEXT NOT NULL DEFAULT '!',
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn upsert_guild(&self, guild_id: i64, name: &str, prefix: &str) -> Result<GuildRow> {
        self.ensure_schema().await?;
        sqlx::query(
            "INSERT INTO guilds(guild_id, name, prefix)
             VALUES(?, ?, ?)
             ON CONFLICT(guild_id) DO UPDATE SET name = excluded.name, prefix = excluded.prefix",
        )
        .bind(guild_id)
        .bind(name)
        .bind(prefix)
        .execute(&self.pool)
        .await?;

        self.get_guild(guild_id)
            .await?
            .ok_or_else(|| anyhow!("guild {guild_id} not found after insert"))
    }

    pub async fn get_guild(&self, guild_id: i64) -> Result<Option<GuildRow>> {
        let row = sqlx::query_as::<_, GuildRow>(
            "SELECT guild_id, name, prefix FROM guilds WHERE guild_id = ?",
        )
        .bind(guild_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }
}

#[derive(Debug, Clone)]
pub struct UserProfileRepository {
    pool: SqlitePool,
}

impl UserProfileRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_profiles (
                user_id INTEGER NOT NULL,
                guild_id INTEGER NOT NULL,
                display_name TEXT NOT NULL DEFAULT '',
                xp INTEGER NOT NULL DEFAULT 0,
                level INTEGER NOT NULL DEFAULT 1,
                PRIMARY KEY (user_id, guild_id)
            );",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn upsert_profile(
        &self,
        user_id: i64,
        guild_id: i64,
        display_name: &str,
        xp: i64,
        level: i64,
    ) -> Result<UserProfileRow> {
        self.ensure_schema().await?;
        sqlx::query(
            "INSERT INTO user_profiles(user_id, guild_id, display_name, xp, level)
             VALUES(?, ?, ?, ?, ?)
             ON CONFLICT(user_id, guild_id) DO UPDATE SET display_name = excluded.display_name, xp = excluded.xp, level = excluded.level",
        )
        .bind(user_id)
        .bind(guild_id)
        .bind(display_name)
        .bind(xp)
        .bind(level)
        .execute(&self.pool)
        .await?;

        self.get_profile(user_id, guild_id)
            .await?
            .ok_or_else(|| anyhow!("profile {user_id}/{guild_id} not found after insert"))
    }

    pub async fn get_profile(&self, user_id: i64, guild_id: i64) -> Result<Option<UserProfileRow>> {
        let row = sqlx::query_as::<_, UserProfileRow>(
            "SELECT user_id, guild_id, display_name, xp, level FROM user_profiles WHERE user_id = ? AND guild_id = ?",
        )
        .bind(user_id)
        .bind(guild_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }
}

#[derive(Debug, Clone)]
pub struct CommunityRepository {
    pool: SqlitePool,
}

impl CommunityRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS mod_warnings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                guild_id INTEGER NOT NULL,
                user_id INTEGER NOT NULL,
                moderator_id INTEGER NOT NULL,
                reason TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL
            );",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS love_profiles (
                user_id INTEGER PRIMARY KEY,
                partner_id INTEGER,
                love_points INTEGER NOT NULL DEFAULT 0,
                bio TEXT NOT NULL DEFAULT '',
                baby_count INTEGER NOT NULL DEFAULT 0,
                last_daily INTEGER NOT NULL DEFAULT 0,
                last_work INTEGER NOT NULL DEFAULT 0,
                last_care INTEGER NOT NULL DEFAULT 0,
                last_date INTEGER NOT NULL DEFAULT 0
            );",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS afk_status (
                user_id INTEGER PRIMARY KEY,
                reason TEXT NOT NULL DEFAULT '',
                since INTEGER NOT NULL
            );",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn add_warning(
        &self,
        guild_id: i64,
        user_id: i64,
        moderator_id: i64,
        reason: &str,
        now: i64,
    ) -> Result<i64> {
        self.ensure_schema().await?;
        let res = sqlx::query(
            "INSERT INTO mod_warnings(guild_id, user_id, moderator_id, reason, created_at)
             VALUES(?, ?, ?, ?, ?)",
        )
        .bind(guild_id)
        .bind(user_id)
        .bind(moderator_id)
        .bind(reason)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(res.last_insert_rowid())
    }

    pub async fn list_warnings(&self, guild_id: i64, user_id: i64) -> Result<Vec<ModWarningRow>> {
        self.ensure_schema().await?;
        let rows = sqlx::query_as::<_, ModWarningRow>(
            "SELECT id, guild_id, user_id, moderator_id, reason, created_at
             FROM mod_warnings
             WHERE guild_id = ? AND user_id = ?
             ORDER BY id DESC LIMIT 20",
        )
        .bind(guild_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn delete_warning(&self, guild_id: i64, warning_id: i64) -> Result<bool> {
        self.ensure_schema().await?;
        let affected = sqlx::query("DELETE FROM mod_warnings WHERE guild_id = ? AND id = ?")
            .bind(guild_id)
            .bind(warning_id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(affected > 0)
    }

    pub async fn list_recent_cases(&self, guild_id: i64) -> Result<Vec<ModWarningRow>> {
        self.ensure_schema().await?;
        let rows = sqlx::query_as::<_, ModWarningRow>(
            "SELECT id, guild_id, user_id, moderator_id, reason, created_at
             FROM mod_warnings
             WHERE guild_id = ?
             ORDER BY id DESC LIMIT 20",
        )
        .bind(guild_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_or_create_love(&self, user_id: i64) -> Result<LoveProfileRow> {
        self.ensure_schema().await?;
        sqlx::query("INSERT OR IGNORE INTO love_profiles(user_id) VALUES(?)")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        let row = sqlx::query_as::<_, LoveProfileRow>(
            "SELECT user_id, partner_id, love_points, bio, baby_count, last_daily, last_work, last_care, last_date
             FROM love_profiles WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(row)
    }

    pub async fn marry(&self, user_a: i64, user_b: i64) -> Result<()> {
        if user_a == user_b {
            return Err(anyhow!("cannot marry yourself"));
        }
        self.ensure_schema().await?;
        let mut tx = self.pool.begin().await?;
        for uid in [user_a, user_b] {
            sqlx::query("INSERT OR IGNORE INTO love_profiles(user_id) VALUES(?)")
                .bind(uid)
                .execute(&mut *tx)
                .await?;
        }
        let a_partner: Option<i64> =
            sqlx::query_scalar("SELECT partner_id FROM love_profiles WHERE user_id = ?")
                .bind(user_a)
                .fetch_one(&mut *tx)
                .await?;
        let b_partner: Option<i64> =
            sqlx::query_scalar("SELECT partner_id FROM love_profiles WHERE user_id = ?")
                .bind(user_b)
                .fetch_one(&mut *tx)
                .await?;
        if a_partner.is_some() || b_partner.is_some() {
            return Err(anyhow!("one of the users is already married"));
        }
        sqlx::query("UPDATE love_profiles SET partner_id = ? WHERE user_id = ?")
            .bind(user_b)
            .bind(user_a)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE love_profiles SET partner_id = ? WHERE user_id = ?")
            .bind(user_a)
            .bind(user_b)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn divorce(&self, user_id: i64) -> Result<Option<i64>> {
        self.ensure_schema().await?;
        let mut tx = self.pool.begin().await?;
        let partner: Option<i64> =
            sqlx::query_scalar("SELECT partner_id FROM love_profiles WHERE user_id = ?")
                .bind(user_id)
                .fetch_optional(&mut *tx)
                .await?
                .flatten();
        if let Some(partner_id) = partner {
            sqlx::query("UPDATE love_profiles SET partner_id = NULL WHERE user_id IN (?, ?)")
                .bind(user_id)
                .bind(partner_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(partner)
    }

    pub async fn set_love_bio(&self, user_id: i64, bio: &str) -> Result<()> {
        self.get_or_create_love(user_id).await?;
        sqlx::query("UPDATE love_profiles SET bio = ? WHERE user_id = ?")
            .bind(bio)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn update_love_activity(
        &self,
        user_id: i64,
        points_delta: i64,
        baby_delta: i64,
        field: &str,
        now: i64,
    ) -> Result<LoveProfileRow> {
        self.get_or_create_love(user_id).await?;
        let column = match field {
            "last_daily" => "last_daily",
            "last_work" => "last_work",
            "last_care" => "last_care",
            "last_date" => "last_date",
            _ => return Err(anyhow!("unsupported love activity field")),
        };
        let query = format!(
            "UPDATE love_profiles
             SET love_points = MAX(0, love_points + ?),
                 baby_count = MAX(0, baby_count + ?),
                 {column} = ?
             WHERE user_id = ?"
        );
        sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(points_delta)
            .bind(baby_delta)
            .bind(now)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        self.get_or_create_love(user_id).await
    }

    pub async fn top_love(&self, limit: i64) -> Result<Vec<LoveProfileRow>> {
        self.ensure_schema().await?;
        let rows = sqlx::query_as::<_, LoveProfileRow>(
            "SELECT user_id, partner_id, love_points, bio, baby_count, last_daily, last_work, last_care, last_date
             FROM love_profiles
             ORDER BY love_points DESC LIMIT ?",
        )
        .bind(limit.clamp(1, 25))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn set_afk(&self, user_id: i64, reason: &str, now: i64) -> Result<()> {
        self.ensure_schema().await?;
        sqlx::query(
            "INSERT INTO afk_status(user_id, reason, since)
             VALUES(?, ?, ?)
             ON CONFLICT(user_id) DO UPDATE SET reason = excluded.reason, since = excluded.since",
        )
        .bind(user_id)
        .bind(reason)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn clear_afk(&self, user_id: i64) -> Result<Option<AfkRow>> {
        self.ensure_schema().await?;
        let existing = self.get_afk(user_id).await?;
        if existing.is_some() {
            sqlx::query("DELETE FROM afk_status WHERE user_id = ?")
                .bind(user_id)
                .execute(&self.pool)
                .await?;
        }
        Ok(existing)
    }

    pub async fn get_afk(&self, user_id: i64) -> Result<Option<AfkRow>> {
        self.ensure_schema().await?;
        let row = sqlx::query_as::<_, AfkRow>(
            "SELECT user_id, reason, since FROM afk_status WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }
}

#[cfg(test)]
mod tests {
    use crate::open_sqlite_db;

    use super::{GuildRepository, UserProfileRepository, UserRepository};

    #[tokio::test]
    async fn repository_adjusts_balance_atomically() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");

        let repo = UserRepository::new(pool.clone());
        repo.ensure_user(1).await.expect("user should be created");
        repo.set_balance(1, 150, 0)
            .await
            .expect("manual seed should work");

        let updated = repo
            .adjust_balance(1, 50)
            .await
            .expect("balance should adjust");
        assert_eq!(updated.balance, 200);

        let result = repo.adjust_balance(1, -500).await;
        assert!(result.is_err(), "negative adjustment should fail");
    }

    #[tokio::test]
    async fn repository_transfers_between_accounts() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");

        let repo = UserRepository::new(pool.clone());
        repo.ensure_user(10).await.expect("sender created");
        repo.ensure_user(20).await.expect("receiver created");
        repo.set_balance(10, 300, 0)
            .await
            .expect("sender should have funds");
        repo.set_balance(20, 50, 0)
            .await
            .expect("receiver should be seeded");

        let (sender, receiver) = repo
            .transfer_balance(10, 20, 125)
            .await
            .expect("transfer should succeed");

        assert_eq!(sender.balance, 175);
        assert_eq!(receiver.balance, 175);
        let audit_rows = sqlx::query_as::<_, (i64, String, i64, i64)>(
            "SELECT user_id, kind, amount, balance_after FROM transactions ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .expect("transfer audit rows should be recorded");
        assert_eq!(
            audit_rows,
            vec![
                (10, "transfer_out".to_string(), -125, 175),
                (20, "transfer_in".to_string(), 125, 175),
            ]
        );
    }

    #[tokio::test]
    async fn repository_moves_money_between_wallet_and_bank_with_audit_rows() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        let repo = UserRepository::new(pool.clone());
        repo.ensure_user(1).await.expect("user should be created");
        repo.set_balance(1, 150, 40)
            .await
            .expect("account should be seeded");

        let deposited = repo
            .deposit_to_bank(1, 50)
            .await
            .expect("deposit should succeed");
        assert_eq!((deposited.balance, deposited.bank), (100, 90));

        let withdrawn = repo
            .withdraw_from_bank(1, 30)
            .await
            .expect("withdrawal should succeed");
        assert_eq!((withdrawn.balance, withdrawn.bank), (130, 60));

        let transactions = sqlx::query_as::<_, (String, i64, i64)>(
            "SELECT kind, amount, balance_after FROM transactions
             WHERE user_id = 1 ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .expect("audit rows should be recorded");
        assert_eq!(
            transactions,
            vec![
                ("deposit".to_string(), -50, 100),
                ("withdraw".to_string(), 30, 130),
            ]
        );
    }

    #[tokio::test]
    async fn repository_rejects_invalid_or_unfunded_bank_moves_without_mutation() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        let repo = UserRepository::new(pool.clone());
        repo.ensure_user(1).await.expect("user should be created");
        repo.set_balance(1, 100, 20)
            .await
            .expect("account should be seeded");

        assert!(repo.deposit_to_bank(1, 0).await.is_err());
        assert!(repo.deposit_to_bank(1, 101).await.is_err());
        assert!(repo.withdraw_from_bank(1, -1).await.is_err());
        assert!(repo.withdraw_from_bank(1, 21).await.is_err());
        assert!(repo.transfer_balance(1, 1, 1).await.is_err());

        let account = repo
            .get_balance(1)
            .await
            .expect("account should load")
            .expect("account should remain");
        assert_eq!((account.balance, account.bank), (100, 20));
        let audit_count =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM transactions WHERE user_id = 1")
                .fetch_one(&pool)
                .await
                .expect("audit table should exist");
        assert_eq!(audit_count, 0);
    }

    #[tokio::test]
    async fn repository_supports_real_world_tables() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");

        let guild_repo = GuildRepository::new(pool.clone());
        let profile_repo = UserProfileRepository::new(pool.clone());

        let guild = guild_repo
            .upsert_guild(42, "placeholder-server", "!")
            .await
            .expect("guild should be created");
        assert_eq!(guild.guild_id, 42);
        assert_eq!(guild.prefix, "!");

        let profile = profile_repo
            .upsert_profile(99, 42, "alice", 1250, 9)
            .await
            .expect("profile should be created");
        assert_eq!(profile.display_name, "alice");
        assert_eq!(profile.level, 9);
    }
}
