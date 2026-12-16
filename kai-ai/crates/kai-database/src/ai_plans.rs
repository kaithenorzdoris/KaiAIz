use anyhow::{anyhow, Result};
use chrono::Utc;
use kai_ai::plan::{Plan, PlanStatus, PlanStepStatus, MAX_PLANS_PER_USER, PLAN_TTL};
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct AiPlanRepository {
    pool: SqlitePool,
}

impl AiPlanRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS ai_plans (
                token TEXT PRIMARY KEY,
                owner_id INTEGER NOT NULL,
                status TEXT NOT NULL,
                created_at REAL NOT NULL,
                expires_at REAL NOT NULL,
                plan_json TEXT NOT NULL
            )",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS idx_ai_plans_owner_status_time
             ON ai_plans(owner_id, status, created_at)",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn create(&self, plan: &Plan) -> Result<()> {
        if plan.user_id <= 0 || plan.token.trim().is_empty() {
            return Err(anyhow!("lộ trình cần chủ sở hữu và mã hợp lệ"));
        }
        if plan.status != PlanStatus::Pending {
            return Err(anyhow!("chỉ có thể lưu lộ trình ở trạng thái chờ"));
        }
        self.ensure_schema().await?;
        let now = current_timestamp();
        let expires_at = plan.created_at + PLAN_TTL.as_secs_f64();
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "DELETE FROM ai_plans
             WHERE status IN ('done', 'failed', 'cancelled')
                OR (status = 'pending' AND expires_at <= ?)",
        )
        .bind(now)
        .execute(&mut *transaction)
        .await?;

        let mut pending = sqlx::query_as::<_, (String,)>(
            "SELECT token FROM ai_plans
             WHERE owner_id = ? AND status = 'pending' AND expires_at > ?
             ORDER BY created_at ASC",
        )
        .bind(plan.user_id)
        .bind(now)
        .fetch_all(&mut *transaction)
        .await?;
        while pending.len() >= MAX_PLANS_PER_USER {
            let (token,) = pending.remove(0);
            sqlx::query("DELETE FROM ai_plans WHERE token = ? AND status = 'pending'")
                .bind(token)
                .execute(&mut *transaction)
                .await?;
        }

        let plan_json = serde_json::to_string(plan)?;
        sqlx::query(
            "INSERT INTO ai_plans(token, owner_id, status, created_at, expires_at, plan_json)
             VALUES(?, ?, 'pending', ?, ?, ?)",
        )
        .bind(&plan.token)
        .bind(plan.user_id)
        .bind(plan.created_at)
        .bind(expires_at)
        .bind(plan_json)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn get(&self, owner_id: i64, token: &str) -> Result<Option<Plan>> {
        self.ensure_schema().await?;
        let row: Option<(String, f64, String)> = sqlx::query_as(
            "SELECT status, expires_at, plan_json FROM ai_plans
             WHERE token = ? AND owner_id = ?",
        )
        .bind(token)
        .bind(owner_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some((status, expires_at, plan_json)) = row else {
            return Ok(None);
        };
        if status == "pending" && expires_at <= current_timestamp() {
            return Ok(None);
        }
        Ok(Some(serde_json::from_str(&plan_json)?))
    }

    pub async fn list_for(&self, owner_id: i64) -> Result<Vec<Plan>> {
        self.ensure_schema().await?;
        let now = current_timestamp();
        sqlx::query(
            "DELETE FROM ai_plans
             WHERE status IN ('done', 'failed', 'cancelled')
                OR (status = 'pending' AND expires_at <= ?)",
        )
        .bind(now)
        .execute(&self.pool)
        .await?;
        let rows = sqlx::query_as::<_, (String,)>(
            "SELECT plan_json FROM ai_plans
             WHERE owner_id = ? ORDER BY created_at DESC",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(plan_json,)| serde_json::from_str(&plan_json).map_err(Into::into))
            .collect()
    }

    pub async fn cancel(&self, owner_id: i64, token: &str) -> Result<bool> {
        self.ensure_schema().await?;
        let now = current_timestamp();
        let mut transaction = self.pool.begin().await?;
        let row: Option<(String, f64, String)> = sqlx::query_as(
            "SELECT status, expires_at, plan_json FROM ai_plans
             WHERE token = ? AND owner_id = ?",
        )
        .bind(token)
        .bind(owner_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((status, expires_at, plan_json)) = row else {
            transaction.rollback().await?;
            return Ok(false);
        };
        if status != "pending" || expires_at <= now {
            transaction.rollback().await?;
            return Ok(false);
        }
        let mut plan: Plan = serde_json::from_str(&plan_json)?;
        plan.status = PlanStatus::Cancelled;
        let updated = sqlx::query(
            "UPDATE ai_plans SET status = 'cancelled', plan_json = ?
             WHERE token = ? AND owner_id = ? AND status = 'pending' AND expires_at > ?",
        )
        .bind(serde_json::to_string(&plan)?)
        .bind(token)
        .bind(owner_id)
        .bind(now)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        transaction.commit().await?;
        Ok(updated == 1)
    }

    pub async fn begin_run(&self, owner_id: i64, token: &str) -> Result<Plan> {
        self.ensure_schema().await?;
        let now = current_timestamp();
        let mut transaction = self.pool.begin().await?;
        let row: Option<(String, f64, String)> = sqlx::query_as(
            "SELECT status, expires_at, plan_json FROM ai_plans
             WHERE token = ? AND owner_id = ?",
        )
        .bind(token)
        .bind(owner_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((status, expires_at, plan_json)) = row else {
            transaction.rollback().await?;
            return Err(anyhow!(
                "không tìm thấy lộ trình, đã hết hạn hoặc không phải của bạn"
            ));
        };
        if status != "pending" || expires_at <= now {
            transaction.rollback().await?;
            return Err(anyhow!("lộ trình không ở trạng thái chờ chạy"));
        }
        let mut plan: Plan = serde_json::from_str(&plan_json)?;
        if !plan.is_runnable() {
            transaction.rollback().await?;
            return Err(anyhow!("lộ trình không có bước nào chờ chạy"));
        }
        plan.status = PlanStatus::Running;
        let updated = sqlx::query(
            "UPDATE ai_plans SET status = 'running', plan_json = ?
             WHERE token = ? AND owner_id = ? AND status = 'pending' AND expires_at > ?",
        )
        .bind(serde_json::to_string(&plan)?)
        .bind(token)
        .bind(owner_id)
        .bind(now)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        if updated != 1 {
            transaction.rollback().await?;
            return Err(anyhow!("lộ trình vừa được xử lý ở một yêu cầu khác"));
        }
        transaction.commit().await?;
        Ok(plan)
    }

    pub async fn set_step_status(
        &self,
        token: &str,
        index: usize,
        status: PlanStepStatus,
        message: &str,
    ) -> Result<()> {
        self.ensure_schema().await?;
        let mut transaction = self.pool.begin().await?;
        let row: Option<(String,)> =
            sqlx::query_as("SELECT plan_json FROM ai_plans WHERE token = ? AND status = 'running'")
                .bind(token)
                .fetch_optional(&mut *transaction)
                .await?;
        let Some((plan_json,)) = row else {
            transaction.rollback().await?;
            return Err(anyhow!("không tìm thấy lộ trình đang chạy"));
        };
        let mut plan: Plan = serde_json::from_str(&plan_json)?;
        let step = plan
            .steps
            .get_mut(index)
            .ok_or_else(|| anyhow!("vị trí bước lộ trình không hợp lệ"))?;
        step.status = status;
        step.message = message.chars().take(120).collect();
        sqlx::query("UPDATE ai_plans SET plan_json = ? WHERE token = ? AND status = 'running'")
            .bind(serde_json::to_string(&plan)?)
            .bind(token)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn finish(&self, token: &str, status: PlanStatus) -> Result<()> {
        self.ensure_schema().await?;
        if !matches!(status, PlanStatus::Done | PlanStatus::Failed) {
            return Err(anyhow!("trạng thái kết thúc lộ trình không hợp lệ"));
        }
        let mut transaction = self.pool.begin().await?;
        let row: Option<(String,)> =
            sqlx::query_as("SELECT plan_json FROM ai_plans WHERE token = ? AND status = 'running'")
                .bind(token)
                .fetch_optional(&mut *transaction)
                .await?;
        let Some((plan_json,)) = row else {
            transaction.rollback().await?;
            return Err(anyhow!("không tìm thấy lộ trình đang chạy"));
        };
        let mut plan: Plan = serde_json::from_str(&plan_json)?;
        plan.status = status;
        sqlx::query(
            "UPDATE ai_plans SET status = ?, plan_json = ? WHERE token = ? AND status = 'running'",
        )
        .bind(status_name(status))
        .bind(serde_json::to_string(&plan)?)
        .bind(token)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn recover_running(&self) -> Result<u64> {
        self.ensure_schema().await?;
        let mut transaction = self.pool.begin().await?;
        let rows = sqlx::query_as::<_, (String, String)>(
            "SELECT token, plan_json FROM ai_plans WHERE status = 'running'",
        )
        .fetch_all(&mut *transaction)
        .await?;
        for (token, plan_json) in &rows {
            let mut plan: Plan = serde_json::from_str(plan_json)?;
            plan.status = PlanStatus::Interrupted;
            sqlx::query(
                "UPDATE ai_plans SET status = 'interrupted', plan_json = ?
                 WHERE token = ? AND status = 'running'",
            )
            .bind(serde_json::to_string(&plan)?)
            .bind(token)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(rows.len() as u64)
    }
}

fn status_name(status: PlanStatus) -> &'static str {
    match status {
        PlanStatus::Pending => "pending",
        PlanStatus::Running => "running",
        PlanStatus::Done => "done",
        PlanStatus::Failed => "failed",
        PlanStatus::Cancelled => "cancelled",
        PlanStatus::Interrupted => "interrupted",
    }
}

fn current_timestamp() -> f64 {
    Utc::now().timestamp_millis() as f64 / 1_000.0
}

#[cfg(test)]
mod tests {
    use super::{AiPlanRepository, MAX_PLANS_PER_USER};
    use crate::open_sqlite_db;
    use kai_ai::plan::{PlanAction, PlanStatus, PlanStepStatus, PlanStore};

    fn new_plan(user_id: i64, amount: i64) -> kai_ai::plan::Plan {
        PlanStore::default()
            .create(user_id, "test plan", vec![PlanAction::Deposit { amount }])
            .unwrap()
    }

    #[tokio::test]
    async fn plans_persist_and_remain_owner_scoped_across_repository_instances() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let first = AiPlanRepository::new(pool.clone());
        let plan = new_plan(7, 25);
        first.create(&plan).await.unwrap();

        let reopened = AiPlanRepository::new(pool);
        let loaded = reopened.get(7, &plan.token).await.unwrap().unwrap();
        assert_eq!(loaded.token, plan.token);
        assert_eq!(loaded.steps, plan.steps);
        assert!(reopened.get(8, &plan.token).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn persisted_pending_plans_are_capped_per_owner() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiPlanRepository::new(pool);
        let mut tokens = Vec::new();
        for _ in 0..=MAX_PLANS_PER_USER {
            let plan = new_plan(7, 25);
            tokens.push(plan.token.clone());
            repository.create(&plan).await.unwrap();
        }

        assert_eq!(
            repository.list_for(7).await.unwrap().len(),
            MAX_PLANS_PER_USER
        );
        assert!(repository
            .get(7, tokens.first().unwrap())
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn persisted_plan_can_be_started_once_and_step_updates_survive_reload() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiPlanRepository::new(pool.clone());
        let plan = new_plan(7, 25);
        repository.create(&plan).await.unwrap();

        assert_eq!(
            repository.begin_run(7, &plan.token).await.unwrap().status,
            PlanStatus::Running
        );
        assert!(repository.begin_run(7, &plan.token).await.is_err());
        repository
            .set_step_status(&plan.token, 0, PlanStepStatus::Running, "started")
            .await
            .unwrap();
        repository
            .set_step_status(&plan.token, 0, PlanStepStatus::Done, "done")
            .await
            .unwrap();
        repository
            .finish(&plan.token, PlanStatus::Done)
            .await
            .unwrap();

        let reopened = AiPlanRepository::new(pool);
        let loaded = reopened.get(7, &plan.token).await.unwrap().unwrap();
        assert_eq!(loaded.status, PlanStatus::Done);
        assert_eq!(loaded.steps[0].status, PlanStepStatus::Done);
    }

    #[tokio::test]
    async fn interrupted_running_plan_is_marked_and_never_automatically_restarted() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiPlanRepository::new(pool.clone());
        let plan = new_plan(7, 25);
        repository.create(&plan).await.unwrap();
        repository.begin_run(7, &plan.token).await.unwrap();
        repository
            .set_step_status(
                &plan.token,
                0,
                PlanStepStatus::Running,
                "transaction started",
            )
            .await
            .unwrap();

        let restarted = AiPlanRepository::new(pool);
        assert_eq!(restarted.recover_running().await.unwrap(), 1);
        let loaded = restarted.get(7, &plan.token).await.unwrap().unwrap();
        assert_eq!(loaded.status, PlanStatus::Interrupted);
        assert_eq!(loaded.steps[0].status, PlanStepStatus::Running);
        assert!(restarted.begin_run(7, &plan.token).await.is_err());
    }
}
