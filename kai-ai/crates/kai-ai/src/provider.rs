use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use async_trait::async_trait;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    pub provider: String,
    pub message: String,
    pub retryable: bool,
}

impl ProviderError {
    pub fn new(provider: impl Into<String>, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            provider: provider.into(),
            message: message.into(),
            retryable,
        }
    }
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ProviderError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiCompletionRequest {
    pub prompt: String,
    pub system: String,
    pub history: Vec<ChatMessage>,
    pub image_data_urls: Vec<String>,
    pub max_output_tokens: u32,
    pub temperature: f64,
    pub user_id: u64,
}

impl AiCompletionRequest {
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            system: String::new(),
            history: Vec::new(),
            image_data_urls: Vec::new(),
            max_output_tokens: 2_000,
            temperature: 0.8,
            user_id: 0,
        }
    }

    pub fn estimated_input_chars(&self) -> usize {
        self.prompt.chars().count()
            + self.system.chars().count()
            + self
                .history
                .iter()
                .map(|message| message.content.chars().count())
                .sum::<usize>()
    }

    pub fn openai_messages(&self, max_history: usize) -> Vec<ChatMessage> {
        let mut messages = Vec::with_capacity(self.history.len() + 2);
        if !self.system.is_empty() {
            messages.push(ChatMessage::new("system", &self.system));
        }
        messages.extend(normalize_history(&self.history, max_history));
        messages.push(ChatMessage::new("user", &self.prompt));
        messages
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiCompletionResponse {
    pub text: String,
    pub provider: String,
    pub model: String,
    pub latency: f64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub ok: bool,
    pub error: String,
    pub fallback_used: bool,
}

impl AiCompletionResponse {
    pub fn total_tokens(&self) -> u64 {
        self.tokens_in.saturating_add(self.tokens_out)
    }

    pub fn failed(&self, reason: impl Into<String>) -> Self {
        Self {
            text: String::new(),
            provider: self.provider.clone(),
            model: String::new(),
            latency: 0.0,
            tokens_in: 0,
            tokens_out: 0,
            ok: false,
            error: reason.into(),
            fallback_used: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitState {
    Closed,
    Open,
    HalfOpen,
}

#[derive(Debug)]
struct CircuitStatus {
    failures: usize,
    state: CircuitState,
    opened_at: Option<Instant>,
}

#[derive(Debug, Clone)]
pub struct CircuitBreaker {
    pub name: String,
    threshold: usize,
    cooldown: Duration,
    status: Arc<Mutex<CircuitStatus>>,
}

impl CircuitBreaker {
    pub fn new(
        threshold: usize,
        cooldown: Duration,
        name: impl Into<String>,
    ) -> Result<Self, String> {
        if threshold == 0 || cooldown.is_zero() {
            return Err("threshold must be at least one and cooldown must be positive".to_string());
        }
        Ok(Self {
            name: name.into(),
            threshold,
            cooldown,
            status: Arc::new(Mutex::new(CircuitStatus {
                failures: 0,
                state: CircuitState::Closed,
                opened_at: None,
            })),
        })
    }

    pub fn state(&self) -> CircuitState {
        self.state_at(Instant::now())
    }

    pub fn available(&self) -> bool {
        self.state() != CircuitState::Open
    }

    pub fn record_success(&self) {
        let mut status = self
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        status.failures = 0;
        status.state = CircuitState::Closed;
        status.opened_at = None;
    }

    pub fn record_failure(&self) {
        let now = Instant::now();
        let mut status = self
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        status.failures += 1;
        if status.failures >= self.threshold {
            status.state = CircuitState::Open;
            status.opened_at = Some(now);
        }
    }

    fn state_at(&self, now: Instant) -> CircuitState {
        let mut status = self
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if status.state == CircuitState::Open
            && status
                .opened_at
                .is_some_and(|opened_at| now.saturating_duration_since(opened_at) >= self.cooldown)
        {
            status.state = CircuitState::HalfOpen;
        }
        status.state
    }
}

impl Default for CircuitBreaker {
    fn default() -> Self {
        Self::new(3, Duration::from_secs(30), "")
            .expect("default circuit-breaker settings are valid")
    }
}

#[async_trait]
pub trait Provider: Send + Sync {
    fn name(&self) -> &'static str;
    fn configured(&self) -> bool;
    fn model(&self) -> &str;
    fn breaker(&self) -> &Arc<CircuitBreaker>;

    fn available(&self) -> bool {
        self.configured() && self.breaker().available()
    }

    async fn complete(
        &self,
        request: &AiCompletionRequest,
    ) -> Result<AiCompletionResponse, ProviderError>;

    async fn close(&self) {}
}

pub fn normalize_history(history: &[ChatMessage], limit: usize) -> Vec<ChatMessage> {
    let start = if limit == 0 {
        0
    } else {
        history.len().saturating_sub(limit)
    };
    history[start..].to_vec()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{
        normalize_history, AiCompletionResponse, ChatMessage, CircuitBreaker, CircuitState,
        ProviderError,
    };

    #[test]
    fn circuit_breaker_opens_and_recovers_to_half_open() {
        let breaker = CircuitBreaker::new(2, Duration::from_secs(30), "test")
            .expect("valid breaker settings");
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Closed);
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Open);
        assert!(!breaker.available());

        let opened_at = Instant::now();
        assert_eq!(
            breaker.state_at(opened_at + Duration::from_secs(30)),
            CircuitState::HalfOpen
        );
        breaker.record_success();
        assert_eq!(breaker.state(), CircuitState::Closed);
    }

    #[test]
    fn provider_errors_keep_provider_and_retryability() {
        let error = ProviderError::new("openai", "timeout", true);
        assert_eq!(error.provider, "openai");
        assert!(error.retryable);
        assert_eq!(error.to_string(), "timeout");
    }

    #[test]
    fn history_normalization_keeps_recent_messages_and_zero_means_unlimited() {
        let history = vec![
            ChatMessage::new("user", "old"),
            ChatMessage::new("assistant", "recent"),
        ];
        assert_eq!(normalize_history(&history, 1), vec![history[1].clone()]);
        assert_eq!(normalize_history(&history, 0), history);
    }

    #[test]
    fn failed_response_preserves_provider_and_clears_usage() {
        let response = AiCompletionResponse {
            text: "answer".to_string(),
            provider: "openai".to_string(),
            model: "model".to_string(),
            latency: 1.0,
            tokens_in: 2,
            tokens_out: 3,
            ok: true,
            error: String::new(),
            fallback_used: false,
        }
        .failed("request failed");
        assert_eq!(response.provider, "openai");
        assert!(!response.ok);
        assert_eq!(response.error, "request failed");
        assert_eq!(response.total_tokens(), 0);
    }
}
