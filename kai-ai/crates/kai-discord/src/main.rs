#![forbid(unsafe_code)]

use anyhow::Result;
use kai_discord::build_connected_runtime;
use kai_scheduler::{
    BackupHandler, CleanupExpiredHandler, GiveawayHandler, JobRegistry, ReminderHandler,
    SchedulerRepository, SystemClock, Worker,
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(error) => {
                tracing::warn!(%error, "SIGTERM subscription unavailable");
                if let Err(error) = tokio::signal::ctrl_c().await {
                    tracing::warn!(%error, "SIGINT subscription unavailable");
                }
            }
        }
    }
    #[cfg(windows)]
    {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::warn!(%error, "SIGINT subscription unavailable");
        }
    }
}
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let runtime = build_connected_runtime().await?;
    let pool = runtime.pool();
    let scheduler_shutdown = CancellationToken::new();
    let scheduler_supervisor = if runtime.config.scheduler_enabled {
        if let Some(pool) = pool.clone() {
            let repo = SchedulerRepository::new(pool.clone());
            if let Err(error) = repo.ensure_schema().await {
                tracing::warn!(%error, "Scheduler queue schema could not initialize");
            } else {
                let now = chrono::Utc::now().timestamp();
                let _ = repo
                    .enqueue(
                        "cleanup_expired",
                        now,
                        &serde_json::json!({}),
                        5,
                        Some("startup_cleanup_expired"),
                    )
                    .await;
                let _ = repo
                    .enqueue(
                        "reminder_due",
                        now,
                        &serde_json::json!({}),
                        5,
                        Some("startup_reminder_due"),
                    )
                    .await;
                let _ = repo
                    .enqueue(
                        "giveaway_due",
                        now,
                        &serde_json::json!({}),
                        5,
                        Some("startup_giveaway_due"),
                    )
                    .await;
                let _ = repo
                    .enqueue(
                        "backup_due",
                        now + 86_400,
                        &serde_json::json!({"backup_dir":"data/backups","stem":"kai"}),
                        5,
                        Some("startup_backup_due"),
                    )
                    .await;
            }
            let mut registry = JobRegistry::default();
            registry.register("cleanup_expired", Arc::new(CleanupExpiredHandler));
            registry.register("reminder_due", Arc::new(ReminderHandler));
            registry.register("giveaway_due", Arc::new(GiveawayHandler));
            registry.register("backup_due", Arc::new(BackupHandler));
            let registry = Arc::new(registry);
            let shutdown = scheduler_shutdown.clone();
            Some(tokio::spawn(async move {
                loop {
                    if shutdown.is_cancelled() {
                        break;
                    }
                    let worker = Worker::new(pool.clone(), registry.clone(), Arc::new(SystemClock));
                    let worker_shutdown = shutdown.clone();
                    let worker_task =
                        tokio::spawn(async move { worker.run(worker_shutdown).await });
                    tokio::select! {
                        outcome = worker_task => {
                            match outcome {
                                Ok(Ok(())) => tracing::info!("Scheduler worker stopped"),
                                Ok(Err(error)) => tracing::warn!(%error, "Scheduler worker exited with an error"),
                                Err(error) => tracing::warn!(%error, "Scheduler worker panicked"),
                            }
                        }
                        _ = shutdown.cancelled() => break,
                    }
                    if shutdown.is_cancelled() {
                        break;
                    }
                    tracing::warn!("Scheduler worker restarting after backoff");
                    tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                }
            }))
        } else {
            None
        }
    } else {
        tracing::info!("Scheduler disabled by SCHEDULER_ENABLED");
        None
    };
    if runtime.config.web_enabled {
        let config = runtime.config.clone();
        let commands = runtime.web_commands();
        let started_at = runtime.started_at();
        tokio::select! {
            result = runtime.start() => result?,
            result = kai_web::serve(config, pool.clone(), commands, started_at) => result?,
            _ = shutdown_signal() => {
                tracing::info!("Shutdown signal received for KaiAI bot");
            }
        }
    } else {
        tokio::select! {
            result = runtime.start() => result?,
            _ = shutdown_signal() => {
                tracing::info!("Shutdown signal received for KaiAI bot");
            }
        }
    }

    scheduler_shutdown.cancel();
    if let Some(supervisor) = scheduler_supervisor {
        match tokio::time::timeout(std::time::Duration::from_secs(5), supervisor).await {
            Ok(Ok(())) => tracing::info!("Scheduler supervisor stopped"),
            Ok(Err(error)) => tracing::warn!(%error, "Scheduler supervisor stopped with error"),
            Err(_) => tracing::warn!("Scheduler supervisor stop timed out"),
        }
    }
    if let Some(pool) = pool {
        pool.close().await;
    }
    Ok(())
}
