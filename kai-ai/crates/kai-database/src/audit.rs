use anyhow::{anyhow, Result};
use chrono::Utc;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, SqlitePool};

#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct AuditEntry {
    pub id: i64,
    pub actor_id: i64,
    pub target_id: Option<i64>,
    pub action: String,
    pub before_json: String,
    pub after_json: String,
    pub prev_hash: String,
    pub row_hash: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct AuditRepository {
    pool: SqlitePool,
}

fn compute_row_hash(
    prev_hash: &str,
    actor_id: i64,
    target_id: Option<i64>,
    action: &str,
    before_json: &str,
    after_json: &str,
    created_at: i64,
) -> String {
    let target_str = target_id.map_or_else(|| "none".to_string(), |v| v.to_string());
    let payload = format!(
        "{prev_hash}|{actor_id}|{target_str}|{action}|{before_json}|{after_json}|{created_at}"
    );
    format!("{:x}", Sha256::digest(payload.as_bytes()))
}

impl AuditRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn append(
        &self,
        actor_id: i64,
        target_id: Option<i64>,
        action: &str,
        before_json: &serde_json::Value,
        after_json: &serde_json::Value,
    ) -> Result<AuditEntry> {
        let before_str = serde_json::to_string(before_json)?;
        let after_str = serde_json::to_string(after_json)?;
        let created_at = Utc::now().timestamp();

        let mut conn = self.pool.acquire().await?;
        sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await?;

        let prev_hash = sqlx::query_scalar::<_, String>(
            "SELECT row_hash FROM audit_log ORDER BY id DESC LIMIT 1",
        )
        .fetch_optional(&mut *conn)
        .await?
        .unwrap_or_else(|| "GENESIS".to_string());

        let row_hash = compute_row_hash(
            &prev_hash,
            actor_id,
            target_id,
            action,
            &before_str,
            &after_str,
            created_at,
        );

        let res = sqlx::query(
            "INSERT INTO audit_log(actor_id, target_id, action, before_json, after_json, prev_hash, row_hash, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(actor_id)
        .bind(target_id)
        .bind(action)
        .bind(&before_str)
        .bind(&after_str)
        .bind(&prev_hash)
        .bind(&row_hash)
        .bind(created_at)
        .execute(&mut *conn)
        .await;

        match res {
            Ok(done) => {
                let id = done.last_insert_rowid();
                sqlx::query("COMMIT").execute(&mut *conn).await?;
                Ok(AuditEntry {
                    id,
                    actor_id,
                    target_id,
                    action: action.to_string(),
                    before_json: before_str,
                    after_json: after_str,
                    prev_hash,
                    row_hash,
                    created_at,
                })
            }
            Err(err) => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                Err(err.into())
            }
        }
    }

    pub async fn verify_chain(&self) -> Result<usize> {
        let rows = sqlx::query_as::<_, AuditEntry>(
            "SELECT id, actor_id, target_id, action, before_json, after_json, prev_hash, row_hash, created_at
             FROM audit_log ORDER BY id ASC",
        )
        .fetch_all(&self.pool)
        .await?;

        let mut expected_prev = "GENESIS".to_string();
        for row in &rows {
            if row.prev_hash != expected_prev {
                return Err(anyhow!(
                    "audit_log chain broken at id {}: expected prev_hash={expected_prev}, got {}",
                    row.id,
                    row.prev_hash
                ));
            }
            let expected_hash = compute_row_hash(
                &row.prev_hash,
                row.actor_id,
                row.target_id,
                &row.action,
                &row.before_json,
                &row.after_json,
                row.created_at,
            );
            if row.row_hash != expected_hash {
                return Err(anyhow!("audit_log hash mismatch at id {}", row.id));
            }
            expected_prev = row.row_hash.clone();
        }
        Ok(rows.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_sqlite_db;

    #[tokio::test]
    async fn audit_log_chain_verifies_and_detects_tampering() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(include_str!(
            "../../../migrations/0002_scheduler_and_audit.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();

        let repo = AuditRepository::new(pool.clone());
        repo.append(
            1,
            Some(2),
            "reset",
            &serde_json::json!({"balance": 1000}),
            &serde_json::json!({"balance": 0}),
        )
        .await
        .unwrap();
        repo.append(
            1,
            Some(3),
            "ban",
            &serde_json::json!({}),
            &serde_json::json!({"reason": "spam"}),
        )
        .await
        .unwrap();

        assert_eq!(repo.verify_chain().await.unwrap(), 2);

        // Tamper with row 1
        sqlx::query("UPDATE audit_log SET action = 'edited' WHERE id = 1")
            .execute(&pool)
            .await
            .unwrap();
        assert!(repo.verify_chain().await.is_err());
    }
}
