#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Abstraction over wall-clock time for deterministic unit and property tests.
pub trait Clock: Send + Sync {
    fn now_utc(&self) -> DateTime<Utc>;

    fn now_unix_secs(&self) -> i64 {
        self.now_utc().timestamp()
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BuildInfo {
    pub app_name: String,
    pub version: String,
    pub built_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Error)]
pub enum KaiError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("database error: {0}")]
    Database(String),
    #[error("security error: {0}")]
    Security(String),
    #[error("runtime error: {0}")]
    Runtime(String),
}

pub type KaiResult<T> = Result<T, KaiError>;

pub fn app_name() -> &'static str {
    "KaiAI"
}

pub fn version() -> &'static str {
    "0.1.0"
}
