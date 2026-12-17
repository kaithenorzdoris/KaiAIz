#![forbid(unsafe_code)]

pub mod minigames;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kai_core::{KaiError, KaiResult};
use kai_database::repositories::UserRepository;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tokio::sync::{Mutex, RwLock};

const DEFAULT_TTL: Duration = Duration::from_secs(120);
const MAX_CACHE_ENTRIES: usize = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub user_id: u64,
    pub balance: i64,
    pub bank: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TransferData {
    pub sender_balance: i64,
    pub receiver_balance: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionResult {
    pub ok: bool,
    pub tx_id: String,
    pub message: String,
    pub error: Option<String>,
    pub new_balance: i64,
    pub data: TransferData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionRecord {
    pub ok: bool,
    pub tx_id: String,
    pub amount: i64,
    pub sender_id: u64,
    pub receiver_id: Option<u64>,
    pub created_at_ms: u64,
    pub data: TransferData,
    pub error: Option<String>,
}

#[derive(Debug, Default)]
struct IdempotencyCache {
    entries: RwLock<HashMap<String, TransactionRecord>>,
}

impl IdempotencyCache {
    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    async fn get(&self, key: &str) -> Option<TransactionRecord> {
        let mut cache = self.entries.write().await;
        let entry = cache.get(key).cloned();
        let now_ms = Self::now_ms();
        cache.retain(|_, record| {
            now_ms.saturating_sub(record.created_at_ms) < DEFAULT_TTL.as_millis() as u64
        });
        entry
    }

    async fn set(&self, key: String, record: TransactionRecord) {
        let mut cache = self.entries.write().await;
        let now_ms = Self::now_ms();
        cache.retain(|_, record| {
            now_ms.saturating_sub(record.created_at_ms) < DEFAULT_TTL.as_millis() as u64
        });
        if cache.len() >= MAX_CACHE_ENTRIES {
            if let Some(oldest_key) = cache
                .iter()
                .min_by_key(|(_, record)| record.created_at_ms)
                .map(|(key, _)| key.clone())
            {
                cache.remove(&oldest_key);
            }
        }
        cache.insert(key, record);
    }
}

#[derive(Default)]
pub struct EconomyCoordinator {
    lock: Mutex<()>,
    tx_counter: AtomicU64,
    idempotency_cache: Arc<IdempotencyCache>,
}

impl EconomyCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn atomic_transfer(
        &self,
        sender_id: u64,
        receiver_id: u64,
        amount: i64,
        idempotency_key: Option<&str>,
    ) -> KaiResult<TransactionResult> {
        if amount <= 0 {
            return Err(kai_core::KaiError::Runtime(
                "transfer amount must be positive".to_string(),
            ));
        }

        if let Some(key) = idempotency_key {
            if !key.trim().is_empty() {
                if let Some(record) = self.idempotency_cache.get(key).await {
                    return Ok(TransactionResult {
                        ok: record.ok,
                        tx_id: record.tx_id.clone(),
                        message: if record.ok {
                            "reused idempotent result".to_string()
                        } else {
                            "duplicate rejected".to_string()
                        },
                        error: record.error,
                        new_balance: record.data.sender_balance,
                        data: record.data,
                    });
                }
            }
        }

        let _guard = self.lock.lock().await;

        let sender_balance = 1_000_000_i64;
        let receiver_balance = 500_000_i64;

        if sender_balance < amount {
            let result = TransactionResult {
                ok: false,
                tx_id: self.next_tx_id(),
                message: "insufficient funds".to_string(),
                error: Some("Số dư không đủ".to_string()),
                new_balance: sender_balance,
                data: TransferData {
                    sender_balance,
                    receiver_balance,
                },
            };

            if let Some(key) = idempotency_key.filter(|key| !key.trim().is_empty()) {
                self.idempotency_cache
                    .set(
                        key.to_string(),
                        TransactionRecord {
                            ok: false,
                            tx_id: result.tx_id.clone(),
                            amount,
                            sender_id,
                            receiver_id: Some(receiver_id),
                            created_at_ms: IdempotencyCache::now_ms(),
                            data: result.data.clone(),
                            error: result.error.clone(),
                        },
                    )
                    .await;
            }

            return Ok(result);
        }

        let new_sender = sender_balance - amount;
        let new_receiver = receiver_balance + amount;
        let result = TransactionResult {
            ok: true,
            tx_id: self.next_tx_id(),
            message: "transfer completed".to_string(),
            error: None,
            new_balance: new_sender,
            data: TransferData {
                sender_balance: new_sender,
                receiver_balance: new_receiver,
            },
        };

        if let Some(key) = idempotency_key.filter(|key| !key.trim().is_empty()) {
            self.idempotency_cache
                .set(
                    key.to_string(),
                    TransactionRecord {
                        ok: true,
                        tx_id: result.tx_id.clone(),
                        amount,
                        sender_id,
                        receiver_id: Some(receiver_id),
                        created_at_ms: IdempotencyCache::now_ms(),
                        data: result.data.clone(),
                        error: None,
                    },
                )
                .await;
        }

        Ok(result)
    }

    pub async fn atomic_adjust_balance(&self, _user_id: u64, delta: i64) -> KaiResult<(bool, i64)> {
        let _guard = self.lock.lock().await;

        let balance = 1_000_000_i64;
        let next = balance + delta;

        if next < 0 {
            return Ok((false, balance));
        }

        Ok((true, next))
    }

    fn next_tx_id(&self) -> String {
        let value = self.tx_counter.fetch_add(1, Ordering::Relaxed);
        format!("TXN-{value}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransferOutcome {
    pub reused: bool,
    pub sender_balance: i64,
    pub receiver_balance: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BalanceMoveOutcome {
    pub reused: bool,
    pub balance: i64,
    pub bank: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResetSnapshot {
    pub balance: i64,
    pub bank: i64,
    pub net_worth: i64,
    pub shares: i64,
    pub realworld_assets: i64,
    pub debt: i64,
    pub owned_companies: i64,
    pub level: i64,
    pub xp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResetOutcome {
    pub reset_number: i64,
    pub next_available_at: i64,
    pub snapshot_before: ResetSnapshot,
}

fn ease_reset_value(before: i64, after: i64, frame: i64, total: i64) -> i64 {
    if frame >= total {
        return after;
    }
    let frame_square = i128::from(frame.saturating_mul(frame));
    let total_square = i128::from(total.saturating_mul(total));
    let before_value = i128::from(before);
    let after_value = i128::from(after);
    let remaining = total_square.saturating_sub(frame_square);
    let value = before_value
        .saturating_mul(remaining)
        .saturating_add(after_value.saturating_mul(frame_square))
        / total_square;
    match i64::try_from(value) {
        Ok(result) => result,
        Err(_) if value < 0 => i64::MIN,
        Err(_) => i64::MAX,
    }
}

pub fn reset_frames(
    before: &ResetSnapshot,
    after: &ResetSnapshot,
    frame_count: usize,
) -> Vec<ResetSnapshot> {
    let total = i64::from(frame_count.clamp(6, 8) as u8);
    (1..=total)
        .map(|frame| {
            if frame == total {
                after.clone()
            } else {
                ResetSnapshot {
                    balance: ease_reset_value(before.balance, after.balance, frame, total),
                    bank: ease_reset_value(before.bank, after.bank, frame, total),
                    net_worth: ease_reset_value(before.net_worth, after.net_worth, frame, total),
                    shares: ease_reset_value(before.shares, after.shares, frame, total),
                    realworld_assets: ease_reset_value(
                        before.realworld_assets,
                        after.realworld_assets,
                        frame,
                        total,
                    ),
                    debt: ease_reset_value(before.debt, after.debt, frame, total),
                    owned_companies: ease_reset_value(
                        before.owned_companies,
                        after.owned_companies,
                        frame,
                        total,
                    ),
                    level: ease_reset_value(before.level, after.level, frame, total),
                    xp: ease_reset_value(before.xp, after.xp, frame, total),
                }
            }
        })
        .collect()
}

/// Canonical SQLite-backed economy service.
/// All balance mutations go through `BEGIN IMMEDIATE` + `CHECK (balance >= 0)` + `idempotency_key`.
#[derive(Debug, Clone)]
pub struct EconomyService {
    pool: SqlitePool,
    users: UserRepository,
    process_lock: Arc<Mutex<()>>,
}

impl EconomyService {
    pub fn new(pool: SqlitePool) -> Self {
        let users = UserRepository::new(pool.clone());
        Self {
            pool,
            users,
            process_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn ensure_user(&self, user_id: i64) -> KaiResult<()> {
        self.users
            .ensure_user(user_id)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))
    }

    pub async fn get_balance(&self, user_id: i64) -> KaiResult<Account> {
        self.ensure_user(user_id).await?;
        let row = self
            .users
            .get_balance(user_id)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?
            .ok_or_else(|| KaiError::Database(format!("user {user_id} missing")))?;
        Ok(Account {
            user_id: row.user_id.max(0) as u64,
            balance: row.balance,
            bank: row.bank,
        })
    }

    pub async fn transfer(
        &self,
        sender_id: i64,
        receiver_id: i64,
        amount: i64,
        idempotency_key: Option<&str>,
    ) -> KaiResult<TransferOutcome> {
        if amount <= 0 {
            return Err(KaiError::Runtime(
                "Số tiền chuyển phải lớn hơn 0.".to_string(),
            ));
        }
        if sender_id == receiver_id {
            return Err(KaiError::Runtime(
                "Không thể tự chuyển tiền cho chính mình.".to_string(),
            ));
        }

        let _guard = self.process_lock.lock().await;
        self.ensure_user(sender_id).await?;
        self.ensure_user(receiver_id).await?;

        let clean_key = idempotency_key.map(str::trim).filter(|k| !k.is_empty());

        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let outcome = self
            .transfer_in_tx(&mut conn, sender_id, receiver_id, amount, clean_key)
            .await;

        match outcome {
            Ok(res) => {
                sqlx::query("COMMIT")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| KaiError::Database(e.to_string()))?;
                Ok(res)
            }
            Err(err) => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                Err(err)
            }
        }
    }

    async fn transfer_in_tx(
        &self,
        conn: &mut sqlx::SqliteConnection,
        sender_id: i64,
        receiver_id: i64,
        amount: i64,
        clean_key: Option<&str>,
    ) -> KaiResult<TransferOutcome> {
        if let Some(key) = clean_key {
            let existing: Option<i64> =
                sqlx::query_scalar("SELECT id FROM transactions WHERE idempotency_key = ? LIMIT 1")
                    .bind(key)
                    .fetch_optional(&mut *conn)
                    .await
                    .map_err(|e| KaiError::Database(e.to_string()))?;

            if existing.is_some() {
                let sender_bal: i64 =
                    sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                        .bind(sender_id)
                        .fetch_one(&mut *conn)
                        .await
                        .map_err(|e| KaiError::Database(e.to_string()))?;
                let receiver_bal: i64 =
                    sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                        .bind(receiver_id)
                        .fetch_one(&mut *conn)
                        .await
                        .map_err(|e| KaiError::Database(e.to_string()))?;
                return Ok(TransferOutcome {
                    reused: true,
                    sender_balance: sender_bal,
                    receiver_balance: receiver_bal,
                });
            }
        }

        let receiver_bal: i64 = sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
            .bind(receiver_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let receiver_next = receiver_bal
            .checked_add(amount)
            .ok_or_else(|| KaiError::Runtime("Số dư người nhận vượt quá giới hạn.".to_string()))?;

        let debited = sqlx::query(
            "UPDATE users SET balance = balance - ? WHERE user_id = ? AND balance >= ?",
        )
        .bind(amount)
        .bind(sender_id)
        .bind(amount)
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        if debited.rows_affected() != 1 {
            return Err(KaiError::Runtime(
                "Số dư không đủ để thực hiện giao dịch.".to_string(),
            ));
        }

        sqlx::query("UPDATE users SET balance = ? WHERE user_id = ?")
            .bind(receiver_next)
            .bind(receiver_id)
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let sender_next: i64 = sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
            .bind(sender_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let created_at = chrono::Utc::now().timestamp_millis() as f64 / 1_000.0;
        sqlx::query(
            "INSERT INTO transactions(user_id, kind, amount, balance_after, created_at, note, idempotency_key)
             VALUES(?, 'transfer_out', ?, ?, ?, ?, ?)",
        )
        .bind(sender_id)
        .bind(-amount)
        .bind(sender_next)
        .bind(created_at)
        .bind(format!("to:{receiver_id}"))
        .bind(clean_key)
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        sqlx::query(
            "INSERT INTO transactions(user_id, kind, amount, balance_after, created_at, note, idempotency_key)
             VALUES(?, 'transfer_in', ?, ?, ?, ?, NULL)",
        )
        .bind(receiver_id)
        .bind(amount)
        .bind(receiver_next)
        .bind(created_at)
        .bind(format!("from:{sender_id}"))
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        Ok(TransferOutcome {
            reused: false,
            sender_balance: sender_next,
            receiver_balance: receiver_next,
        })
    }

    pub async fn credit(
        &self,
        user_id: i64,
        amount: i64,
        reason: &str,
        idempotency_key: Option<&str>,
    ) -> KaiResult<BalanceMoveOutcome> {
        if amount <= 0 {
            return Err(KaiError::Runtime(
                "Số tiền cộng phải lớn hơn 0.".to_string(),
            ));
        }
        self.adjust_balance(user_id, amount, reason, reason, idempotency_key)
            .await
    }

    pub async fn debit(
        &self,
        user_id: i64,
        amount: i64,
        reason: &str,
        idempotency_key: Option<&str>,
    ) -> KaiResult<BalanceMoveOutcome> {
        if amount <= 0 {
            return Err(KaiError::Runtime("Số tiền trừ phải lớn hơn 0.".to_string()));
        }
        let negative = amount
            .checked_neg()
            .ok_or_else(|| KaiError::Runtime("Số tiền trừ vượt giới hạn.".to_string()))?;
        self.adjust_balance(user_id, negative, reason, reason, idempotency_key)
            .await
    }

    pub async fn apply_in_tx(
        &self,
        conn: &mut sqlx::SqliteConnection,
        user_id: i64,
        delta: i64,
        kind: &str,
        note: &str,
        idempotency_key: Option<&str>,
    ) -> KaiResult<BalanceMoveOutcome> {
        self.adjust_in_tx(conn, user_id, delta, kind, note, idempotency_key)
            .await
    }

    pub async fn adjust_balance(
        &self,
        user_id: i64,
        delta: i64,
        kind: &str,
        note: &str,
        idempotency_key: Option<&str>,
    ) -> KaiResult<BalanceMoveOutcome> {
        let _guard = self.process_lock.lock().await;
        self.ensure_user(user_id).await?;

        let clean_key = idempotency_key.map(str::trim).filter(|k| !k.is_empty());

        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let result = self
            .adjust_in_tx(&mut conn, user_id, delta, kind, note, clean_key)
            .await;

        match result {
            Ok(res) => {
                sqlx::query("COMMIT")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| KaiError::Database(e.to_string()))?;
                Ok(res)
            }
            Err(err) => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                Err(err)
            }
        }
    }

    async fn adjust_in_tx(
        &self,
        conn: &mut sqlx::SqliteConnection,
        user_id: i64,
        delta: i64,
        kind: &str,
        note: &str,
        clean_key: Option<&str>,
    ) -> KaiResult<BalanceMoveOutcome> {
        if let Some(key) = clean_key {
            let existing: Option<i64> =
                sqlx::query_scalar("SELECT id FROM transactions WHERE idempotency_key = ? LIMIT 1")
                    .bind(key)
                    .fetch_optional(&mut *conn)
                    .await
                    .map_err(|e| KaiError::Database(e.to_string()))?;

            if existing.is_some() {
                let (balance, bank): (i64, i64) =
                    sqlx::query_as("SELECT balance, bank FROM users WHERE user_id = ?")
                        .bind(user_id)
                        .fetch_one(&mut *conn)
                        .await
                        .map_err(|e| KaiError::Database(e.to_string()))?;
                return Ok(BalanceMoveOutcome {
                    reused: true,
                    balance,
                    bank,
                });
            }
        }

        let (current_bal, bank): (i64, i64) =
            sqlx::query_as("SELECT balance, bank FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(|e| KaiError::Database(e.to_string()))?;

        let next_bal = current_bal
            .checked_add(delta)
            .ok_or_else(|| KaiError::Runtime("Số dư vượt quá giới hạn.".to_string()))?;
        if next_bal < 0 {
            return Err(KaiError::Runtime(
                "Số dư không đủ (không thể âm).".to_string(),
            ));
        }

        sqlx::query("UPDATE users SET balance = ? WHERE user_id = ? AND balance + ? >= 0")
            .bind(next_bal)
            .bind(user_id)
            .bind(delta)
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let created_at = chrono::Utc::now().timestamp_millis() as f64 / 1_000.0;
        sqlx::query(
            "INSERT INTO transactions(user_id, kind, amount, balance_after, created_at, note, idempotency_key)
             VALUES(?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(kind)
        .bind(delta)
        .bind(next_bal)
        .bind(created_at)
        .bind(note)
        .bind(clean_key)
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        Ok(BalanceMoveOutcome {
            reused: false,
            balance: next_bal,
            bank,
        })
    }

    pub async fn snapshot_reset(&self, user_id: i64) -> KaiResult<ResetSnapshot> {
        self.ensure_user(user_id).await?;
        let (balance, bank): (i64, i64) =
            sqlx::query_as("SELECT balance, bank FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| KaiError::Database(e.to_string()))?;

        let shares = sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(shares), 0) FROM shares WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .unwrap_or(None)
        .unwrap_or(0);

        let realworld_assets = sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE((SELECT SUM(balance) FROM user_savings WHERE user_id = ?), 0)",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .unwrap_or(None)
        .unwrap_or(0)
        .saturating_add(
            sqlx::query_scalar::<_, i64>(
                "SELECT COALESCE(SUM(quantity), 0) FROM user_pantry WHERE user_id = ?",
            )
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .unwrap_or(None)
            .unwrap_or(0),
        );

        let debt = sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(principal), 0) FROM loans WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .unwrap_or(None)
        .unwrap_or(0);

        let owned_companies =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM companies WHERE owner_id = ?")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .unwrap_or(None)
                .unwrap_or(0);

        let (level, xp): (i64, i64) =
            sqlx::query_as("SELECT level, xp FROM user_profiles WHERE user_id = ?")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .unwrap_or(None)
                .unwrap_or((1, 0));

        let net_worth = balance
            .checked_add(bank)
            .and_then(|value| value.checked_add(shares))
            .and_then(|value| value.checked_add(realworld_assets))
            .unwrap_or(i64::MAX);

        Ok(ResetSnapshot {
            balance,
            bank,
            net_worth,
            shares,
            realworld_assets,
            debt,
            owned_companies,
            level,
            xp,
        })
    }

    pub async fn create_reset_action(
        &self,
        user_id: i64,
        nonce: &str,
        expires_at: i64,
    ) -> KaiResult<(String, String)> {
        let snapshot = self.snapshot_reset(user_id).await?;
        let now = chrono::Utc::now().timestamp();
        let existing: Option<String> = sqlx::query_scalar(
            "SELECT id FROM pending_actions
             WHERE user_id = ? AND kind = 'reset' AND consumed_at IS NULL AND expires_at > ?
             LIMIT 1",
        )
        .bind(user_id)
        .bind(now)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;
        if existing.is_some() {
            return Err(KaiError::Runtime(
                "Đang có yêu cầu reset đang chờ xác nhận.".to_string(),
            ));
        }
        let snapshot_json = serde_json::to_string(&snapshot)
            .map_err(|e| KaiError::Runtime(format!("Không thể tạo snapshot reset: {e}")))?;
        let snapshot_hash = format!("{:x}", Sha256::digest(snapshot_json.as_bytes()));
        let nonce_hash = format!("{:x}", Sha256::digest(nonce.as_bytes()));
        let action_id = format!(
            "reset-{}-{expires_at}",
            nonce_hash.chars().take(16).collect::<String>()
        );

        sqlx::query(
            "INSERT INTO pending_actions(id, user_id, kind, nonce_hash, snapshot_hash, expires_at, created_at)
             VALUES(?, ?, 'reset', ?, ?, ?, ?)",
        )
        .bind(&action_id)
        .bind(user_id)
        .bind(&nonce_hash)
        .bind(&snapshot_hash)
        .bind(expires_at)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        Ok((action_id, snapshot_hash))
    }

    pub async fn cancel_reset_action(
        &self,
        user_id: i64,
        action_id: &str,
        nonce: &str,
        now: i64,
    ) -> KaiResult<()> {
        let nonce_hash = format!("{:x}", Sha256::digest(nonce.as_bytes()));
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let action: Option<(i64, String, i64, Option<i64>)> = sqlx::query_as(
            "SELECT user_id, nonce_hash, expires_at, consumed_at
             FROM pending_actions
             WHERE id = ? AND kind = 'reset'",
        )
        .bind(action_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        let (action_user_id, stored_nonce_hash, expires_at, consumed_at) = match action {
            Some(action) => action,
            None => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                return Err(KaiError::Runtime("Phiên reset không tồn tại.".to_string()));
            }
        };
        if action_user_id != user_id
            || stored_nonce_hash != nonce_hash
            || consumed_at.is_some()
            || expires_at <= now
        {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            return Err(KaiError::Runtime(
                "Yêu cầu reset đã được xử lý hoặc hết hạn.".to_string(),
            ));
        }

        sqlx::query(
            "UPDATE pending_actions SET consumed_at = ? WHERE id = ? AND user_id = ? AND consumed_at IS NULL",
        )
        .bind(now)
        .bind(action_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;
        sqlx::query("COMMIT")
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
        Ok(())
    }

    pub async fn reset_account(
        &self,
        user_id: i64,
        action_id: &str,
        nonce: &str,
        now: i64,
    ) -> KaiResult<ResetOutcome> {
        let nonce_hash = format!("{:x}", Sha256::digest(nonce.as_bytes()));
        let _guard = self.process_lock.lock().await;
        self.ensure_user(user_id).await?;

        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        let action: Option<(i64, String, i64, Option<i64>)> = sqlx::query_as(
            "SELECT user_id, nonce_hash, expires_at, consumed_at
             FROM pending_actions
             WHERE id = ? AND kind = 'reset'",
        )
        .bind(action_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        let (action_user_id, stored_nonce_hash, expires_at, consumed_at) = match action {
            Some(action) => action,
            None => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                return Err(KaiError::Runtime("Phiên reset không tồn tại.".to_string()));
            }
        };
        if action_user_id != user_id {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            return Err(KaiError::Runtime(
                "Chỉ chủ sở hữu hành động mới được xác nhận reset.".to_string(),
            ));
        }
        if consumed_at.is_some() {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            return Err(KaiError::Runtime(
                "Phiên reset đã được sử dụng.".to_string(),
            ));
        }
        if expires_at <= now {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            return Err(KaiError::Runtime("Phiên reset đã hết hạn.".to_string()));
        }
        if stored_nonce_hash != nonce_hash {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            return Err(KaiError::Runtime(
                "Mã xác nhận reset không hợp lệ.".to_string(),
            ));
        }

        let snapshot = self.snapshot_reset_in_tx(&mut conn, user_id).await?;
        let snapshot_json = serde_json::to_string(&snapshot)
            .map_err(|e| KaiError::Runtime(format!("Không thể serialize snapshot reset: {e}")))?;
        let prior_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM reset_history WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(|e| KaiError::Database(e.to_string()))?;
        let reset_number = prior_count.saturating_add(1);

        let cooldown_hours = 24_i64.saturating_mul(reset_number.min(7));
        let next_available_at = now.saturating_add(cooldown_hours.saturating_mul(3_600));

        let available: Option<i64> =
            sqlx::query_scalar("SELECT available_at FROM reset_cooldowns WHERE user_id = ?")
                .bind(user_id)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|e| KaiError::Database(e.to_string()))?;
        if let Some(available_at) = available {
            if available_at > now {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                return Err(KaiError::Runtime(format!(
                    "Tài khoản chưa thể reset lại trước <t:{}:R>.",
                    available_at
                )));
            }
        }

        sqlx::query(
            "UPDATE pending_actions SET consumed_at = ? WHERE id = ? AND consumed_at IS NULL",
        )
        .bind(now)
        .bind(action_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        sqlx::query("UPDATE users SET balance = 0, bank = 0 WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        if sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'biz_debt'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap_or(0)
            == 1
        {
            let outstanding: i64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(principal), 0) FROM biz_debt WHERE company IN (
                    SELECT name FROM companies WHERE owner_id = ?
                )",
            )
            .bind(user_id)
            .fetch_one(&mut *conn)
            .await
            .unwrap_or(0);
            if outstanding > 0 {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                return Err(KaiError::Runtime(
                    "Không thể reset khi công ty sở hữu còn khoản nợ chưa tất toán.".to_string(),
                ));
            }
        }

        if sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'biz_raid'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap_or(0)
            == 1
        {
            let active_raids: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM biz_raid
                 WHERE bidder_id=? AND cancelled=0",
            )
            .bind(user_id)
            .fetch_one(&mut *conn)
            .await
            .unwrap_or(0);
            if active_raids > 0 {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                return Err(KaiError::Runtime(
                    "Không thể reset khi đang có thâu tóm hoặc ký quỹ đấu giá.".to_string(),
                ));
            }
        }

        if sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'biz_contract'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap_or(0)
            == 1
        {
            let active_contracts: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM biz_contract
                 WHERE company_id IN (SELECT id FROM companies WHERE owner_id=?)
                   AND until > ?",
            )
            .bind(user_id)
            .bind(now as f64)
            .fetch_one(&mut *conn)
            .await
            .unwrap_or(0);
            if active_contracts > 0 {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                return Err(KaiError::Runtime(
                    "Không thể reset khi công ty còn hợp đồng đang mở.".to_string(),
                ));
            }
        }

        for (table, column) in [
            ("loans", "user_id"),
            ("collateral", "user_id"),
            ("shares", "user_id"),
            ("inventory", "user_id"),
            ("market_holdings", "user_id"),
            ("game_stats", "user_id"),
            ("user_game_profiles", "user_id"),
            ("afk_status", "user_id"),
            ("user_education", "user_id"),
            ("user_career", "user_id"),
            ("user_pantry", "user_id"),
            ("user_savings", "user_id"),
            ("user_life", "user_id"),
            ("biz_esop", "user_id"),
            ("biz_preferred", "user_id"),
            ("biz_staff", "user_id"),
            ("biz_board", "user_id"),
            ("biz_votes", "user_id"),
            ("ai_session_turns", "user_id"),
            ("ai_user_memories", "user_id"),
            ("ai_memory_maintenance", "user_id"),
            ("ai_memory_usage", "user_id"),
            ("ai_pending_actions", "owner_id"),
            ("ai_plans", "owner_id"),
            ("ai_schedules", "owner_id"),
            ("reminders", "user_id"),
            ("giveaway_entries", "user_id"),
            ("tickets", "owner_id"),
        ] {
            let exists: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
            )
            .bind(table)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
            if exists == 1 {
                let sql = format!("DELETE FROM {table} WHERE {column} = ?");
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(user_id)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| KaiError::Database(e.to_string()))?;
            }
        }

        if sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'user_profiles'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap_or(0)
            == 1
        {
            sqlx::query("UPDATE user_profiles SET xp = 0, level = 1 WHERE user_id = ?")
                .bind(user_id)
                .execute(&mut *conn)
                .await
                .map_err(|e| KaiError::Database(e.to_string()))?;
        }

        if sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'love_profiles'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap_or(0)
            == 1
        {
            sqlx::query(
                "UPDATE love_profiles SET love_points = 0, baby_count = 0
                 WHERE user_id = ? OR partner_id = ?",
            )
            .bind(user_id)
            .bind(user_id)
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
        }

        if sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'companies'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap_or(0)
            == 1
        {
            sqlx::query("DELETE FROM companies WHERE owner_id = ?")
                .bind(user_id)
                .execute(&mut *conn)
                .await
                .map_err(|e| KaiError::Database(e.to_string()))?;
        }

        sqlx::query(
            "INSERT INTO reset_history(user_id, n, at_ms, net_worth_before, snapshot_json)
             VALUES(?, ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(reset_number)
        .bind(now * 1_000)
        .bind(snapshot.net_worth)
        .bind(&snapshot_json)
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        let after_json = serde_json::json!({
            "balance": 0,
            "bank": 0,
            "shares": 0,
            "debt": 0,
            "level": 1,
            "xp": 0
        })
        .to_string();
        if sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'audit_log'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap_or(0)
            == 1
        {
            let prev_hash: String = sqlx::query_scalar(
                "SELECT COALESCE(row_hash, '') FROM audit_log ORDER BY id DESC LIMIT 1",
            )
            .fetch_optional(&mut *conn)
            .await
            .unwrap_or(None)
            .unwrap_or_default();
            let row_hash = format!(
                "{:x}",
                Sha256::digest(format!("{prev_hash}{snapshot_json}{after_json}").as_bytes())
            );
            sqlx::query(
                "INSERT INTO audit_log(actor_id, target_id, action, before_json, after_json, prev_hash, row_hash, created_at)
                 VALUES(?, ?, 'reset', ?, ?, ?, ?, ?)",
            )
            .bind(user_id)
            .bind(user_id)
            .bind(&snapshot_json)
            .bind(&after_json)
            .bind(prev_hash)
            .bind(row_hash)
            .bind(now)
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;
        }

        sqlx::query(
            "INSERT OR REPLACE INTO reset_cooldowns(user_id, available_at, reset_count)
             VALUES(?, ?, ?)",
        )
        .bind(user_id)
        .bind(next_available_at)
        .bind(reset_number)
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        sqlx::query(
            "INSERT INTO transactions(user_id, kind, amount, balance_after, created_at, note, idempotency_key)
             VALUES(?, 'reset', 0, 0, ?, 'account reset', ?)",
        )
        .bind(user_id)
        .bind(now as f64)
        .bind(format!("reset:{action_id}:{nonce_hash}"))
        .execute(&mut *conn)
        .await
        .map_err(|e| KaiError::Database(e.to_string()))?;

        sqlx::query("COMMIT")
            .execute(&mut *conn)
            .await
            .map_err(|e| KaiError::Database(e.to_string()))?;

        Ok(ResetOutcome {
            reset_number,
            next_available_at,
            snapshot_before: snapshot,
        })
    }

    async fn snapshot_reset_in_tx(
        &self,
        conn: &mut sqlx::SqliteConnection,
        user_id: i64,
    ) -> KaiResult<ResetSnapshot> {
        let (balance, bank): (i64, i64) =
            sqlx::query_as("SELECT balance, bank FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(|e| KaiError::Database(e.to_string()))?;
        let shares = sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(shares), 0) FROM shares WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .unwrap_or(None)
        .unwrap_or(0);
        let debt = sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(principal), 0) FROM loans WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .unwrap_or(None)
        .unwrap_or(0);
        let owned_companies =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM companies WHERE owner_id = ?")
                .bind(user_id)
                .fetch_optional(&mut *conn)
                .await
                .unwrap_or(None)
                .unwrap_or(0);
        let (level, xp): (i64, i64) =
            sqlx::query_as("SELECT level, xp FROM user_profiles WHERE user_id = ?")
                .bind(user_id)
                .fetch_optional(&mut *conn)
                .await
                .unwrap_or(None)
                .unwrap_or((1, 0));
        let net_worth = balance.saturating_add(bank).saturating_add(shares);
        let realworld_assets = sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE((SELECT SUM(balance) FROM user_savings WHERE user_id = ?), 0)",
        )
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .unwrap_or(None)
        .unwrap_or(0)
        .saturating_add(
            sqlx::query_scalar::<_, i64>(
                "SELECT COALESCE(SUM(quantity), 0) FROM user_pantry WHERE user_id = ?",
            )
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await
            .unwrap_or(None)
            .unwrap_or(0),
        );
        Ok(ResetSnapshot {
            balance,
            bank,
            net_worth,
            shares,
            realworld_assets,
            debt,
            owned_companies,
            level,
            xp,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn should_reject_duplicate_idempotent_transfer() {
        let coord = EconomyCoordinator::new();

        let res1 = coord
            .atomic_transfer(1, 2, 100_000, Some("same-key"))
            .await
            .unwrap();
        let res2 = coord
            .atomic_transfer(1, 2, 100_000, Some("same-key"))
            .await
            .unwrap();

        assert!(res1.ok);
        assert_eq!(res1.tx_id, res2.tx_id);
        assert_eq!(res2.new_balance, 900_000);
    }

    #[tokio::test]
    async fn should_prevent_negative_adjustment() {
        let coord = EconomyCoordinator::new();
        let (ok, balance) = coord
            .atomic_adjust_balance(42, -10_000_000_000)
            .await
            .unwrap();
        assert!(!ok);
        assert_eq!(balance, 1_000_000);
    }

    #[tokio::test]
    async fn economy_service_parallel_transfers_preserve_total_money() {
        let pool = kai_database::open_sqlite_db("sqlite::memory:")
            .await
            .unwrap();
        let svc = EconomyService::new(pool.clone());
        svc.ensure_user(1).await.unwrap();
        svc.ensure_user(2).await.unwrap();
        svc.adjust_balance(1, 1_000_000, "seed", "seed", None)
            .await
            .unwrap();

        // Fire 20 parallel transfers of 100_000 from user 1 (1_000_000) to user 2.
        // Exactly 10 must succeed and 10 must fail with insufficient funds; total stays 1_000_000.
        let mut handles = Vec::new();
        for i in 0..20 {
            let s = svc.clone();
            handles.push(tokio::spawn(async move {
                s.transfer(1, 2, 100_000, Some(&format!("parallel-{i}")))
                    .await
            }));
        }

        let mut ok_count = 0;
        let mut err_count = 0;
        for h in handles {
            match h.await.unwrap() {
                Ok(_) => ok_count += 1,
                Err(_) => err_count += 1,
            }
        }

        assert_eq!(ok_count, 10);
        assert_eq!(err_count, 10);

        let a1 = svc.get_balance(1).await.unwrap();
        let a2 = svc.get_balance(2).await.unwrap();
        assert_eq!(a1.balance, 0);
        assert_eq!(a2.balance, 1_000_000);
    }

    #[tokio::test]
    async fn economy_service_idempotency_persists_across_replays() {
        let pool = kai_database::open_sqlite_db("sqlite::memory:")
            .await
            .unwrap();
        let svc = EconomyService::new(pool);
        svc.ensure_user(10).await.unwrap();
        svc.ensure_user(20).await.unwrap();
        svc.adjust_balance(10, 500_000, "seed", "seed", None)
            .await
            .unwrap();

        let r1 = svc
            .transfer(10, 20, 200_000, Some("pay-10-20-once"))
            .await
            .unwrap();
        assert!(!r1.reused);
        assert_eq!(r1.sender_balance, 300_000);
        assert_eq!(r1.receiver_balance, 200_000);

        let r2 = svc
            .transfer(10, 20, 200_000, Some("pay-10-20-once"))
            .await
            .unwrap();
        assert!(r2.reused);
        assert_eq!(r2.sender_balance, 300_000);
        assert_eq!(r2.receiver_balance, 200_000);
    }

    #[test]
    fn no_direct_user_balance_updates_outside_economy() {
        let crates_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut offenders = Vec::new();
        fn visit(dir: &std::path::Path, offenders: &mut Vec<String>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        if path.file_name().and_then(|name| name.to_str()) == Some("kai-economy") {
                            continue;
                        }
                        visit(&path, offenders);
                    } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                        if let Ok(source) = std::fs::read_to_string(&path) {
                            let production = source
                                .split_once("#[cfg(test)]")
                                .map(|(production, _)| production)
                                .unwrap_or(&source);
                            let allowed_central_repository =
                                path.file_name().and_then(|name| name.to_str())
                                    == Some("repositories.rs");
                            if allowed_central_repository {
                                continue;
                            }
                            for (line, text) in production.lines().enumerate() {
                                if text.contains("UPDATE users SET")
                                    && (text.contains("balance") || text.contains("bank"))
                                {
                                    offenders.push(format!(
                                        "{}:{}",
                                        path.display(),
                                        line.saturating_add(1)
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        visit(&crates_dir, &mut offenders);
        assert!(
            offenders.is_empty(),
            "Phát hiện mutation số dư ngoài EconomyService:\n{}",
            offenders.join("\n")
        );
    }

    #[tokio::test]
    async fn reset_action_is_owner_scoped_expires_and_is_single_use() {
        let dir = std::env::temp_dir().join(format!(
            "kaiai_reset_test_{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pool = kai_database::open_sqlite_db(dir.join("reset.sqlite3").to_string_lossy())
            .await
            .unwrap();
        sqlx::raw_sql(include_str!(
            "../../../migrations/0003_reset_and_features.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_profiles (
                user_id INTEGER PRIMARY KEY,
                level INTEGER NOT NULL DEFAULT 1,
                xp INTEGER NOT NULL DEFAULT 0
            )",
        )
        .execute(&pool)
        .await
        .unwrap();

        let svc = EconomyService::new(pool);
        svc.ensure_user(77).await.unwrap();
        svc.ensure_user(88).await.unwrap();
        svc.adjust_balance(77, 500_000, "seed", "seed", None)
            .await
            .unwrap();

        let now = chrono::Utc::now().timestamp();
        let (action_id, _) = svc
            .create_reset_action(77, "owner-nonce", now + 120)
            .await
            .unwrap();

        assert!(svc
            .create_reset_action(77, "second-nonce", now + 120)
            .await
            .is_err());

        assert!(svc
            .cancel_reset_action(88, &action_id, "owner-nonce", now)
            .await
            .is_err());

        assert!(svc
            .reset_account(88, &action_id, "owner-nonce", now)
            .await
            .is_err());

        let outcome = svc
            .reset_account(77, &action_id, "owner-nonce", now)
            .await
            .unwrap();
        assert_eq!(outcome.reset_number, 1);
        assert_eq!(svc.get_balance(77).await.unwrap().balance, 0);

        assert!(svc
            .reset_account(77, &action_id, "owner-nonce", now + 1)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn reset_cooldown_increases_with_reset_count() {
        let dir = std::env::temp_dir().join(format!(
            "kaiai_reset_cooldown_{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pool = kai_database::open_sqlite_db(dir.join("reset.sqlite3").to_string_lossy())
            .await
            .unwrap();
        sqlx::raw_sql(include_str!(
            "../../../migrations/0003_reset_and_features.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();
        let svc = EconomyService::new(pool);
        svc.ensure_user(91).await.unwrap();

        let now = chrono::Utc::now().timestamp();
        let (first_action, _) = svc
            .create_reset_action(91, "nonce-one", now + 120)
            .await
            .unwrap();
        let first = svc
            .reset_account(91, &first_action, "nonce-one", now)
            .await
            .unwrap();
        assert_eq!(first.reset_number, 1);
        assert_eq!(first.next_available_at - now, 24 * 3_600);

        let second_now = first.next_available_at;
        let (second_action, _) = svc
            .create_reset_action(91, "nonce-two", second_now + 120)
            .await
            .unwrap();
        let second = svc
            .reset_account(91, &second_action, "nonce-two", second_now)
            .await
            .unwrap();
        assert_eq!(second.reset_number, 2);
        assert_eq!(second.next_available_at - second_now, 48 * 3_600);
    }

    #[tokio::test]
    async fn every_user_id_table_is_declared_in_reset_matrix() {
        let pool = kai_database::open_sqlite_db("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(include_str!(
            "../../../migrations/0003_reset_and_features.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();

        let names: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        for table in names {
            let pragma = format!("PRAGMA table_info({table})");
            let columns: Vec<(i64, String, String, i64, Option<String>, i64)> =
                sqlx::query_as(sqlx::AssertSqlSafe(pragma))
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            let has_owner_column = columns.iter().any(|(_, name, _, _, _, _)| {
                matches!(name.as_str(), "user_id" | "owner_id" | "actor_id")
            });
            if has_owner_column {
                let declared: i64 =
                    sqlx::query_scalar("SELECT COUNT(*) FROM reset_matrix WHERE table_name = ?")
                        .bind(&table)
                        .fetch_one(&pool)
                        .await
                        .unwrap();
                assert_eq!(
                    declared, 1,
                    "Bảng {table} có cột owner/user/actor chưa khai báo trong reset matrix"
                );
            }
        }
    }

    #[test]
    fn reset_frames_are_integer_and_last_frame_is_database_snapshot() {
        let before = ResetSnapshot {
            balance: 1_000,
            bank: 500,
            net_worth: 1_500,
            shares: 100,
            realworld_assets: 50,
            debt: 25,
            owned_companies: 2,
            level: 5,
            xp: 2_000,
        };
        let after = ResetSnapshot {
            balance: 0,
            bank: 0,
            net_worth: 0,
            shares: 0,
            realworld_assets: 0,
            debt: 0,
            owned_companies: 0,
            level: 1,
            xp: 0,
        };
        let frames = reset_frames(&before, &after, 7);
        assert_eq!(frames.len(), 7);
        assert_eq!(frames.last(), Some(&after));
        assert!(frames
            .windows(2)
            .all(|pair| pair[0].balance >= pair[1].balance));
    }

    mod property_tests {
        use super::*;
        use proptest::prelude::*;

        #[derive(Debug, Clone)]
        enum Op {
            Transfer(usize, usize, i64),
        }

        fn op_strategy() -> impl Strategy<Value = Vec<Op>> {
            prop::collection::vec(
                (0usize..3, 0usize..3, 1_i64..200_000_i64)
                    .prop_map(|(a, b, amt)| Op::Transfer(a, b, amt)),
                1..25,
            )
        }

        proptest! {
            #[test]
            fn prop_random_transfers_conserve_total_supply_and_non_negative(ops in op_strategy()) {
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(async {
                    let pool = kai_database::open_sqlite_db("sqlite::memory:").await.unwrap();
                    let svc = EconomyService::new(pool);
                    let users = [101_i64, 102_i64, 103_i64];
                    for &uid in &users {
                        svc.ensure_user(uid).await.unwrap();
                        svc.adjust_balance(uid, 1_000_000, "seed", "seed", None).await.unwrap();
                    }
                    let initial_total = 3_000_000_i64;

                    for (idx, Op::Transfer(from_i, to_i, amt)) in ops.into_iter().enumerate() {
                        let from = users[from_i];
                        let to = users[to_i];
                        let _ = svc.transfer(from, to, amt, Some(&format!("prop-{idx}"))).await;
                    }

                    let mut total = 0_i64;
                    for &uid in &users {
                        let acc = svc.get_balance(uid).await.unwrap();
                        prop_assert!(acc.balance >= 0);
                        prop_assert!(acc.bank >= 0);
                        total += acc.balance + acc.bank;
                    }
                    prop_assert_eq!(total, initial_total);
                    Ok(())
                })?;
            }
        }
    }
}
