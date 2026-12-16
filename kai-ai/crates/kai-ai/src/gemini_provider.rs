use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

use crate::provider::{
    normalize_history, AiCompletionRequest, AiCompletionResponse, CircuitBreaker, Provider,
    ProviderError,
};

pub const GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";
pub const RETRYABLE_STATUS: &[u16] = &[408, 429, 500, 502, 503, 504];
const PROVIDER_NAME: &str = "gemini";

pub struct GeminiProvider {
    api_key: Option<String>,
    model: String,
    timeout: Duration,
    max_history: usize,
    breaker: Arc<CircuitBreaker>,
    client: Client,
    base_url: String,
}

impl std::fmt::Debug for GeminiProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GeminiProvider")
            .field("api_key_configured", &self.configured())
            .field("model", &self.model)
            .field("timeout", &self.timeout)
            .field("max_history", &self.max_history)
            .finish_non_exhaustive()
    }
}

impl GeminiProvider {
    pub fn new(api_key: Option<String>, model: impl Into<String>) -> Self {
        Self::with_client(
            api_key,
            model,
            Duration::from_secs(30),
            10,
            None,
            Client::new(),
        )
    }

    pub fn with_client(
        api_key: Option<String>,
        model: impl Into<String>,
        timeout: Duration,
        max_history: usize,
        breaker: Option<Arc<CircuitBreaker>>,
        client: Client,
    ) -> Self {
        Self {
            api_key,
            model: model.into(),
            timeout,
            max_history,
            breaker: breaker.unwrap_or_else(|| {
                Arc::new(
                    CircuitBreaker::new(3, Duration::from_secs(30), PROVIDER_NAME)
                        .expect("default circuit-breaker settings are valid"),
                )
            }),
            client,
            base_url: GEMINI_BASE_URL.to_string(),
        }
    }

    pub fn configured(&self) -> bool {
        self.api_key
            .as_ref()
            .is_some_and(|api_key| !api_key.is_empty())
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn breaker(&self) -> &Arc<CircuitBreaker> {
        &self.breaker
    }

    fn build_payload(&self, request: &AiCompletionRequest) -> Value {
        let mut contents = normalize_history(&request.history, self.max_history)
            .into_iter()
            .map(|message| {
                let role = if message.role == "assistant" {
                    "model"
                } else {
                    "user"
                };
                json!({"role": role, "parts": [{"text": message.content}]})
            })
            .collect::<Vec<_>>();
        let mut current_parts = vec![json!({"text": request.prompt})];
        for data_url in &request.image_data_urls {
            if let Some((metadata, data)) = data_url
                .strip_prefix("data:")
                .and_then(|value| value.split_once(";base64,"))
            {
                current_parts.push(json!({
                    "inlineData": {"mimeType": metadata, "data": data}
                }));
            }
        }
        contents.push(json!({"role": "user", "parts": current_parts}));
        let mut payload = json!({
            "contents": contents,
            "generationConfig": {
                "maxOutputTokens": request.max_output_tokens,
                "temperature": request.temperature,
            },
        });
        if !request.system.is_empty() {
            payload["systemInstruction"] = json!({
                "parts": [{"text": request.system}]
            });
        }
        payload
    }

    pub async fn complete(
        &self,
        request: &AiCompletionRequest,
    ) -> Result<AiCompletionResponse, ProviderError> {
        let api_key = self
            .api_key
            .as_deref()
            .filter(|key| !key.is_empty())
            .ok_or_else(|| {
                ProviderError::new(PROVIDER_NAME, "Gemini API key is not configured.", false)
            })?;
        let started = Instant::now();
        let url = format!(
            "{}/{}:generateContent",
            self.base_url.trim_end_matches('/'),
            self.model
        );
        let response = self
            .client
            .post(url)
            .header("x-goog-api-key", api_key)
            .timeout(self.timeout)
            .json(&self.build_payload(request))
            .send()
            .await
            .map_err(map_request_error)?;
        let status = response.status();
        let body = response.text().await.map_err(map_request_error)?;
        if !status.is_success() {
            let excerpt = body.chars().take(200).collect::<String>();
            return Err(ProviderError::new(
                PROVIDER_NAME,
                format!("HTTP {}: {excerpt}", status.as_u16()),
                is_retryable_status(status),
            ));
        }
        let data = serde_json::from_str::<Value>(&body).map_err(|error| {
            ProviderError::new(
                PROVIDER_NAME,
                format!("Gemini returned invalid JSON: {error}"),
                true,
            )
        })?;
        let text = extract_text(&data)?;
        let (tokens_in, tokens_out) = extract_usage(&data);
        Ok(AiCompletionResponse {
            text,
            provider: PROVIDER_NAME.to_string(),
            model: self.model.clone(),
            latency: started.elapsed().as_secs_f64(),
            tokens_in,
            tokens_out,
            ok: true,
            error: String::new(),
            fallback_used: false,
        })
    }
}

#[async_trait::async_trait]
impl Provider for GeminiProvider {
    fn name(&self) -> &'static str {
        PROVIDER_NAME
    }

    fn configured(&self) -> bool {
        GeminiProvider::configured(self)
    }

    fn model(&self) -> &str {
        GeminiProvider::model(self)
    }

    fn breaker(&self) -> &Arc<CircuitBreaker> {
        GeminiProvider::breaker(self)
    }

    async fn complete(
        &self,
        request: &AiCompletionRequest,
    ) -> Result<AiCompletionResponse, ProviderError> {
        GeminiProvider::complete(self, request).await
    }
}

fn is_retryable_status(status: StatusCode) -> bool {
    RETRYABLE_STATUS.contains(&status.as_u16())
}

fn map_request_error(error: reqwest::Error) -> ProviderError {
    ProviderError::new(
        PROVIDER_NAME,
        if error.is_timeout() {
            "Gemini request timed out.".to_string()
        } else {
            format!("Gemini request failed: {error}")
        },
        error.is_timeout() || error.is_connect(),
    )
}

fn extract_text(response: &Value) -> Result<String, ProviderError> {
    let candidates = response
        .get("candidates")
        .and_then(Value::as_array)
        .ok_or_else(|| ProviderError::new(PROVIDER_NAME, "Gemini returned no content.", false))?;
    let parts = candidates
        .first()
        .and_then(|candidate| candidate.get("content"))
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array)
        .ok_or_else(|| ProviderError::new(PROVIDER_NAME, "Gemini returned no content.", false))?;
    let text = parts
        .iter()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<String>()
        .trim()
        .to_string();
    if text.is_empty() {
        return Err(ProviderError::new(
            PROVIDER_NAME,
            "Gemini response content is empty.",
            false,
        ));
    }
    Ok(text)
}

fn extract_usage(response: &Value) -> (u64, u64) {
    let Some(usage) = response.get("usageMetadata") else {
        return (0, 0);
    };
    (
        usage
            .get("promptTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        usage
            .get("candidatesTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use reqwest::Client;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
    };

    use crate::provider::{AiCompletionRequest, ChatMessage, CircuitBreaker, Provider};

    use super::{GeminiProvider, RETRYABLE_STATUS};

    #[tokio::test]
    async fn gemini_provider_builds_payload_and_extracts_response() {
        let (base_url, request_task) = mock_gemini().await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;
        let mut request = AiCompletionRequest::new("prompt");
        request.system = "system".to_string();
        request.history = vec![
            ChatMessage::new("user", "old"),
            ChatMessage::new("assistant", "answer"),
        ];
        request.image_data_urls = vec!["data:image/png;base64,ZmFrZQ==".to_string()];
        request.max_output_tokens = 333;
        request.temperature = 0.4;

        let provider: &dyn Provider = &provider;
        let response = provider
            .complete(&request)
            .await
            .expect("request should succeed");
        let (path, headers, body) = request_task.await.unwrap();

        assert_eq!(path, "/v1beta/models/gemini-test:generateContent");
        assert!(headers
            .to_ascii_lowercase()
            .contains("x-goog-api-key: test-key"));
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "system");
        assert_eq!(body["contents"].as_array().unwrap().len(), 2);
        assert_eq!(body["contents"][0]["role"], "model");
        assert_eq!(body["contents"][0]["parts"][0]["text"], "answer");
        assert_eq!(body["contents"][1]["parts"][0]["text"], "prompt");
        assert_eq!(
            body["contents"][1]["parts"][1]["inlineData"]["mimeType"],
            "image/png"
        );
        assert_eq!(
            body["contents"][1]["parts"][1]["inlineData"]["data"],
            "ZmFrZQ=="
        );
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 333);
        assert_eq!(body["generationConfig"]["temperature"], 0.4);
        assert_eq!(response.text, "Gemini response");
        assert_eq!((response.tokens_in, response.tokens_out), (5, 6));
    }

    #[test]
    fn gemini_retryable_statuses_match_python_provider_contract() {
        assert_eq!(RETRYABLE_STATUS, &[408, 429, 500, 502, 503, 504]);
    }

    #[test]
    fn debug_output_never_contains_api_key() {
        let provider = test_provider(Some("private-test-key"));
        let output = format!("{provider:?}");
        assert!(output.contains("api_key_configured: true"));
        assert!(!output.contains("private-test-key"));
    }

    fn test_provider(api_key: Option<&str>) -> GeminiProvider {
        GeminiProvider::with_client(
            api_key.map(ToString::to_string),
            "gemini-test",
            Duration::from_secs(2),
            1,
            Some(Arc::new(
                CircuitBreaker::new(3, Duration::from_secs(30), "test").unwrap(),
            )),
            Client::new(),
        )
    }

    async fn mock_gemini() -> (
        String,
        tokio::task::JoinHandle<(String, String, serde_json::Value)>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let (path, headers, request_body) = read_request(&mut stream).await;
            let body = serde_json::from_slice(&request_body).unwrap();
            let response = r#"{"candidates":[{"content":{"parts":[{"text":"Gemini "},{"text":"response"}]}}],"usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":6}}"#;
            let message = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{response}",
                response.len()
            );
            stream.write_all(message.as_bytes()).await.unwrap();
            (path, headers, body)
        });
        (format!("http://{address}/v1beta/models"), task)
    }

    async fn read_request(stream: &mut TcpStream) -> (String, String, Vec<u8>) {
        let mut buffer = Vec::new();
        let mut chunk = [0_u8; 2048];
        let header_end = loop {
            let count = stream.read(&mut chunk).await.unwrap();
            assert_ne!(count, 0);
            buffer.extend_from_slice(&chunk[..count]);
            if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                break index;
            }
        };
        let headers = String::from_utf8_lossy(&buffer[..header_end]).to_string();
        let path = headers
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_string();
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap();
        let body_start = header_end + 4;
        while buffer.len() < body_start + content_length {
            let count = stream.read(&mut chunk).await.unwrap();
            assert_ne!(count, 0);
            buffer.extend_from_slice(&chunk[..count]);
        }
        (
            path,
            headers,
            buffer[body_start..body_start + content_length].to_vec(),
        )
    }
}
