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

pub struct CleanupExpiredHandler;

#[async_trait]
impl JobHandler for CleanupExpiredHandler {
    async fn run(&self, pool: &SqlitePool, _ctx: JobContext, _payload: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        for table in ["pending_actions", "ai_pending_actions"] {
            let exists: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?",
            )
            .bind(table)
            .fetch_one(pool)
            .await?;
            if exists == 1 {
                let sql = if table == "pending_actions" {
                    "DELETE FROM pending_actions WHERE expires_at <= ?"
                } else {
                    "DELETE FROM ai_pending_actions WHERE expires_at <= ?"
                };
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(now)
                    .execute(pool)
                    .await?;
            }
        }
        let repo = SchedulerRepository::new(pool.clone());
        let bucket = now / 60;
        let _ = repo
            .enqueue(
                "cleanup_expired",
                now + 60,
                &serde_json::json!({}),
                3,
                Some(&format!("cleanup_expired:{bucket}")),
            )
            .await;
        Ok(())
    }
}

pub struct ReminderHandler;

#[async_trait]
impl JobHandler for ReminderHandler {
    async fn run(&self, pool: &SqlitePool, _ctx: JobContext, _payload: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='reminders'",
        )
        .fetch_one(pool)
        .await?;
        if exists == 1 {
            sqlx::query(
                "UPDATE reminders SET status='done'
                 WHERE status='pending' AND remind_at <= ?",
            )
            .bind(now)
            .execute(pool)
            .await?;
        }
        let repo = SchedulerRepository::new(pool.clone());
        let bucket = now / 30;
        let _ = repo
            .enqueue(
                "reminder_due",
                now + 30,
                &serde_json::json!({}),
                3,
                Some(&format!("reminder_due:{bucket}")),
            )
            .await;
        Ok(())
    }
}

pub struct GiveawayHandler;

#[async_trait]
impl JobHandler for GiveawayHandler {
    async fn run(&self, pool: &SqlitePool, ctx: JobContext, _payload: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        let giveaway: Option<(i64, i64)> = sqlx::query_as(
            "SELECT id, winner_count FROM giveaways
             WHERE status='active' AND ends_at <= ? ORDER BY ends_at LIMIT 1",
        )
        .bind(now)
        .fetch_optional(pool)
        .await?;
        if let Some((giveaway_id, winner_count)) = giveaway {
            let entries: Vec<i64> =
                sqlx::query_scalar("SELECT user_id FROM giveaway_entries WHERE giveaway_id=?")
                    .bind(giveaway_id)
                    .fetch_all(pool)
                    .await?;
            if !entries.is_empty() {
                let mut bytes = [0u8; 8];
                getrandom::getrandom(&mut bytes)
                    .map_err(|_| anyhow::anyhow!("Không tạo được số ngẫu nhiên bảo mật"))?;
                let index = (u64::from_le_bytes(bytes) as usize) % entries.len();
                let winner = entries[index];
                tracing::info!(
                    job_id = ctx.job_id,
                    giveaway_id,
                    winner,
                    requested_winners = winner_count,
                    "Giveaway ended with secure random selection"
                );
            }
            sqlx::query("UPDATE giveaways SET status='done' WHERE id=?")
                .bind(giveaway_id)
                .execute(pool)
                .await?;
        }
        let repo = SchedulerRepository::new(pool.clone());
        let bucket = now / 30;
        let _ = repo
            .enqueue(
                "giveaway_due",
                now + 30,
                &serde_json::json!({}),
                3,
                Some(&format!("giveaway_due:{bucket}")),
            )
            .await;
        Ok(())
    }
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
        let repo = SchedulerRepository::new(pool.clone());
        let bucket = Utc::now().timestamp() / 86_400;
        let _ = repo
            .enqueue(
                "backup_due",
                Utc::now().timestamp() + 86_400,
                &serde_json::json!({"backup_dir": dir, "stem": stem}),
                3,
                Some(&format!("backup_due:{bucket}")),
            )
            .await;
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
        ReminderHandler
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
        GiveawayHandler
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
}
