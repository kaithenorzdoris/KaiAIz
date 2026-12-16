use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub struct Migration {
    pub version: u64,
    pub name: String,
    pub up_sql: String,
    pub down_sql: Option<String>,
}

pub async fn apply_migrations(pool: &SqlitePool, migrations: &[Migration]) -> Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );",
    )
    .execute(pool)
    .await?;

    for migration in migrations {
        let row: Option<(i64,)> =
            sqlx::query_as("SELECT version FROM schema_migrations WHERE version = ?")
                .bind(migration.version as i64)
                .fetch_optional(pool)
                .await?;

        if row.is_some() {
            continue;
        }

        sqlx::raw_sql(sqlx::AssertSqlSafe(migration.up_sql.clone()))
            .execute(pool)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version, name) VALUES(?, ?)")
            .bind(migration.version as i64)
            .bind(&migration.name)
            .execute(pool)
            .await?;
    }

    Ok(())
}

#[derive(Debug, Clone)]
pub struct BackupReport {
    pub path: PathBuf,
    pub sha256: String,
    pub integrity_ok: bool,
    pub size_bytes: u64,
}

/// Performs an online SQLite backup via `VACUUM INTO`, verifies `PRAGMA integrity_check`,
/// writes a `.sha256` sidecar, and rotates old backups (keeping the 7 newest).
pub async fn backup_database_online(
    pool: &SqlitePool,
    backup_dir: impl AsRef<Path>,
    stem: &str,
) -> Result<BackupReport> {
    let dir = backup_dir.as_ref();
    fs::create_dir_all(dir)?;

    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S_%3f");
    let backup_path = dir.join(format!("{stem}.{ts}.sqlite3.bak"));
    let backup_str = backup_path.to_string_lossy().to_string();

    sqlx::query("VACUUM INTO ?")
        .bind(&backup_str)
        .execute(pool)
        .await?;

    let verify_pool = crate::open_sqlite_db(&backup_str).await?;
    let integrity: String = sqlx::query_scalar("PRAGMA integrity_check;")
        .fetch_one(&verify_pool)
        .await?;
    verify_pool.close().await;

    let integrity_ok = integrity.trim().eq_ignore_ascii_case("ok");
    if !integrity_ok {
        let _ = fs::remove_file(&backup_path);
        anyhow::bail!("Backup integrity_check failed: {integrity}");
    }

    let bytes = fs::read(&backup_path)?;
    let size_bytes = bytes.len() as u64;
    let sha256 = format!("{:x}", Sha256::digest(&bytes));
    let sha_path = dir.join(format!("{stem}.{ts}.sqlite3.bak.sha256"));
    fs::write(&sha_path, format!("{sha256}  {}\n", backup_path.display()))?;

    let prefix = format!("{stem}.");
    let mut backups: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".sqlite3.bak"))
        })
        .collect();
    backups.sort();
    if backups.len() > 7 {
        for old in &backups[..backups.len() - 7] {
            let _ = fs::remove_file(old);
            let old_sha = PathBuf::from(format!("{}.sha256", old.display()));
            let _ = fs::remove_file(old_sha);
        }
    }

    Ok(BackupReport {
        path: backup_path,
        sha256,
        integrity_ok,
        size_bytes,
    })
}

pub async fn snapshot_database(db_path: impl AsRef<Path>) -> Result<Option<PathBuf>> {
    let path = db_path.as_ref();
    if !path.exists() {
        return Ok(None);
    }

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("kai_db");
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S_%3f");
    let backup = parent.join(format!("{stem}.{ts}.bak"));
    fs::copy(path, &backup)?;

    let bytes = fs::read(&backup)?;
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let sha_path = parent.join(format!("{stem}.{ts}.bak.sha256"));
    fs::write(&sha_path, format!("{hash}  {}\n", backup.display()))?;

    // Rotate old backups: keep the 7 most recent `.bak` snapshots for this stem.
    let prefix = format!("{stem}.");
    let mut backups: Vec<PathBuf> = fs::read_dir(parent)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".bak"))
        })
        .collect();
    backups.sort();
    if backups.len() > 7 {
        for old in &backups[..backups.len() - 7] {
            let _ = fs::remove_file(old);
            let old_sha = PathBuf::from(format!("{}.sha256", old.display()));
            let _ = fs::remove_file(old_sha);
        }
    }

    Ok(Some(backup))
}

#[cfg(test)]
mod tests {
    use super::{apply_migrations, Migration};
    use crate::open_sqlite_db;

    #[tokio::test]
    async fn applies_schema_migrations_once() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("db should open");
        let migrations = vec![Migration {
            version: 1,
            name: "init_users".to_string(),
            up_sql: "CREATE TABLE users (user_id INTEGER PRIMARY KEY, balance INTEGER NOT NULL DEFAULT 0, bank INTEGER NOT NULL DEFAULT 0);".to_string(),
            down_sql: Some("DROP TABLE users;".to_string()),
        }];

        apply_migrations(&pool, &migrations)
            .await
            .expect("migration should apply");
        apply_migrations(&pool, &migrations)
            .await
            .expect("same migration should be idempotent");

        let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM schema_migrations")
            .fetch_one(&pool)
            .await
            .expect("schema migration count should exist");
        assert_eq!(count, 1);

        let table_exists = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='users'",
        )
        .fetch_one(&pool)
        .await
        .expect("users table should exist");
        assert_eq!(table_exists, 1);
    }

    #[tokio::test]
    async fn online_backup_passes_integrity_check_and_writes_sha256() {
        let dir = std::env::temp_dir().join(format!(
            "kaiai_backup_test_{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("live.sqlite3");
        let pool = open_sqlite_db(db_path.to_string_lossy()).await.unwrap();
        sqlx::query("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL);")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO items(name) VALUES ('kai')")
            .execute(&pool)
            .await
            .unwrap();

        let backup_dir = dir.join("backups");
        let report = super::backup_database_online(&pool, &backup_dir, "live")
            .await
            .unwrap();

        assert!(report.integrity_ok);
        assert!(report.size_bytes > 0);
        assert!(report.path.exists());
        let sha_sidecar = std::path::PathBuf::from(format!("{}.sha256", report.path.display()));
        assert!(sha_sidecar.exists());

        pool.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn economy_check_migration_preserves_positive_balances_and_enforces_check() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        let migrations = vec![Migration {
            version: 1,
            name: "foundation".to_string(),
            up_sql: include_str!("../../../migrations/0001_foundation.sql").to_string(),
            down_sql: None,
        }];
        apply_migrations(&pool, &migrations)
            .await
            .expect("foundation migration should apply");
        sqlx::query("INSERT INTO users(user_id,balance,bank) VALUES(1,500,200),(2,300,100)")
            .execute(&pool)
            .await
            .expect("legacy rows should insert");

        let economy_migration = Migration {
            version: 4,
            name: "economy_check".to_string(),
            up_sql: include_str!("../../../migrations/0004_economy_check.sql").to_string(),
            down_sql: None,
        };
        apply_migrations(&pool, &[economy_migration])
            .await
            .expect("economy check migration should rebuild users");

        let balances: Vec<(i64, i64)> =
            sqlx::query_as("SELECT balance, bank FROM users ORDER BY user_id")
                .fetch_all(&pool)
                .await
                .expect("balances should be readable");
        assert_eq!(balances, vec![(500, 200), (300, 100)]);
        assert!(sqlx::query("UPDATE users SET balance=-1 WHERE user_id=1")
            .execute(&pool)
            .await
            .is_err());
    }
}
