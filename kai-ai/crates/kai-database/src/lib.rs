#![forbid(unsafe_code)]

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use anyhow::Result;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
    SqlitePool,
};

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: "sqlite::memory:".to_string(),
            max_connections: 10,
        }
    }
}

pub mod ai_memory;
pub mod ai_pending_actions;
pub mod ai_plans;
pub mod ai_schedules;
pub mod audit;
pub mod business;
pub mod career;
pub mod games;
pub mod migration;
mod python_random;
pub mod realworld;
pub mod repositories;

fn normalize_sqlite_url(url: &str) -> String {
    if url.starts_with("sqlite::") || url.starts_with("sqlite://") {
        return url.to_string();
    }

    let path = std::path::Path::new(url);
    let normalized = path.to_string_lossy().replace('\\', "/");

    if path.is_absolute() && cfg!(windows) {
        format!("sqlite:///{}", normalized.trim_start_matches('/'))
    } else {
        format!("sqlite://{}", normalized)
    }
}

pub async fn open_sqlite_db(url: impl AsRef<str>) -> Result<SqlitePool> {
    let url = url.as_ref();
    if !url.starts_with("sqlite::") && !url.starts_with("file:") {
        let path = std::path::Path::new(url);
        ensure_parent_dir(path).await?;
    }

    let normalized_url = normalize_sqlite_url(url);
    let options = SqliteConnectOptions::from_str(&normalized_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(15));

    // Bộ nhớ dùng chung (`:memory:`) chia sẻ cache giữa các kết nối nên nhiều kết nối ghi schema cùng lúc
    // gây lỗi "database schema is locked". DB trong RAM chỉ dùng cho test/dev nên dùng đúng một kết nối.
    let max_connections = if normalized_url.contains(":memory:") {
        1
    } else {
        10
    };
    let pool = SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect_with(options)
        .await?;

    Ok(pool)
}

pub async fn ensure_parent_dir(path: impl AsRef<Path>) -> Result<()> {
    if let Some(parent) = path.as_ref().parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}
