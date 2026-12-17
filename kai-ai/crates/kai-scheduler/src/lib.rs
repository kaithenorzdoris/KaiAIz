#![forbid(unsafe_code)]

use anyhow::Result;
use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use std::collections::HashMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const DEFAULT_LEASE_SECS: i64 = 60;
const BASE_BACKOFF_SECS: i64 = 15;
const MAX_BACKOFF_SECS: i64 = 3_600;

pub trait Clock: Send + Sync {
    fn now(&self) -> i64;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> i64 {
        Utc::now().timestamp()
    }
}

#[derive(Debug, Clone)]
pub struct JobContext {
    pub job_id: i64,
    pub kind: String,
    pub dedupe_key: Option<String>,
}

#[async_trait]
pub trait JobHandler: Send + Sync {
    async fn run(&self, pool: &SqlitePool, ctx: JobContext, payload: &str) -> Result<()>;
}

#[derive(Default)]
pub struct JobRegistry {
    handlers: HashMap<String, Arc<dyn JobHandler>>,
}

impl JobRegistry {
    pub fn register(&mut self, kind: impl Into<String>, handler: Arc<dyn JobHandler>) {
        self.handlers.insert(kind.into(), handler);
    }

    pub fn get(&self, kind: &str) -> Option<Arc<dyn JobHandler>> {
        self.handlers.get(kind).cloned()
    }
}

/// Kênh gửi thông báo ra ngoài (Discord). Scheduler không phụ thuộc trực tiếp vào Discord để dễ test.
#[async_trait]
pub trait Notifier: Send + Sync {
    /// Gửi vào kênh; chỉ những user trong `mention_users` được phép bị ping.
    async fn send_channel(
        &self,
        channel_id: i64,
        content: &str,
        mention_users: &[i64],
    ) -> Result<()>;
    /// Gửi tin nhắn riêng.
    async fn send_dm(&self, user_id: i64, content: &str) -> Result<()>;
}

/// Notifier không làm gì (dùng cho test hoặc khi chạy không có Discord).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopNotifier;

#[async_trait]
impl Notifier for NoopNotifier {
    async fn send_channel(&self, _: i64, _: &str, _: &[i64]) -> Result<()> {
        Ok(())
    }
    async fn send_dm(&self, _: i64, _: &str) -> Result<()> {
        Ok(())
    }
}

/// Làm sạch văn bản người dùng trước khi bot gửi lại: bỏ ký tự điều khiển,
/// vô hiệu hóa `@everyone`/`@here`/mention role, cắt độ dài.
pub fn sanitize_user_text(input: &str, max_chars: usize) -> String {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect();
    let cleaned = cleaned
        .replace("@everyone", "@\u{200b}everyone")
        .replace("@here", "@\u{200b}here")
        .replace("<@&", "<@\u{200b}&");
    cleaned.chars().take(max_chars).collect()
}

/// Chọn `count` người thắng khác nhau, công bằng (rejection sampling, không lệch modulo).
pub fn pick_winners(
    entries: &[i64],
    count: usize,
    mut random: impl FnMut() -> Result<u64>,
) -> Result<Vec<i64>> {
    let mut pool: Vec<i64> = entries.to_vec();
    pool.sort_unstable();
    pool.dedup();
    let take = count.min(pool.len());
    let mut winners = Vec::with_capacity(take);
    for _ in 0..take {
        let n = pool.len() as u64;
        let zone = u64::MAX - (u64::MAX % n);
        let index = loop {
            let r = random()?;
            if r < zone {
                break (r % n) as usize;
            }
        };
        winners.push(pool.swap_remove(index));
    }
    Ok(winners)
}

fn secure_u64() -> Result<u64> {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| anyhow::anyhow!("Không tạo được số ngẫu nhiên bảo mật"))?;
    Ok(u64::from_le_bytes(bytes))
}

async fn table_exists(pool: &SqlitePool, name: &str) -> Result<bool> {
    let exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?")
            .bind(name)
            .fetch_one(pool)
            .await?;
    Ok(exists == 1)
}

const JOB_RETENTION_SECS: i64 = 3 * 86_400;

pub struct CleanupExpiredHandler;

#[async_trait]
impl JobHandler for CleanupExpiredHandler {
    async fn run(&self, pool: &SqlitePool, _ctx: JobContext, _payload: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        if table_exists(pool, "pending_actions").await? {
            sqlx::query("DELETE FROM pending_actions WHERE expires_at <= ?")
                .bind(now)
                .execute(pool)
                .await?;
        }
        if table_exists(pool, "ai_pending_actions").await? {
            sqlx::query("DELETE FROM ai_pending_actions WHERE expires_at <= ?")
                .bind(now)
                .execute(pool)
                .await?;
        }
        if table_exists(pool, "jobs").await? {
            // Hàng đợi không được phình vô hạn: xóa job đã xong quá hạn lưu.
            sqlx::query("DELETE FROM jobs WHERE status = 'done' AND updated_at < ?")
                .bind(now - JOB_RETENTION_SECS)
                .execute(pool)
                .await?;
        }
        Ok(())
    }
}

pub struct ReminderHandler {
    notifier: Arc<dyn Notifier>,
    gate: tokio::sync::Mutex<()>,
}

impl ReminderHandler {
    pub fn new(notifier: Arc<dyn Notifier>) -> Self {
        Self {
            notifier,
            gate: tokio::sync::Mutex::new(()),
        }
    }
}

#[async_trait]
impl JobHandler for ReminderHandler {
    async fn run(&self, pool: &SqlitePool, _ctx: JobContext, _payload: &str) -> Result<()> {
        let _gate = self.gate.lock().await;
        if !table_exists(pool, "reminders").await? {
            return Ok(());
        }
        let now = Utc::now().timestamp();
        let due: Vec<(i64, i64, i64, String, i64)> = sqlx::query_as(
            "SELECT id, user_id, channel_id, message, remind_at FROM reminders
             WHERE status='pending' AND remind_at <= ? ORDER BY remind_at, id LIMIT 50",
        )
        .bind(now)
        .fetch_all(pool)
        .await?;
        for (id, user_id, channel_id, message, remind_at) in due {
            let text = format!(
                "⏰ <@{user_id}> Nhắc nhở của bạn: {}",
                sanitize_user_text(&message, 1_500)
            );
            let mut delivered = false;
            if channel_id > 0 {
                match self
                    .notifier
                    .send_channel(channel_id, &text, &[user_id])
                    .await
                {
                    Ok(()) => delivered = true,
                    Err(error) => {
                        tracing::warn!(reminder_id = id, %error, "reminder channel send failed, trying DM")
                    }
                }
            }
            if !delivered {
                match self.notifier.send_dm(user_id, &text).await {
                    Ok(()) => delivered = true,
                    Err(error) => {
                        tracing::warn!(reminder_id = id, %error, "reminder DM failed")
                    }
                }
            }
            if delivered {
                sqlx::query("UPDATE reminders SET status='done' WHERE id=? AND status='pending'")
                    .bind(id)
                    .execute(pool)
                    .await?;
            } else if now - remind_at > 3_600 {
                // Thử lại mỗi nhịp trong 1 giờ; quá hạn thì đánh dấu thất bại để không kẹt mãi.
                sqlx::query("UPDATE reminders SET status='failed' WHERE id=? AND status='pending'")
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
        }
        Ok(())
    }
}

pub struct GiveawayHandler {
    notifier: Arc<dyn Notifier>,
    gate: tokio::sync::Mutex<()>,
}

impl GiveawayHandler {
    pub fn new(notifier: Arc<dyn Notifier>) -> Self {
        Self {
            notifier,
            gate: tokio::sync::Mutex::new(()),
        }
    }
}

#[async_trait]
impl JobHandler for GiveawayHandler {
    async fn run(&self, pool: &SqlitePool, ctx: JobContext, _payload: &str) -> Result<()> {
        let _gate = self.gate.lock().await;
        if !table_exists(pool, "giveaways").await? {
            return Ok(());
        }
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS giveaway_winners (
                giveaway_id INTEGER NOT NULL,
                user_id INTEGER NOT NULL,
                PRIMARY KEY (giveaway_id, user_id)
            )",
        )
        .execute(pool)
        .await?;
        let now = Utc::now().timestamp();
        let due: Vec<(i64, i64, i64, String, i64)> = sqlx::query_as(
            "SELECT id, channel_id, host_id, prize, winner_count FROM giveaways
             WHERE status='active' AND ends_at <= ? ORDER BY ends_at, id LIMIT 10",
        )
        .bind(now)
        .fetch_all(pool)
        .await?;
        for (giveaway_id, channel_id, host_id, prize, winner_count) in due {
            let entries: Vec<i64> = sqlx::query_scalar(
                "SELECT user_id FROM giveaway_entries WHERE giveaway_id=? ORDER BY user_id",
            )
            .bind(giveaway_id)
            .fetch_all(pool)
            .await?;
            let winners = pick_winners(&entries, winner_count.clamp(1, 100) as usize, secure_u64)?;
            let mut tx = pool.begin().await?;
            let claimed =
                sqlx::query("UPDATE giveaways SET status='done' WHERE id=? AND status='active'")
                    .bind(giveaway_id)
                    .execute(&mut *tx)
                    .await?;
            if claimed.rows_affected() != 1 {
                tx.rollback().await?;
                continue;
            }
            for winner in &winners {
                sqlx::query(
                    "INSERT OR IGNORE INTO giveaway_winners(giveaway_id, user_id) VALUES(?, ?)",
                )
                .bind(giveaway_id)
                .bind(winner)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            tracing::info!(
                job_id = ctx.job_id,
                giveaway_id,
                entries = entries.len(),
                winners = winners.len(),
                "Giveaway ended with secure random selection"
            );
            let prize = sanitize_user_text(&prize, 200);
            let text = if winners.is_empty() {
                format!("🎉 Giveaway **{prize}** (#{giveaway_id}) đã kết thúc nhưng không có ai tham gia.")
            } else {
                let mentions = winners
                    .iter()
                    .map(|id| format!("<@{id}>"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("🎉 Giveaway **{prize}** (#{giveaway_id}) đã kết thúc! Người thắng: {mentions}. Chúc mừng!")
            };
            let mut announced = false;
            if channel_id > 0 {
                match self
                    .notifier
                    .send_channel(channel_id, &text, &winners)
                    .await
                {
                    Ok(()) => announced = true,
                    Err(error) => {
                        tracing::warn!(giveaway_id, %error, "giveaway announce failed")
                    }
                }
            }
            if !announced {
                if let Err(error) = self.notifier.send_dm(host_id, &text).await {
                    tracing::warn!(giveaway_id, %error, "giveaway host DM failed");
                }
            }
        }
        Ok(())
    }
}

/// Gieo các job định kỳ. Mỗi job có khóa theo "xô" thời gian nên có thể gọi lại bao nhiêu lần
/// cũng an toàn (INSERT OR IGNORE) và tự phục hồi sau restart hoặc khi job trước vào dead-letter.
pub async fn seed_recurring(
    repo: &SchedulerRepository,
    backup_payload: &serde_json::Value,
    now: i64,
) -> Result<()> {
    let empty = serde_json::json!({});
    for (kind, interval) in [
        ("cleanup_expired", 60_i64),
        ("reminder_due", 30),
        ("giveaway_due", 30),
    ] {
        repo.enqueue(
            kind,
            now,
            &empty,
            3,
            Some(&format!("{kind}:{}", now / interval)),
        )
        .await?;
    }
    repo.enqueue(
        "backup_due",
        now,
        backup_payload,
        3,
        Some(&format!("backup_due:{}", now / 86_400)),
    )
    .await?;
    Ok(())
}

pub struct BackupHandler;

#[async_trait]
impl JobHandler for BackupHandler {
    async fn run(&self, pool: &SqlitePool, _ctx: JobContext, payload: &str) -> Result<()> {
        let parsed: serde_json::Value =
            serde_json::from_str(payload).unwrap_or_else(|_| serde_json::json!({}));
        let dir = parsed
            .get("backup_dir")
            .and_then(|value| value.as_str())
            .unwrap_or("data/backups");
        let stem = parsed
            .get("stem")
            .and_then(|value| value.as_str())
            .unwrap_or("kai");
        let report = kai_database::migration::backup_database_online(pool, dir, stem).await?;
        tracing::info!(
            sha256 = %report.sha256,
            size_bytes = report.size_bytes,
            integrity_ok = report.integrity_ok,
            "Scheduled backup completed"
        );
        Ok(())
    }
}

pub struct Worker {
    pool: SqlitePool,
    scheduler: SchedulerRepository,
    registry: Arc<JobRegistry>,
    clock: Arc<dyn Clock>,
}

impl Worker {
    pub fn new(pool: SqlitePool, registry: Arc<JobRegistry>, clock: Arc<dyn Clock>) -> Self {
        let scheduler = SchedulerRepository::new(pool.clone());
        Self {
            pool,
            scheduler,
            registry,
            clock,
        }
    }

    pub async fn run(&self, shutdown: CancellationToken) -> Result<()> {
        loop {
            if shutdown.is_cancelled() {
                tracing::info!("Scheduler worker stopped gracefully");
                break;
            }
            let now = self.clock.now();
            match self
                .scheduler
                .claim_next_due(now, Some(DEFAULT_LEASE_SECS))
                .await
            {
                Ok(Some(job)) => {
                    let handler = self.registry.get(&job.kind);
                    let result = match handler {
                        Some(handler) => {
                            handler
                                .run(
                                    &self.pool,
                                    JobContext {
                                        job_id: job.id,
                                        kind: job.kind.clone(),
                                        dedupe_key: job.idempotency_key.clone(),
                                    },
                                    &job.payload,
                                )
                                .await
                        }
                        None => Err(anyhow::anyhow!("Không có handler cho loại job")),
                    };
                    match result {
                        Ok(()) => self.scheduler.mark_done(job.id, self.clock.now()).await?,
                        Err(error) => {
                            let status = self
                                .scheduler
                                .mark_failed_with_backoff(
                                    job.id,
                                    &error.to_string(),
                                    self.clock.now(),
                                )
                                .await?;
                            tracing::warn!(
                                job_id = job.id,
                                kind = %job.kind,
                                status,
                                "Job scheduler failed"
                            );
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, "Scheduler cannot claim due job");
                }
            }
            tokio::select! {
                _ = shutdown.cancelled() => {
                    tracing::info!("Scheduler worker stopped gracefully");
                    break;
                }
                _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {}
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize, PartialEq, Eq)]
pub struct JobRecord {
    pub id: i64,
    pub kind: String,
    pub run_at: i64,
    pub payload: String,
    pub attempts: i64,
    pub max_attempts: i64,
    pub locked_until: Option<i64>,
    pub status: String,
    pub last_error: Option<String>,
    pub idempotency_key: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct JobQueueStats {
    pub pending: i64,
    pub running: i64,
    pub done: i64,
    pub dead_letter: i64,
    pub overdue: i64,
}

#[derive(Debug, Clone)]
pub struct SchedulerRepository {
    pool: SqlitePool,
}

impl SchedulerRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::raw_sql(include_str!(
            "../../../migrations/0002_scheduler_and_audit.sql"
        ))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn enqueue(
        &self,
        kind: &str,
        run_at: i64,
        payload: &serde_json::Value,
        max_attempts: i64,
        idempotency_key: Option<&str>,
    ) -> Result<Option<i64>> {
        let now = Utc::now().timestamp();
        let payload_str = serde_json::to_string(payload)?;
        let clean_key = idempotency_key.map(str::trim).filter(|k| !k.is_empty());

        let result = sqlx::query(
            "INSERT OR IGNORE INTO jobs
             (kind, run_at, payload, attempts, max_attempts, status, idempotency_key, created_at, updated_at)
             VALUES (?, ?, ?, 0, ?, 'pending', ?, ?, ?)",
        )
        .bind(kind)
        .bind(run_at)
        .bind(payload_str)
        .bind(max_attempts.clamp(1, 20))
        .bind(clean_key)
        .bind(now)
        .bind(now)
        .execute(&self.pool)
        .await?;

        if result.rows_affected() == 0 {
            return Ok(None);
        }
        Ok(Some(result.last_insert_rowid()))
    }

    /// Atomically claims one due job (`pending`, or `running` whose lease expired after a crash).
    pub async fn claim_next_due(
        &self,
        now: i64,
        lease_secs: Option<i64>,
    ) -> Result<Option<JobRecord>> {
        let lease_until = now + lease_secs.unwrap_or(DEFAULT_LEASE_SECS).max(5);
        let mut tx = self.pool.begin().await?;

        let candidate: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM jobs
             WHERE (status = 'pending' AND run_at <= ?)
                OR (status = 'running' AND locked_until IS NOT NULL AND locked_until < ?)
             ORDER BY run_at ASC, id ASC
             LIMIT 1",
        )
        .bind(now)
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(job_id) = candidate else {
            tx.rollback().await?;
            return Ok(None);
        };

        let updated = sqlx::query(
            "UPDATE jobs
             SET status = 'running', locked_until = ?, updated_at = ?
             WHERE id = ?
               AND (
                   (status = 'pending' AND run_at <= ?)
                   OR (status = 'running' AND locked_until IS NOT NULL AND locked_until < ?)
               )",
        )
        .bind(lease_until)
        .bind(now)
        .bind(job_id)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await?;

        if updated.rows_affected() != 1 {
            tx.rollback().await?;
            return Ok(None);
        }

        let job = sqlx::query_as::<_, JobRecord>(
            "SELECT id, kind, run_at, payload, attempts, max_attempts, locked_until, status, last_error, idempotency_key, created_at, updated_at
             FROM jobs WHERE id = ?",
        )
        .bind(job_id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(Some(job))
    }

    pub async fn mark_done(&self, job_id: i64, now: i64) -> Result<()> {
        sqlx::query(
            "UPDATE jobs SET status = 'done', locked_until = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(now)
        .bind(job_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn mark_failed_with_backoff(
        &self,
        job_id: i64,
        error: &str,
        now: i64,
    ) -> Result<String> {
        let mut tx = self.pool.begin().await?;
        let (attempts, max_attempts): (i64, i64) =
            sqlx::query_as("SELECT attempts, max_attempts FROM jobs WHERE id = ?")
                .bind(job_id)
                .fetch_one(&mut *tx)
                .await?;

        let next_attempts = attempts + 1;
        let next_status = if next_attempts >= max_attempts {
            "dead_letter"
        } else {
            "pending"
        };
        let backoff = (BASE_BACKOFF_SECS * (1_i64 << next_attempts.min(10))).min(MAX_BACKOFF_SECS);
        let next_run_at = now + backoff;

        sqlx::query(
            "UPDATE jobs
             SET attempts = ?, status = ?, run_at = ?, locked_until = NULL, last_error = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(next_attempts)
        .bind(next_status)
        .bind(next_run_at)
        .bind(error.chars().take(500).collect::<String>())
        .bind(now)
        .bind(job_id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(next_status.to_string())
    }

    pub async fn stats(&self, now: i64) -> Result<JobQueueStats> {
        let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE status = 'pending'")
            .fetch_one(&self.pool)
            .await?;
        let running: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE status = 'running'")
            .fetch_one(&self.pool)
            .await?;
        let done: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE status = 'done'")
            .fetch_one(&self.pool)
            .await?;
        let dead_letter: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE status = 'dead_letter'")
                .fetch_one(&self.pool)
                .await?;
        let overdue: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE status = 'pending' AND run_at < ?")
                .bind(now)
                .fetch_one(&self.pool)
                .await?;

        Ok(JobQueueStats {
            pending,
            running,
            done,
            dead_letter,
            overdue,
        })
    }

    pub async fn list_recent(&self, limit: i64) -> Result<Vec<JobRecord>> {
        let rows = sqlx::query_as::<_, JobRecord>(
            "SELECT id, kind, run_at, payload, attempts, max_attempts, locked_until, status, last_error, idempotency_key, created_at, updated_at
             FROM jobs ORDER BY id DESC LIMIT ?",
        )
        .bind(limit.clamp(1, 50))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kai_database::open_sqlite_db;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingHandler {
        count: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl JobHandler for CountingHandler {
        async fn run(&self, _pool: &SqlitePool, _ctx: JobContext, _payload: &str) -> Result<()> {
            self.count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[tokio::test]
    async fn two_workers_do_not_run_same_job_twice() {
        let dir = std::env::temp_dir().join(format!(
            "kaiai_worker_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pool = open_sqlite_db(dir.join("worker.sqlite3").to_string_lossy())
            .await
            .unwrap();
        let repo = SchedulerRepository::new(pool.clone());
        repo.ensure_schema().await.unwrap();
        repo.enqueue(
            "count",
            Utc::now().timestamp(),
            &serde_json::json!({}),
            3,
            Some("count-once"),
        )
        .await
        .unwrap();

        let count = Arc::new(AtomicUsize::new(0));
        let mut registry = JobRegistry::default();
        registry.register(
            "count",
            Arc::new(CountingHandler {
                count: count.clone(),
            }),
        );
        let registry = Arc::new(registry);
        let shutdown = CancellationToken::new();
        let worker1 = Worker::new(pool.clone(), registry.clone(), Arc::new(SystemClock));
        let worker2 = Worker::new(pool.clone(), registry, Arc::new(SystemClock));
        let shutdown1 = shutdown.clone();
        let shutdown2 = shutdown.clone();
        let task1 = tokio::spawn(async move { worker1.run(shutdown1).await });
        let task2 = tokio::spawn(async move { worker2.run(shutdown2).await });
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        shutdown.cancel();
        let _ = tokio::join!(task1, task2);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        let stats = repo.stats(Utc::now().timestamp()).await.unwrap();
        assert_eq!(stats.done, 1);
    }

    #[tokio::test]
    async fn jobs_survive_restart_and_expired_lease_recovery() {
        let dir = std::env::temp_dir().join(format!(
            "kaiai_sched_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("sched.sqlite3");
        let db_url = db_path.to_string_lossy().to_string();

        let job_id = {
            let pool = open_sqlite_db(&db_url).await.unwrap();
            let repo = SchedulerRepository::new(pool.clone());
            repo.ensure_schema().await.unwrap();
            let id = repo
                .enqueue(
                    "savings_interest",
                    1_000,
                    &serde_json::json!({"day": 1}),
                    3,
                    None,
                )
                .await
                .unwrap()
                .unwrap();

            // Simulate worker claiming the job and crashing before mark_done
            let claimed = repo.claim_next_due(1_000, Some(10)).await.unwrap().unwrap();
            assert_eq!(claimed.id, id);
            assert_eq!(claimed.status, "running");
            pool.close().await;
            id
        };

        // Restart: new pool & repo instance; after lease expires (t = 1_020), job is reclaimed
        let pool2 = open_sqlite_db(&db_url).await.unwrap();
        let repo2 = SchedulerRepository::new(pool2.clone());
        let reclaimed = repo2
            .claim_next_due(1_020, Some(10))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reclaimed.id, job_id);
        repo2.mark_done(job_id, 1_021).await.unwrap();

        let stats = repo2.stats(1_021).await.unwrap();
        assert_eq!(stats.done, 1);
        assert_eq!(stats.pending, 0);
        pool2.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn reminder_and_giveaway_due_handlers_execute() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        sqlx::query(
            "CREATE TABLE reminders (
                id INTEGER PRIMARY KEY,
                user_id INTEGER,
                guild_id INTEGER,
                channel_id INTEGER,
                message TEXT,
                remind_at INTEGER,
                status TEXT,
                created_at INTEGER
            )",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO reminders(id,user_id,guild_id,channel_id,message,remind_at,status,created_at)
             VALUES(1,42,9,8,'nhắc việc',1,'pending',0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        ReminderHandler::new(Arc::new(NoopNotifier))
            .run(
                &pool,
                JobContext {
                    job_id: 1,
                    kind: "reminder_due".to_string(),
                    dedupe_key: None,
                },
                "{}",
            )
            .await
            .unwrap();
        let reminder_status: String = sqlx::query_scalar("SELECT status FROM reminders WHERE id=1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(reminder_status, "done");

        sqlx::query(
            "CREATE TABLE giveaways (
                id INTEGER PRIMARY KEY,
                guild_id INTEGER,
                channel_id INTEGER,
                host_id INTEGER,
                prize TEXT,
                winner_count INTEGER,
                ends_at INTEGER,
                status TEXT,
                created_at INTEGER
            )",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("CREATE TABLE giveaway_entries (giveaway_id INTEGER, user_id INTEGER)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO giveaways(id,guild_id,channel_id,host_id,prize,winner_count,ends_at,status,created_at)
             VALUES(1,9,8,42,'trúng thưởng',1,1,'active',0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO giveaway_entries(giveaway_id,user_id) VALUES(1,100),(1,200)")
            .execute(&pool)
            .await
            .unwrap();
        GiveawayHandler::new(Arc::new(NoopNotifier))
            .run(
                &pool,
                JobContext {
                    job_id: 2,
                    kind: "giveaway_due".to_string(),
                    dedupe_key: None,
                },
                "{}",
            )
            .await
            .unwrap();
        let giveaway_status: String = sqlx::query_scalar("SELECT status FROM giveaways WHERE id=1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(giveaway_status, "done");
    }

    #[tokio::test]
    async fn failed_jobs_backoff_and_move_to_dead_letter() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = SchedulerRepository::new(pool);
        repo.ensure_schema().await.unwrap();

        let id = repo
            .enqueue("market_refresh", 100, &serde_json::json!({}), 2, None)
            .await
            .unwrap()
            .unwrap();

        let _ = repo.claim_next_due(100, Some(10)).await.unwrap().unwrap();
        let status1 = repo
            .mark_failed_with_backoff(id, "transient error", 100)
            .await
            .unwrap();
        assert_eq!(status1, "pending");

        // Too early (at t=105) -> not due yet because of backoff
        assert!(repo.claim_next_due(105, Some(10)).await.unwrap().is_none());

        // Later (at t=200) -> due again, second failure moves to dead_letter
        let _ = repo.claim_next_due(200, Some(10)).await.unwrap().unwrap();
        let status2 = repo
            .mark_failed_with_backoff(id, "permanent error", 200)
            .await
            .unwrap();
        assert_eq!(status2, "dead_letter");
    }

    #[tokio::test]
    async fn enqueue_with_idempotency_key_is_deduplicated() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = SchedulerRepository::new(pool);
        repo.ensure_schema().await.unwrap();

        let first = repo
            .enqueue(
                "savings_interest",
                100,
                &serde_json::json!({}),
                3,
                Some("interest-2026-12-15"),
            )
            .await
            .unwrap();
        let second = repo
            .enqueue(
                "savings_interest",
                100,
                &serde_json::json!({}),
                3,
                Some("interest-2026-12-15"),
            )
            .await
            .unwrap();

        assert!(first.is_some());
        assert!(second.is_none());
    }

    use std::sync::Mutex as StdMutex;

    #[derive(Default)]
    struct RecordingNotifier {
        channel: StdMutex<Vec<(i64, String, Vec<i64>)>>,
        dms: StdMutex<Vec<(i64, String)>>,
        fail_channel: bool,
        fail_dm: bool,
    }

    #[async_trait]
    impl Notifier for RecordingNotifier {
        async fn send_channel(
            &self,
            channel_id: i64,
            content: &str,
            mention_users: &[i64],
        ) -> Result<()> {
            if self.fail_channel {
                anyhow::bail!("channel down");
            }
            self.channel.lock().unwrap().push((
                channel_id,
                content.to_string(),
                mention_users.to_vec(),
            ));
            Ok(())
        }
        async fn send_dm(&self, user_id: i64, content: &str) -> Result<()> {
            if self.fail_dm {
                anyhow::bail!("dm closed");
            }
            self.dms
                .lock()
                .unwrap()
                .push((user_id, content.to_string()));
            Ok(())
        }
    }

    fn job_ctx(kind: &str) -> JobContext {
        JobContext {
            job_id: 1,
            kind: kind.to_string(),
            dedupe_key: None,
        }
    }

    async fn reminder_pool() -> SqlitePool {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        sqlx::query(
            "CREATE TABLE reminders (id INTEGER PRIMARY KEY, user_id INTEGER, guild_id INTEGER,
             channel_id INTEGER, message TEXT, remind_at INTEGER, status TEXT, created_at INTEGER)",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    #[tokio::test]
    async fn reminder_is_actually_delivered_and_mentions_only_the_owner() {
        let pool = reminder_pool().await;
        sqlx::query("INSERT INTO reminders VALUES(1,42,9,8,'họp @everyone lúc 9h',1,'pending',0)")
            .execute(&pool)
            .await
            .unwrap();
        let notifier = Arc::new(RecordingNotifier::default());
        ReminderHandler::new(notifier.clone())
            .run(&pool, job_ctx("reminder_due"), "{}")
            .await
            .unwrap();
        let sent = notifier.channel.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, 8);
        assert_eq!(sent[0].2, vec![42]);
        assert!(
            !sent[0].1.contains("@everyone"),
            "phải vô hiệu hóa @everyone"
        );
        let status: String = sqlx::query_scalar("SELECT status FROM reminders WHERE id=1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status, "done");
    }

    #[tokio::test]
    async fn reminder_falls_back_to_dm_and_is_not_lost_when_delivery_fails() {
        let pool = reminder_pool().await;
        let now = Utc::now().timestamp();
        sqlx::query("INSERT INTO reminders VALUES(1,42,9,8,'a',?,'pending',0)")
            .bind(now - 5)
            .execute(&pool)
            .await
            .unwrap();
        let dm_only = Arc::new(RecordingNotifier {
            fail_channel: true,
            ..Default::default()
        });
        ReminderHandler::new(dm_only.clone())
            .run(&pool, job_ctx("reminder_due"), "{}")
            .await
            .unwrap();
        assert_eq!(dm_only.dms.lock().unwrap().len(), 1);

        sqlx::query("INSERT INTO reminders VALUES(2,43,9,0,'b',?,'pending',0)")
            .bind(now - 5)
            .execute(&pool)
            .await
            .unwrap();
        let broken = Arc::new(RecordingNotifier {
            fail_channel: true,
            fail_dm: true,
            ..Default::default()
        });
        ReminderHandler::new(broken)
            .run(&pool, job_ctx("reminder_due"), "{}")
            .await
            .unwrap();
        let status: String = sqlx::query_scalar("SELECT status FROM reminders WHERE id=2")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            status, "pending",
            "gửi lỗi tạm thời thì phải thử lại, không được mất"
        );
    }

    #[tokio::test]
    async fn giveaway_picks_distinct_winners_records_and_announces() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        sqlx::query(
            "CREATE TABLE giveaways (id INTEGER PRIMARY KEY, guild_id INTEGER, channel_id INTEGER,
             host_id INTEGER, prize TEXT, winner_count INTEGER, ends_at INTEGER, status TEXT, created_at INTEGER)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("CREATE TABLE giveaway_entries (giveaway_id INTEGER, user_id INTEGER)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO giveaways VALUES(1,9,8,42,'Nitro',2,1,'active',0)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO giveaway_entries VALUES(1,100),(1,200),(1,300)")
            .execute(&pool)
            .await
            .unwrap();
        let notifier = Arc::new(RecordingNotifier::default());
        let handler = GiveawayHandler::new(notifier.clone());
        handler
            .run(&pool, job_ctx("giveaway_due"), "{}")
            .await
            .unwrap();
        handler
            .run(&pool, job_ctx("giveaway_due"), "{}")
            .await
            .unwrap();
        let winners: Vec<i64> =
            sqlx::query_scalar("SELECT user_id FROM giveaway_winners WHERE giveaway_id=1")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            winners.len(),
            2,
            "winner_count=2 phải ra đúng 2 người khác nhau"
        );
        assert_ne!(winners[0], winners[1]);
        let sent = notifier.channel.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "chạy lại không được thông báo lần hai");
        assert_eq!(sent[0].2.len(), 2);
    }

    #[test]
    fn pick_winners_is_unique_capped_and_unbiased_with_rejection() {
        let mut calls = 0u64;
        let winners = pick_winners(&[1, 2, 3, 4, 5], 3, || {
            calls += 1;
            Ok(calls.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        })
        .unwrap();
        assert_eq!(winners.len(), 3);
        let mut dedup = winners.clone();
        dedup.sort_unstable();
        dedup.dedup();
        assert_eq!(dedup.len(), 3);
        assert_eq!(pick_winners(&[7, 7, 7], 5, || Ok(0)).unwrap(), vec![7]);
        assert!(pick_winners(&[], 3, || Ok(0)).unwrap().is_empty());
        // u64::MAX nằm ngoài vùng chấp nhận nên phải bị loại rồi bốc lại, không gây lệch modulo.
        let mut seq = vec![u64::MAX, 2].into_iter();
        let picked = pick_winners(&[10, 20, 30], 1, || Ok(seq.next().unwrap())).unwrap();
        assert_eq!(picked, vec![30]);
    }

    #[test]
    fn sanitize_user_text_neutralises_mass_mentions_and_truncates() {
        let clean = sanitize_user_text("hi @everyone @here <@&123>\u{0007}", 100);
        assert!(!clean.contains("@everyone") && !clean.contains("@here") && !clean.contains("<@&"));
        assert!(!clean.contains('\u{0007}'));
        assert_eq!(sanitize_user_text("abcdef", 3), "abc");
    }

    #[tokio::test]
    async fn seed_recurring_is_idempotent_and_recovers_after_dead_letter() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = SchedulerRepository::new(pool.clone());
        repo.ensure_schema().await.unwrap();
        let payload = serde_json::json!({"backup_dir":"x","stem":"kai"});
        seed_recurring(&repo, &payload, 1_000_000).await.unwrap();
        seed_recurring(&repo, &payload, 1_000_001).await.unwrap();
        let first: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jobs")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            first, 4,
            "gieo lặp trong cùng nhịp không được tạo job trùng"
        );
        // Sang nhịp mới: job mới được gieo lại dù job cũ đã chết.
        sqlx::query("UPDATE jobs SET status='dead_letter'")
            .execute(&pool)
            .await
            .unwrap();
        seed_recurring(&repo, &payload, 1_000_000 + 120)
            .await
            .unwrap();
        let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE status='pending'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(pending >= 3);
    }

    #[tokio::test]
    async fn cleanup_prunes_old_done_jobs_but_keeps_recent_and_pending() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = SchedulerRepository::new(pool.clone());
        repo.ensure_schema().await.unwrap();
        let now = Utc::now().timestamp();
        for (kind, status, age) in [
            ("a", "done", 10 * 86_400),
            ("b", "done", 60),
            ("c", "pending", 10 * 86_400),
        ] {
            sqlx::query(
                "INSERT INTO jobs(kind, run_at, payload, attempts, max_attempts, status, created_at, updated_at)
                 VALUES(?, ?, '{}', 0, 3, ?, ?, ?)",
            )
            .bind(kind)
            .bind(now)
            .bind(status)
            .bind(now - age)
            .bind(now - age)
            .execute(&pool)
            .await
            .unwrap();
        }
        CleanupExpiredHandler
            .run(&pool, job_ctx("cleanup_expired"), "{}")
            .await
            .unwrap();
        let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM jobs ORDER BY kind")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(kinds, vec!["b".to_string(), "c".to_string()]);
    }
}
