use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tokio::sync::{Mutex as AsyncMutex, Semaphore};

use crate::provider::{AiCompletionRequest, AiCompletionResponse, Provider, ProviderError};

pub const MAX_ATTEMPTS: usize = 2;
pub const BASE_BACKOFF: Duration = Duration::from_millis(500);
pub const MAX_BACKOFF: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageStats {
    pub requests: u64,
    pub successes: u64,
    pub failures: u64,
    pub fallbacks: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub total_latency: f64,
    pub by_provider: HashMap<String, u64>,
}

impl UsageStats {
    pub fn average_latency(&self) -> f64 {
        if self.successes == 0 {
            0.0
        } else {
            self.total_latency / self.successes as f64
        }
    }

    pub fn snapshot(&self) -> HashMap<String, f64> {
        HashMap::from([
            ("requests".to_string(), self.requests as f64),
            ("successes".to_string(), self.successes as f64),
            ("failures".to_string(), self.failures as f64),
            ("fallbacks".to_string(), self.fallbacks as f64),
            ("tokens_in".to_string(), self.tokens_in as f64),
            ("tokens_out".to_string(), self.tokens_out as f64),
            (
                "avg_latency".to_string(),
                (self.average_latency() * 1_000.0).round() / 1_000.0,
            ),
        ])
    }
}

struct BudgetState {
    users: HashMap<u64, (u64, Instant)>,
    global: (u64, Instant),
}

pub struct TokenBudget {
    per_user: u64,
    global_limit: u64,
    window: Duration,
    state: AsyncMutex<BudgetState>,
}

impl TokenBudget {
    pub fn new(per_user: u64, global_limit: u64, window: Duration) -> Self {
        let now = Instant::now();
        Self {
            per_user,
            global_limit,
            window,
            state: AsyncMutex::new(BudgetState {
                users: HashMap::new(),
                global: (0, now),
            }),
        }
    }

    pub async fn check(&self, user_id: u64, estimated: u64) -> Option<String> {
        let now = Instant::now();
        let mut state = self.state.lock().await;
        state
            .users
            .retain(|_, (_, timestamp)| now.saturating_duration_since(*timestamp) < self.window);
        if now.saturating_duration_since(state.global.1) >= self.window {
            state.global = (0, now);
        }
        let user_tokens = state
            .users
            .get(&user_id)
            .map(|(spent, _)| *spent)
            .unwrap_or(0);
        if user_tokens.saturating_add(estimated) > self.per_user {
            return Some(format!(
                "you have reached the AI usage limit ({} tokens per window)",
                self.per_user
            ));
        }
        if state.global.0.saturating_add(estimated) > self.global_limit {
            return Some("the bot has reached its global AI usage limit".to_string());
        }
        None
    }

    pub async fn consume(&self, user_id: u64, tokens: u64) {
        let now = Instant::now();
        let mut state = self.state.lock().await;
        let user_spent = state
            .users
            .get(&user_id)
            .filter(|(_, timestamp)| now.saturating_duration_since(*timestamp) < self.window)
            .map(|(spent, _)| *spent)
            .unwrap_or(0);
        state
            .users
            .insert(user_id, (user_spent.saturating_add(tokens), now));
        let global_spent = if now.saturating_duration_since(state.global.1) >= self.window {
            0
        } else {
            state.global.0
        };
        state.global = (global_spent.saturating_add(tokens), now);
    }

    pub async fn tracked_users(&self) -> usize {
        self.state.lock().await.users.len()
    }
}

#[derive(Clone)]
pub struct AiRouter {
    providers: Vec<Arc<dyn Provider>>,
    concurrency: Arc<Semaphore>,
    budget: Arc<TokenBudget>,
    estimate_tokens_per_char: u64,
    stats: Arc<Mutex<UsageStats>>,
    base_backoff: Duration,
    max_backoff: Duration,
}

impl std::fmt::Debug for AiRouter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AiRouter")
            .field(
                "providers",
                &self
                    .providers
                    .iter()
                    .map(|provider| provider.name())
                    .collect::<Vec<_>>(),
            )
            .field("available", &self.available_providers())
            .finish_non_exhaustive()
    }
}

impl AiRouter {
    pub fn new(providers: Vec<Arc<dyn Provider>>) -> Self {
        Self::with_settings(
            providers,
            3,
            40_000,
            4_000_000,
            Duration::from_secs(3_600),
            4,
        )
    }

    pub fn with_settings(
        providers: Vec<Arc<dyn Provider>>,
        concurrency: usize,
        per_user_token_budget: u64,
        global_token_budget: u64,
        budget_window: Duration,
        estimate_tokens_per_char: u64,
    ) -> Self {
        Self {
            providers,
            concurrency: Arc::new(Semaphore::new(concurrency.max(1))),
            budget: Arc::new(TokenBudget::new(
                per_user_token_budget,
                global_token_budget,
                budget_window,
            )),
            estimate_tokens_per_char: estimate_tokens_per_char.max(1),
            stats: Arc::new(Mutex::new(UsageStats::default())),
            base_backoff: BASE_BACKOFF,
            max_backoff: MAX_BACKOFF,
        }
    }

    pub fn available_providers(&self) -> Vec<&str> {
        self.providers
            .iter()
            .filter(|provider| provider.available())
            .map(|provider| provider.name())
            .collect()
    }

    pub fn describe(&self) -> String {
        if self.providers.is_empty() {
            return "no AI providers are configured".to_string();
        }
        self.providers
            .iter()
            .map(|provider| {
                format!(
                    "{}:{}",
                    provider.name(),
                    if provider.available() {
                        "ready"
                    } else {
                        "temporarily unavailable"
                    }
                )
            })
            .collect::<Vec<_>>()
            .join(" -> ")
    }

    pub async fn complete(&self, request: &AiCompletionRequest) -> AiCompletionResponse {
        self.update_stats(|stats| stats.requests = stats.requests.saturating_add(1));
        let estimated =
            (request.estimated_input_chars() as u64 / self.estimate_tokens_per_char).max(1);
        if let Some(reason) = self.budget.check(request.user_id, estimated).await {
            self.update_stats(|stats| stats.failures = stats.failures.saturating_add(1));
            return failed_response("", format!("budget: {reason}"));
        }

        let candidates = self
            .providers
            .iter()
            .filter(|provider| provider.available())
            .cloned()
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            self.update_stats(|stats| stats.failures = stats.failures.saturating_add(1));
            return failed_response(
                "",
                "AI is not configured or all providers are temporarily unavailable. Check OPENAI_API_KEY / GEMINI_API_KEY."
                    .to_string(),
            );
        }

        let mut last_error = String::new();
        for (index, provider) in candidates.iter().enumerate() {
            let result = self.call_with_retry(provider, request).await;
            match result {
                Ok(mut response) => {
                    if index > 0 {
                        self.update_stats(|stats| {
                            stats.fallbacks = stats.fallbacks.saturating_add(1)
                        });
                    }
                    self.update_stats(|stats| {
                        stats.successes = stats.successes.saturating_add(1);
                        stats.tokens_in = stats.tokens_in.saturating_add(response.tokens_in);
                        stats.tokens_out = stats.tokens_out.saturating_add(response.tokens_out);
                        stats.total_latency += response.latency;
                        let provider_name = if response.provider.is_empty() {
                            provider.name()
                        } else {
                            response.provider.as_str()
                        };
                        let count = stats
                            .by_provider
                            .entry(provider_name.to_string())
                            .or_default();
                        *count = count.saturating_add(1);
                    });
                    let consumed = if response.total_tokens() == 0 {
                        estimated
                    } else {
                        response.total_tokens()
                    };
                    self.budget.consume(request.user_id, consumed).await;
                    response.fallback_used = index > 0;
                    return response;
                }
                Err(error) => {
                    last_error = error.message.clone();
                    tracing::warn!(provider = provider.name(), error = %error.message, "AI provider failed");
                }
            }
        }

        self.update_stats(|stats| stats.failures = stats.failures.saturating_add(1));
        failed_response(
            "",
            if last_error.is_empty() {
                "AI did not respond.".to_string()
            } else {
                last_error
            },
        )
    }

    pub fn stats(&self) -> UsageStats {
        self.stats
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub async fn close(&self) {
        for provider in &self.providers {
            provider.close().await;
        }
    }

    async fn call_with_retry(
        &self,
        provider: &Arc<dyn Provider>,
        request: &AiCompletionRequest,
    ) -> Result<AiCompletionResponse, ProviderError> {
        for attempt in 1..=MAX_ATTEMPTS {
            let permit = match self.concurrency.clone().acquire_owned().await {
                Ok(permit) => permit,
                Err(error) => {
                    return Err(ProviderError::new(
                        provider.name(),
                        format!("AI concurrency limiter is unavailable: {error}"),
                        false,
                    ))
                }
            };
            let result = provider.complete(request).await;
            drop(permit);
            match result {
                Ok(response) => {
                    provider.breaker().record_success();
                    return Ok(response);
                }
                Err(error) => {
                    provider.breaker().record_failure();
                    if error.retryable && attempt < MAX_ATTEMPTS && provider.breaker().available() {
                        tokio::time::sleep(self.backoff(attempt)).await;
                        continue;
                    }
                    return Err(error);
                }
            }
        }
        Err(ProviderError::new(
            provider.name(),
            "AI provider exhausted its retry attempts.",
            false,
        ))
    }

    fn backoff(&self, attempt: usize) -> Duration {
        let multiplier = 1_u32.checked_shl((attempt - 1) as u32).unwrap_or(u32::MAX);
        let base = self
            .base_backoff
            .saturating_mul(multiplier)
            .min(self.max_backoff);
        if base.is_zero() {
            return base;
        }
        let jitter = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos() % 500_001)
            .unwrap_or_default();
        let factor_micros = 750_000_u32.saturating_add(jitter);
        base.mul_f64(f64::from(factor_micros) / 1_000_000.0)
    }

    fn update_stats(&self, update: impl FnOnce(&mut UsageStats)) {
        let mut stats = self
            .stats
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        update(&mut stats);
    }
}

fn failed_response(provider: &str, error: String) -> AiCompletionResponse {
    AiCompletionResponse {
        text: String::new(),
        provider: provider.to_string(),
        model: String::new(),
        latency: 0.0,
        tokens_in: 0,
        tokens_out: 0,
        ok: false,
        error,
        fallback_used: false,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
        time::Duration,
    };

    use async_trait::async_trait;

    use crate::provider::{
        AiCompletionRequest, AiCompletionResponse, CircuitBreaker, Provider, ProviderError,
    };

    use super::{AiRouter, TokenBudget, MAX_ATTEMPTS};

    struct MockProvider {
        name: &'static str,
        breaker: Arc<CircuitBreaker>,
        calls: AtomicUsize,
        fail_count: usize,
        retryable: bool,
        response: String,
    }

    struct SlowProvider {
        active: Arc<AtomicUsize>,
        peak: Arc<AtomicUsize>,
        breaker: Arc<CircuitBreaker>,
    }

    #[async_trait]
    impl Provider for SlowProvider {
        fn name(&self) -> &'static str {
            "slow"
        }

        fn configured(&self) -> bool {
            true
        }

        fn model(&self) -> &str {
            "slow"
        }

        fn breaker(&self) -> &Arc<CircuitBreaker> {
            &self.breaker
        }

        async fn complete(
            &self,
            _request: &AiCompletionRequest,
        ) -> Result<AiCompletionResponse, ProviderError> {
            let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(active, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(10)).await;
            self.active.fetch_sub(1, Ordering::SeqCst);
            Ok(AiCompletionResponse {
                text: "ok".to_string(),
                provider: "slow".to_string(),
                model: "slow".to_string(),
                latency: 0.01,
                tokens_in: 1,
                tokens_out: 1,
                ok: true,
                error: String::new(),
                fallback_used: false,
            })
        }
    }

    impl MockProvider {
        fn new(name: &'static str, fail_count: usize, retryable: bool, response: &str) -> Self {
            Self {
                name,
                breaker: Arc::new(CircuitBreaker::new(3, Duration::from_secs(30), name).unwrap()),
                calls: AtomicUsize::new(0),
                fail_count,
                retryable,
                response: response.to_string(),
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl Provider for MockProvider {
        fn name(&self) -> &'static str {
            self.name
        }

        fn configured(&self) -> bool {
            true
        }

        fn model(&self) -> &str {
            "mock"
        }

        fn breaker(&self) -> &Arc<CircuitBreaker> {
            &self.breaker
        }

        async fn complete(
            &self,
            _request: &AiCompletionRequest,
        ) -> Result<AiCompletionResponse, ProviderError> {
            let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            if call <= self.fail_count {
                return Err(ProviderError::new(
                    self.name,
                    "mock failure",
                    self.retryable,
                ));
            }
            Ok(AiCompletionResponse {
                text: self.response.clone(),
                provider: self.name.to_string(),
                model: "mock".to_string(),
                latency: 0.25,
                tokens_in: 10,
                tokens_out: 5,
                ok: true,
                error: String::new(),
                fallback_used: false,
            })
        }
    }

    #[tokio::test]
    async fn retries_transient_failure_then_succeeds_and_records_usage() {
        let provider = Arc::new(MockProvider::new("primary", 1, true, "ok"));
        let mut router = AiRouter::with_settings(
            vec![provider.clone()],
            2,
            100,
            1_000,
            Duration::from_secs(60),
            4,
        );
        router.base_backoff = Duration::ZERO;
        let mut request = AiCompletionRequest::new("a short prompt");
        request.user_id = 17;

        let response = router.complete(&request).await;
        assert!(response.ok);
        assert_eq!(response.text, "ok");
        assert_eq!(provider.calls(), MAX_ATTEMPTS);
        assert_eq!(router.stats().successes, 1);
        assert_eq!(router.stats().tokens_in, 10);
        assert_eq!(router.budget.tracked_users().await, 1);
    }

    #[tokio::test]
    async fn non_retryable_failure_falls_back_to_next_provider() {
        let primary = Arc::new(MockProvider::new("primary", 1, false, "never"));
        let backup = Arc::new(MockProvider::new("backup", 0, true, "fallback"));
        let router = AiRouter::with_settings(
            vec![primary.clone(), backup.clone()],
            2,
            100,
            1_000,
            Duration::from_secs(60),
            4,
        );
        let response = router.complete(&AiCompletionRequest::new("prompt")).await;
        assert!(response.ok);
        assert_eq!(response.text, "fallback");
        assert!(response.fallback_used);
        assert_eq!(primary.calls(), 1);
        assert_eq!(backup.calls(), 1);
        assert_eq!(router.stats().fallbacks, 1);
    }

    #[tokio::test]
    async fn token_budgets_reject_requests_and_expire_with_window() {
        let budget = TokenBudget::new(2, 4, Duration::from_millis(1));
        assert_eq!(budget.check(1, 2).await, None);
        budget.consume(1, 2).await;
        assert!(budget.check(1, 1).await.is_some());
        tokio::time::sleep(Duration::from_millis(2)).await;
        assert_eq!(budget.check(1, 2).await, None);
    }

    #[tokio::test]
    async fn concurrency_setting_is_clamped_and_describe_reports_provider_state() {
        let provider = Arc::new(MockProvider::new("primary", 0, true, "ok"));
        let router =
            AiRouter::with_settings(vec![provider], 0, 100, 1_000, Duration::from_secs(60), 4);
        assert_eq!(router.available_providers(), vec!["primary"]);
        assert_eq!(router.describe(), "primary:ready");
        assert!(router.complete(&AiCompletionRequest::new("x")).await.ok);
    }

    #[tokio::test]
    async fn concurrent_requests_respect_configured_semaphore_limit() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let provider: Arc<dyn Provider> = Arc::new(SlowProvider {
            active: active.clone(),
            peak: peak.clone(),
            breaker: Arc::new(CircuitBreaker::new(3, Duration::from_secs(30), "slow").unwrap()),
        });
        let router =
            AiRouter::with_settings(vec![provider], 2, 1_000, 10_000, Duration::from_secs(60), 4);
        let tasks = (0..8)
            .map(|user_id| {
                let router = router.clone();
                tokio::spawn(async move {
                    let mut request = AiCompletionRequest::new("parallel request");
                    request.user_id = user_id;
                    router.complete(&request).await
                })
            })
            .collect::<Vec<_>>();
        for task in tasks {
            assert!(task.await.unwrap().ok);
        }
        assert_eq!(peak.load(Ordering::SeqCst), 2);
    }
}
