use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Duration, FixedOffset, TimeZone, Timelike, Utc};
use kai_ai::plan::{PlanAction, MAX_PLAN_STEPS, MAX_PLAN_TOTAL};
use sqlx::SqlitePool;

pub const MAX_SCHEDULES_PER_USER: usize = 3;
pub const MAX_CONSECUTIVE_FAILURES: i64 = 5;
const VIETNAM_OFFSET_SECONDS: i32 = 7 * 60 * 60;

#[derive(Debug, Clone, PartialEq)]
pub struct ScheduledRun {
    pub id: i64,
    pub user_id: i64,
    pub kind: String,
    pub hour: u8,
    pub minute: u8,
    pub title: String,
    pub steps: Vec<PlanAction>,
    pub next_run_at: f64,
    pub enabled: bool,
    pub failures: i64,
    pub last_run_at: f64,
    pub anchor_day: u8,
}

impl ScheduledRun {
    pub fn total(&self) -> i64 {
        self.steps.iter().map(PlanAction::amount).sum()
    }

    pub fn when_text(&self) -> String {
        let label = match self.kind.as_str() {
            "daily" => "hằng ngày",
            "weekly" => "hằng tuần",
            "monthly" => "hằng tháng",
            _ => self.kind.as_str(),
        };
        format!("{label} lúc {:02}:{:02}", self.hour, self.minute)
    }
}

#[derive(Debug, Clone)]
pub struct AiScheduleRepository {
    pool: SqlitePool,
}

impl AiScheduleRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS ai_schedules (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                kind TEXT NOT NULL,
                hour INTEGER NOT NULL DEFAULT 9,
                minute INTEGER NOT NULL DEFAULT 0,
                title TEXT NOT NULL DEFAULT '',
                steps TEXT NOT NULL,
                next_run_at REAL NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                failures INTEGER NOT NULL DEFAULT 0,
                last_run_at REAL NOT NULL DEFAULT 0,
                created_at REAL NOT NULL,
                anchor_day INTEGER NOT NULL DEFAULT 0
            )",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS idx_ai_schedules_due
             ON ai_schedules(enabled, next_run_at)",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS idx_ai_schedules_owner_enabled
             ON ai_schedules(user_id, enabled)",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn create(
        &self,
        user_id: i64,
        kind: &str,
        hour: u8,
        minute: u8,
        title: &str,
        steps: Vec<PlanAction>,
    ) -> Result<ScheduledRun> {
        validate_schedule(user_id, kind, hour, minute, &steps)?;
        self.ensure_schema().await?;
        let now = current_timestamp();
        let anchor_day = if kind == "monthly" {
            vietnam_now(now)?.day() as u8
        } else {
            0
        };
        let next_run_at = next_occurrence(kind, hour, minute, now, anchor_day)?;
        let steps_json = serde_json::to_string(&steps)?;
        let mut transaction = self.pool.begin().await?;
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM ai_schedules WHERE user_id = ? AND enabled = 1",
        )
        .bind(user_id)
        .fetch_one(&mut *transaction)
        .await?;
        if count >= MAX_SCHEDULES_PER_USER as i64 {
            transaction.rollback().await?;
            return Err(anyhow!(
                "Bạn đã có {} lịch (tối đa {}).",
                count,
                MAX_SCHEDULES_PER_USER
            ));
        }
        let id = sqlx::query(
            "INSERT INTO ai_schedules
                (user_id, kind, hour, minute, title, steps, next_run_at, created_at, anchor_day)
             VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(kind)
        .bind(hour)
        .bind(minute)
        .bind(title.chars().take(120).collect::<String>())
        .bind(steps_json)
        .bind(next_run_at)
        .bind(now)
        .bind(anchor_day)
        .execute(&mut *transaction)
        .await?
        .last_insert_rowid();
        transaction.commit().await?;
        self.get(user_id, id)
            .await?
            .ok_or_else(|| anyhow!("lịch vừa tạo không thể đọc lại"))
    }

    pub async fn list_for(&self, user_id: i64) -> Result<Vec<ScheduledRun>> {
        self.ensure_schema().await?;
        let rows = sqlx::query_as::<_, ScheduleRow>(
            "SELECT id, user_id, kind, hour, minute, title, steps, next_run_at,
                    enabled, failures, last_run_at, anchor_day
             FROM ai_schedules WHERE user_id = ? AND enabled = 1 ORDER BY id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(ScheduleRow::decode).collect()
    }

    pub async fn get(&self, user_id: i64, schedule_id: i64) -> Result<Option<ScheduledRun>> {
        self.ensure_schema().await?;
        let row: Option<ScheduleRow> = sqlx::query_as(
            "SELECT id, user_id, kind, hour, minute, title, steps, next_run_at,
                    enabled, failures, last_run_at, anchor_day
             FROM ai_schedules WHERE id = ? AND user_id = ? AND enabled = 1",
        )
        .bind(schedule_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(ScheduleRow::decode).transpose()
    }

    pub async fn cancel(&self, user_id: i64, schedule_id: i64) -> Result<bool> {
        self.ensure_schema().await?;
        let deleted = sqlx::query("DELETE FROM ai_schedules WHERE id = ? AND user_id = ?")
            .bind(schedule_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(deleted == 1)
    }

    pub async fn claim_due(&self, limit: u32) -> Result<Vec<ScheduledRun>> {
        self.ensure_schema().await?;
        let now = current_timestamp();
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let rows = sqlx::query_as::<_, ScheduleRow>(
            "SELECT id, user_id, kind, hour, minute, title, steps, next_run_at,
                    enabled, failures, last_run_at, anchor_day
             FROM ai_schedules
             WHERE enabled = 1 AND next_run_at <= ?
             ORDER BY next_run_at LIMIT ?",
        )
        .bind(now)
        .bind(limit.min(100) as i64)
        .fetch_all(&mut *transaction)
        .await?;
        let mut claimed = Vec::new();
        for row in rows {
            let schedule_id = row.id;
            let run = match row.decode() {
                Ok(run) => run,
                Err(error) => {
                    tracing::warn!(schedule_id, %error, "disabling invalid AI schedule");
                    sqlx::query("UPDATE ai_schedules SET enabled = 0 WHERE id = ?")
                        .bind(schedule_id)
                        .execute(&mut *transaction)
                        .await?;
                    continue;
                }
            };
            if let Err(error) =
                validate_schedule(run.user_id, &run.kind, run.hour, run.minute, &run.steps)
            {
                tracing::warn!(schedule_id = run.id, %error, "disabling invalid AI schedule");
                sqlx::query("UPDATE ai_schedules SET enabled = 0 WHERE id = ?")
                    .bind(run.id)
                    .execute(&mut *transaction)
                    .await?;
                continue;
            }
            let next_run_at =
                next_occurrence(&run.kind, run.hour, run.minute, now, run.anchor_day)?;
            let claimed_row = sqlx::query(
                "UPDATE ai_schedules SET next_run_at = ?
                 WHERE id = ? AND enabled = 1 AND next_run_at <= ?",
            )
            .bind(next_run_at)
            .bind(run.id)
            .bind(now)
            .execute(&mut *transaction)
            .await?
            .rows_affected();
            if claimed_row != 1 {
                continue;
            }
            claimed.push(run);
        }
        transaction.commit().await?;
        Ok(claimed)
    }

    pub async fn mark_result(&self, schedule_id: i64, ok: bool) -> Result<()> {
        self.ensure_schema().await?;
        let now = current_timestamp();
        if ok {
            sqlx::query("UPDATE ai_schedules SET failures = 0, last_run_at = ? WHERE id = ?")
                .bind(now)
                .bind(schedule_id)
                .execute(&self.pool)
                .await?;
        } else {
            sqlx::query(
                "UPDATE ai_schedules
                 SET failures = failures + 1, last_run_at = ?,
                     enabled = CASE WHEN failures + 1 >= ? THEN 0 ELSE enabled END
                 WHERE id = ?",
            )
            .bind(now)
            .bind(MAX_CONSECUTIVE_FAILURES)
            .bind(schedule_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }
}

#[derive(Debug, sqlx::FromRow)]
struct ScheduleRow {
    id: i64,
    user_id: i64,
    kind: String,
    hour: i64,
    minute: i64,
    title: String,
    steps: String,
    next_run_at: f64,
    enabled: i64,
    failures: i64,
    last_run_at: f64,
    anchor_day: i64,
}

impl ScheduleRow {
    fn decode(self) -> Result<ScheduledRun> {
        let steps: Vec<PlanAction> = serde_json::from_str(&self.steps)?;
        Ok(ScheduledRun {
            id: self.id,
            user_id: self.user_id,
            kind: self.kind,
            hour: u8::try_from(self.hour).map_err(|_| anyhow!("invalid schedule hour"))?,
            minute: u8::try_from(self.minute).map_err(|_| anyhow!("invalid schedule minute"))?,
            title: self.title,
            steps,
            next_run_at: self.next_run_at,
            enabled: self.enabled != 0,
            failures: self.failures,
            last_run_at: self.last_run_at,
            anchor_day: u8::try_from(self.anchor_day).map_err(|_| anyhow!("invalid anchor day"))?,
        })
    }
}

fn validate_schedule(
    user_id: i64,
    kind: &str,
    hour: u8,
    minute: u8,
    steps: &[PlanAction],
) -> Result<()> {
    if user_id <= 0 {
        return Err(anyhow!("lịch cần chủ sở hữu hợp lệ"));
    }
    if !matches!(kind, "daily" | "weekly" | "monthly") {
        return Err(anyhow!("loại lịch không hợp lệ"));
    }
    if hour > 23 || minute > 59 {
        return Err(anyhow!("giờ không hợp lệ (0–23h, 0–59p)"));
    }
    if steps.is_empty() || steps.len() > MAX_PLAN_STEPS {
        return Err(anyhow!("lịch phải có từ 1 đến {MAX_PLAN_STEPS} bước"));
    }
    let mut total = 0_i64;
    for action in steps {
        let amount = action.amount();
        if amount <= 0 {
            return Err(anyhow!("số tiền mỗi bước phải lớn hơn 0"));
        }
        if let PlanAction::Transfer { receiver_id, .. } = action {
            if *receiver_id <= 0 || *receiver_id == user_id {
                return Err(anyhow!("không thể chuyển tiền cho chính mình"));
            }
        }
        total = total
            .checked_add(amount)
            .ok_or_else(|| anyhow!("tổng tiền vượt giới hạn hệ thống"))?;
    }
    if total > MAX_PLAN_TOTAL {
        return Err(anyhow!("tổng tiền vượt giới hạn kế hoạch"));
    }
    Ok(())
}

pub fn next_occurrence(
    kind: &str,
    hour: u8,
    minute: u8,
    after: f64,
    anchor_day: u8,
) -> Result<f64> {
    let offset =
        FixedOffset::east_opt(VIETNAM_OFFSET_SECONDS).ok_or_else(|| anyhow!("invalid timezone"))?;
    let now = vietnam_now(after)?;
    let mut base = offset
        .with_ymd_and_hms(
            now.year(),
            now.month(),
            now.day(),
            hour as u32,
            minute as u32,
            0,
        )
        .single()
        .ok_or_else(|| anyhow!("could not construct schedule time"))?;
    if base <= now {
        base = advance(base, kind, anchor_day)?;
    }
    Ok(base.timestamp() as f64)
}

fn vietnam_now(timestamp: f64) -> Result<DateTime<FixedOffset>> {
    let seconds = timestamp.floor() as i64;
    let nanos = ((timestamp - seconds as f64) * 1_000_000_000.0) as u32;
    let offset =
        FixedOffset::east_opt(VIETNAM_OFFSET_SECONDS).ok_or_else(|| anyhow!("invalid timezone"))?;
    offset
        .timestamp_opt(seconds, nanos)
        .single()
        .ok_or_else(|| anyhow!("invalid schedule timestamp"))
}

fn advance(
    moment: DateTime<FixedOffset>,
    kind: &str,
    anchor_day: u8,
) -> Result<DateTime<FixedOffset>> {
    match kind {
        "daily" => Ok(moment + Duration::days(1)),
        "weekly" => Ok(moment + Duration::days(7)),
        "monthly" => {
            let month_index = moment.year() * 12 + moment.month() as i32;
            let year = month_index / 12;
            let month = (month_index % 12 + 1) as u32;
            let next_month = chrono::NaiveDate::from_ymd_opt(year, month, 1)
                .ok_or_else(|| anyhow!("invalid next month"))?;
            let month_after = if next_month.month() == 12 {
                chrono::NaiveDate::from_ymd_opt(next_month.year() + 1, 1, 1)
            } else {
                chrono::NaiveDate::from_ymd_opt(next_month.year(), next_month.month() + 1, 1)
            }
            .ok_or_else(|| anyhow!("invalid month boundary"))?;
            let last_day = month_after
                .pred_opt()
                .map(|date| date.day())
                .ok_or_else(|| anyhow!("invalid month boundary"))?;
            let day = u32::from(anchor_day.max(1)).min(last_day);
            moment
                .timezone()
                .with_ymd_and_hms(
                    next_month.year(),
                    next_month.month(),
                    day,
                    moment.hour(),
                    moment.minute(),
                    0,
                )
                .single()
                .ok_or_else(|| anyhow!("could not advance monthly schedule"))
        }
        _ => Err(anyhow!("loại lịch không hợp lệ")),
    }
}

fn current_timestamp() -> f64 {
    Utc::now().timestamp_millis() as f64 / 1_000.0
}

#[cfg(test)]
mod tests {
    use super::{next_occurrence, AiScheduleRepository, MAX_CONSECUTIVE_FAILURES};
    use crate::open_sqlite_db;
    use chrono::{FixedOffset, TimeZone};
    use kai_ai::plan::PlanAction;

    fn date(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> f64 {
        FixedOffset::east_opt(7 * 3600)
            .unwrap()
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .unwrap()
            .timestamp() as f64
    }

    #[test]
    fn next_occurrence_uses_vietnam_time_and_monthly_anchor() {
        let next_daily = next_occurrence("daily", 9, 0, date(2026, 3, 10, 12, 0), 0).unwrap();
        assert_eq!(next_daily, date(2026, 3, 11, 9, 0));
        let february = next_occurrence("monthly", 9, 0, date(2026, 1, 31, 12, 0), 31).unwrap();
        assert_eq!(february, date(2026, 2, 28, 9, 0));
        let march = next_occurrence("monthly", 9, 0, february + 60.0, 31).unwrap();
        assert_eq!(march, date(2026, 3, 31, 9, 0));
        let leap_february = next_occurrence("monthly", 9, 0, date(2024, 1, 31, 12, 0), 31).unwrap();
        assert_eq!(leap_february, date(2024, 2, 29, 9, 0));
        let january = next_occurrence("monthly", 9, 0, date(2026, 12, 31, 12, 0), 31).unwrap();
        assert_eq!(january, date(2027, 1, 31, 9, 0));
    }

    #[tokio::test]
    async fn schedules_persist_are_owner_scoped_and_enforce_user_cap() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiScheduleRepository::new(pool.clone());
        for _ in 0..3 {
            repository
                .create(
                    7,
                    "daily",
                    9,
                    0,
                    "save",
                    vec![PlanAction::Deposit { amount: 25 }],
                )
                .await
                .unwrap();
        }
        assert!(repository
            .create(
                7,
                "daily",
                9,
                0,
                "fourth",
                vec![PlanAction::Deposit { amount: 25 }],
            )
            .await
            .is_err());
        let reopened = AiScheduleRepository::new(pool);
        assert_eq!(reopened.list_for(7).await.unwrap().len(), 3);
        assert!(reopened.list_for(8).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn due_schedule_is_claimed_once_and_failure_limit_disables_it() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiScheduleRepository::new(pool.clone());
        let run = repository
            .create(
                7,
                "daily",
                9,
                0,
                "save",
                vec![PlanAction::Deposit { amount: 25 }],
            )
            .await
            .unwrap();
        sqlx::query("UPDATE ai_schedules SET next_run_at = 0 WHERE id = ?")
            .bind(run.id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(repository.claim_due(5).await.unwrap().len(), 1);
        assert!(repository.claim_due(5).await.unwrap().is_empty());
        for _ in 0..MAX_CONSECUTIVE_FAILURES {
            repository.mark_result(run.id, false).await.unwrap();
        }
        assert!(repository.list_for(7).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn concurrent_claimers_cannot_claim_the_same_due_schedule() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiScheduleRepository::new(pool.clone());
        let run = repository
            .create(
                7,
                "daily",
                9,
                0,
                "save",
                vec![PlanAction::Deposit { amount: 25 }],
            )
            .await
            .unwrap();
        sqlx::query("UPDATE ai_schedules SET next_run_at = 0 WHERE id = ?")
            .bind(run.id)
            .execute(&pool)
            .await
            .unwrap();

        let (first, second) = tokio::join!(repository.claim_due(5), repository.claim_due(5));
        let first = first.unwrap();
        let second = second.unwrap();
        assert_eq!(first.len() + second.len(), 1);
    }
}
