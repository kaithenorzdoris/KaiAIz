use anyhow::{anyhow, Result};
use chrono::Utc;
use getrandom::getrandom;
use sqlx::SqlitePool;

pub const PENDING_ACTION_TTL_SECONDS: f64 = 60.0;
pub const MAX_PENDING_ACTIONS_PER_USER: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct PendingActionRecord {
    pub token: String,
    pub owner_id: i64,
    pub action_json: String,
    pub created_at: f64,
    pub expires_at: f64,
}

#[derive(Debug, Clone)]
pub struct AiPendingActionRepository {
    pool: SqlitePool,
}

impl AiPendingActionRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS ai_pending_actions (
                token TEXT PRIMARY KEY,
                owner_id INTEGER NOT NULL,
                action_json TEXT NOT NULL,
                created_at REAL NOT NULL,
                expires_at REAL NOT NULL
            )",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS idx_ai_pending_actions_owner_created
             ON ai_pending_actions(owner_id, created_at)",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn create(&self, owner_id: i64, action_json: &str) -> Result<PendingActionRecord> {
        if owner_id <= 0 {
            return Err(anyhow!("action owner must be a positive user ID"));
        }
        if action_json.trim().is_empty() {
            return Err(anyhow!("action payload must not be empty"));
        }
        self.ensure_schema().await?;
        let now = current_timestamp();
        let token = new_token()?;
        let mut transaction = self.pool.begin().await?;
        sqlx::query("DELETE FROM ai_pending_actions WHERE expires_at <= ?")
            .bind(now)
            .execute(&mut *transaction)
            .await?;
        let mut owned = sqlx::query_as::<_, (String,)>(
            "SELECT token FROM ai_pending_actions
             WHERE owner_id = ? ORDER BY created_at ASC",
        )
        .bind(owner_id)
        .fetch_all(&mut *transaction)
        .await?;
        while owned.len() >= MAX_PENDING_ACTIONS_PER_USER {
            let (oldest_token,) = owned.remove(0);
            sqlx::query("DELETE FROM ai_pending_actions WHERE token = ? AND owner_id = ?")
                .bind(oldest_token)
                .bind(owner_id)
                .execute(&mut *transaction)
                .await?;
        }

        let record = PendingActionRecord {
            token,
            owner_id,
            action_json: action_json.to_string(),
            created_at: now,
            expires_at: now + PENDING_ACTION_TTL_SECONDS,
        };
        sqlx::query(
            "INSERT INTO ai_pending_actions(token, owner_id, action_json, created_at, expires_at)
             VALUES(?, ?, ?, ?, ?)",
        )
        .bind(&record.token)
        .bind(record.owner_id)
        .bind(&record.action_json)
        .bind(record.created_at)
        .bind(record.expires_at)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(record)
    }

    pub async fn list_for(&self, owner_id: i64) -> Result<Vec<PendingActionRecord>> {
        validate_owner(owner_id)?;
        self.ensure_schema().await?;
        let now = current_timestamp();
        sqlx::query("DELETE FROM ai_pending_actions WHERE expires_at <= ?")
            .bind(now)
            .execute(&self.pool)
            .await?;
        let rows = sqlx::query_as::<_, (String, i64, String, f64, f64)>(
            "SELECT token, owner_id, action_json, created_at, expires_at
             FROM ai_pending_actions WHERE owner_id = ? ORDER BY created_at DESC",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(token, owner_id, action_json, created_at, expires_at)| PendingActionRecord {
                    token,
                    owner_id,
                    action_json,
                    created_at,
                    expires_at,
                },
            )
            .collect())
    }

    pub async fn take(&self, owner_id: i64, token: &str) -> Result<Option<PendingActionRecord>> {
        validate_owner(owner_id)?;
        self.ensure_schema().await?;
        let now = current_timestamp();
        let mut transaction = self.pool.begin().await?;
        let row: Option<(String, i64, String, f64, f64)> = sqlx::query_as(
            "SELECT token, owner_id, action_json, created_at, expires_at
             FROM ai_pending_actions
             WHERE token = ? AND owner_id = ? AND expires_at > ?",
        )
        .bind(token)
        .bind(owner_id)
        .bind(now)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((token, owner_id, action_json, created_at, expires_at)) = row else {
            transaction.rollback().await?;
            return Ok(None);
        };
        let deleted = sqlx::query(
            "DELETE FROM ai_pending_actions WHERE token = ? AND owner_id = ? AND expires_at > ?",
        )
        .bind(&token)
        .bind(owner_id)
        .bind(now)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        transaction.commit().await?;
        if deleted != 1 {
            return Ok(None);
        }
        Ok(Some(PendingActionRecord {
            token,
            owner_id,
            action_json,
            created_at,
            expires_at,
        }))
    }

    pub async fn cancel(&self, owner_id: i64, token: &str) -> Result<bool> {
        validate_owner(owner_id)?;
        self.ensure_schema().await?;
        let now = current_timestamp();
        let deleted = sqlx::query(
            "DELETE FROM ai_pending_actions
             WHERE token = ? AND owner_id = ? AND expires_at > ?",
        )
        .bind(token)
        .bind(owner_id)
        .bind(now)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(deleted == 1)
    }

    pub async fn cancel_all(&self, owner_id: i64) -> Result<u64> {
        validate_owner(owner_id)?;
        self.ensure_schema().await?;
        let now = current_timestamp();
        let mut transaction = self.pool.begin().await?;
        sqlx::query("DELETE FROM ai_pending_actions WHERE expires_at <= ?")
            .bind(now)
            .execute(&mut *transaction)
            .await?;
        let deleted = sqlx::query("DELETE FROM ai_pending_actions WHERE owner_id = ?")
            .bind(owner_id)
            .execute(&mut *transaction)
            .await?
            .rows_affected();
        transaction.commit().await?;
        Ok(deleted)
    }
}

fn validate_owner(owner_id: i64) -> Result<()> {
    if owner_id <= 0 {
        return Err(anyhow!("action owner must be a positive user ID"));
    }
    Ok(())
}

fn new_token() -> Result<String> {
    let mut bytes = [0_u8; 18];
    getrandom(&mut bytes)
        .map_err(|error| anyhow!("secure random token generation failed: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn current_timestamp() -> f64 {
    Utc::now().timestamp_micros() as f64 / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::{AiPendingActionRepository, MAX_PENDING_ACTIONS_PER_USER};
    use crate::open_sqlite_db;

    #[tokio::test]
    async fn pending_actions_survive_repository_recreation_and_are_owner_scoped() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiPendingActionRepository::new(pool.clone());
        let action = r#"{"type":"deposit","amount":25}"#;
        let proposal = repository.create(7, action).await.unwrap();

        let reopened = AiPendingActionRepository::new(pool);
        let listed = reopened.list_for(7).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].action_json, action);
        assert!(reopened.take(8, &proposal.token).await.unwrap().is_none());
        assert!(reopened.take(7, &proposal.token).await.unwrap().is_some());
        assert!(reopened.take(7, &proposal.token).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn pending_actions_are_capped_and_cancellable_per_owner() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiPendingActionRepository::new(pool);
        let mut tokens = Vec::new();
        for _ in 0..=MAX_PENDING_ACTIONS_PER_USER {
            tokens.push(
                repository
                    .create(7, r#"{"type":"deposit","amount":25}"#)
                    .await
                    .unwrap()
                    .token,
            );
        }
        repository
            .create(8, r#"{"type":"deposit","amount":25}"#)
            .await
            .unwrap();

        assert_eq!(
            repository.list_for(7).await.unwrap().len(),
            MAX_PENDING_ACTIONS_PER_USER
        );
        assert!(repository
            .take(7, tokens.first().unwrap())
            .await
            .unwrap()
            .is_none());
        assert!(repository.cancel(7, tokens.last().unwrap()).await.unwrap());
        assert_eq!(repository.cancel_all(7).await.unwrap(), 2);
        assert_eq!(repository.list_for(8).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn expired_actions_cannot_be_taken_or_listed() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repository = AiPendingActionRepository::new(pool.clone());
        let proposal = repository
            .create(7, r#"{"type":"deposit","amount":25}"#)
            .await
            .unwrap();
        sqlx::query("UPDATE ai_pending_actions SET expires_at = 0 WHERE token = ?")
            .bind(&proposal.token)
            .execute(&pool)
            .await
            .unwrap();

        assert!(repository.take(7, &proposal.token).await.unwrap().is_none());
        assert!(repository.list_for(7).await.unwrap().is_empty());
    }
}
