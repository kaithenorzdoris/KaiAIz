use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

use crate::provider::{
    AiCompletionRequest, AiCompletionResponse, ChatMessage, CircuitBreaker, Provider, ProviderError,
};

pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
pub const RETRYABLE_STATUS: &[u16] = &[408, 409, 429, 500, 502, 503, 504];
const PROVIDER_NAME: &str = "openai";

#[derive(Clone)]
pub struct OpenAiProvider {
    api_key: Option<String>,
    model: String,
    timeout: Duration,
    breaker: Arc<CircuitBreaker>,
    client: Client,
    base_url: String,
}

impl std::fmt::Debug for OpenAiProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OpenAiProvider")
            .field("api_key_configured", &self.configured())
            .field("model", &self.model)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl OpenAiProvider {
    pub fn new(api_key: Option<String>) -> Self {
        Self::with_model(api_key, "gpt-4o-mini")
    }

    pub fn with_model(api_key: Option<String>, model: impl Into<String>) -> Self {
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
        _max_history: usize,
        breaker: Option<Arc<CircuitBreaker>>,
        client: Client,
    ) -> Self {
        Self {
            api_key,
            model: model.into(),
            timeout,
            breaker: breaker.unwrap_or_else(|| Arc::new(CircuitBreaker::default())),
            client,
            base_url: OPENAI_BASE_URL.to_string(),
        }
    }

    pub fn configured(&self) -> bool {
        self.api_key.as_ref().is_some_and(|key| !key.is_empty())
    }

    pub fn available(&self) -> bool {
        self.configured() && self.breaker.available()
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn breaker(&self) -> &Arc<CircuitBreaker> {
        &self.breaker
    }

    pub async fn generate_image(
        &self,
        prompt: &str,
        model: &str,
    ) -> Result<Vec<u8>, ProviderError> {
        let result = self.generate_image_inner(prompt, model).await;
        match &result {
            Ok(_) => self.breaker.record_success(),
            Err(error) if error.retryable => self.breaker.record_failure(),
            Err(_) => {}
        }
        result
    }

    async fn generate_image_inner(
        &self,
        prompt: &str,
        model: &str,
    ) -> Result<Vec<u8>, ProviderError> {
        let api_key = self
            .api_key
            .as_deref()
            .filter(|key| !key.is_empty())
            .ok_or_else(|| {
                ProviderError::new(PROVIDER_NAME, "OpenAI API key is not configured.", false)
            })?;
        let prompt = prompt.trim();
        if prompt.is_empty() || prompt.chars().count() > 2_000 {
            return Err(ProviderError::new(
                PROVIDER_NAME,
                "Image prompts must contain 1-2000 characters.",
                false,
            ));
        }
        let response = self
            .client
            .post(format!(
                "{}/images/generations",
                self.base_url.trim_end_matches('/')
            ))
            .bearer_auth(api_key)
            .timeout(self.timeout)
            .json(&json!({
                "model": model,
                "prompt": prompt,
                "size": "1024x1024",
            }))
            .send()
            .await
            .map_err(map_request_error)?;
        let status = response.status();
        let max_response_bytes = 28 * 1024 * 1024;
        if response
            .content_length()
            .is_some_and(|length| length > max_response_bytes as u64)
        {
            return Err(ProviderError::new(
                PROVIDER_NAME,
                "OpenAI image response exceeds the upload safety limit.",
                false,
            ));
        }
        let mut response = response;
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(map_request_error)? {
            if body.len().saturating_add(chunk.len()) > max_response_bytes {
                return Err(ProviderError::new(
                    PROVIDER_NAME,
                    "OpenAI image response exceeds the upload safety limit.",
                    false,
                ));
            }
            body.extend_from_slice(&chunk);
        }
        let body = String::from_utf8(body).map_err(|_| {
            ProviderError::new(
                PROVIDER_NAME,
                "OpenAI returned a non-text image response.",
                false,
            )
        })?;
        if !status.is_success() {
            return Err(ProviderError::new(
                PROVIDER_NAME,
                format!("Image generation failed with HTTP {}.", status.as_u16()),
                is_retryable_status(status),
            ));
        }
        let data: Value = serde_json::from_str(&body).map_err(|error| {
            ProviderError::new(
                PROVIDER_NAME,
                format!("OpenAI returned invalid image JSON: {error}"),
                false,
            )
        })?;
        let encoded = data
            .get("data")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("b64_json"))
            .and_then(Value::as_str)
            .ok_or_else(|| {
                ProviderError::new(PROVIDER_NAME, "OpenAI did not return image data.", false)
            })?;
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| {
                ProviderError::new(PROVIDER_NAME, "OpenAI returned invalid image data.", false)
            })?;
        if bytes.is_empty() || bytes.len() > 20 * 1024 * 1024 {
            return Err(ProviderError::new(
                PROVIDER_NAME,
                "Generated image exceeds the upload safety limit.",
                false,
            ));
        }
        Ok(bytes)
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
                ProviderError::new(PROVIDER_NAME, "OpenAI API key is not configured.", false)
            })?;
        let started = Instant::now();
        let messages = request.openai_messages(0);

        let (response, fallback_used) =
            match self.invoke_responses(api_key, request, &messages).await {
                Ok(response) => (response, false),
                Err(_) => (self.invoke_chat(api_key, request, &messages).await?, true),
            };
        let text = extract_text(&response)?;
        let (tokens_in, tokens_out) = extract_usage(&response);

        Ok(AiCompletionResponse {
            text,
            provider: PROVIDER_NAME.to_string(),
            model: self.model.clone(),
            latency: started.elapsed().as_secs_f64(),
            tokens_in,
            tokens_out,
            ok: true,
            error: String::new(),
            fallback_used,
        })
    }

    async fn invoke_responses(
        &self,
        api_key: &str,
        request: &AiCompletionRequest,
        messages: &[ChatMessage],
    ) -> Result<Value, ProviderError> {
        let input = messages
            .iter()
            .enumerate()
            .map(|(index, message)| {
                if index + 1 == messages.len()
                    && message.role == "user"
                    && !request.image_data_urls.is_empty()
                {
                    let mut content = vec![json!({
                        "type": "input_text",
                        "text": message.content
                    })];
                    content.extend(request.image_data_urls.iter().map(|image_url| {
                        json!({"type": "input_image", "image_url": image_url, "detail": "auto"})
                    }));
                    json!({"role": message.role, "content": content})
                } else {
                    json!({"role": message.role, "content": message.content})
                }
            })
            .collect::<Vec<_>>();
        let body = json!({
            "model": self.model,
            "instructions": if request.system.is_empty() { Value::Null } else { json!(request.system) },
            "input": input,
            "max_output_tokens": request.max_output_tokens,
        });
        self.post(api_key, "responses", body).await
    }

    async fn invoke_chat(
        &self,
        api_key: &str,
        request: &AiCompletionRequest,
        messages: &[ChatMessage],
    ) -> Result<Value, ProviderError> {
        let messages = messages
            .iter()
            .enumerate()
            .map(|(index, message)| {
                if index + 1 == messages.len()
                    && message.role == "user"
                    && !request.image_data_urls.is_empty()
                {
                    let mut content = vec![json!({
                        "type": "text",
                        "text": message.content
                    })];
                    content.extend(request.image_data_urls.iter().map(|image_url| {
                        json!({
                            "type": "image_url",
                            "image_url": {"url": image_url, "detail": "auto"}
                        })
                    }));
                    json!({"role": message.role, "content": content})
                } else {
                    json!({"role": message.role, "content": message.content})
                }
            })
            .collect::<Vec<_>>();
        let body = json!({
            "model": self.model,
            "messages": messages,
            "max_tokens": request.max_output_tokens,
            "temperature": request.temperature,
        });
        self.post(api_key, "chat/completions", body).await
    }

    async fn post(
        &self,
        api_key: &str,
        endpoint: &str,
        body: Value,
    ) -> Result<Value, ProviderError> {
        let url = format!("{}/{}", self.base_url.trim_end_matches('/'), endpoint);
        let response = self
            .client
            .post(url)
            .bearer_auth(api_key)
            .timeout(self.timeout)
            .json(&body)
            .send()
            .await
            .map_err(map_request_error)?;
        let status = response.status();
        let text = response.text().await.map_err(map_request_error)?;
        if !status.is_success() {
            let body_excerpt = text.chars().take(200).collect::<String>();
            return Err(ProviderError::new(
                PROVIDER_NAME,
                format!("HTTP {}: {body_excerpt}", status.as_u16()),
                is_retryable_status(status),
            ));
        }
        serde_json::from_str(&text).map_err(|error| {
            ProviderError::new(
                PROVIDER_NAME,
                format!("OpenAI returned invalid JSON: {error}"),
                false,
            )
        })
    }
}

#[async_trait::async_trait]
impl Provider for OpenAiProvider {
    fn name(&self) -> &'static str {
        PROVIDER_NAME
    }

    fn configured(&self) -> bool {
        OpenAiProvider::configured(self)
    }

    fn model(&self) -> &str {
        OpenAiProvider::model(self)
    }

    fn breaker(&self) -> &Arc<CircuitBreaker> {
        OpenAiProvider::breaker(self)
    }

    async fn complete(
        &self,
        request: &AiCompletionRequest,
    ) -> Result<AiCompletionResponse, ProviderError> {
        OpenAiProvider::complete(self, request).await
    }
}

fn is_retryable_status(status: StatusCode) -> bool {
    RETRYABLE_STATUS.contains(&status.as_u16())
}

fn map_request_error(error: reqwest::Error) -> ProviderError {
    let retryable = error.is_timeout() || error.is_connect();
    ProviderError::new(
        PROVIDER_NAME,
        format!("OpenAI request failed: {error}"),
        retryable,
    )
}

fn extract_text(response: &Value) -> Result<String, ProviderError> {
    if let Some(text) = response
        .get("output_text")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
    {
        return Ok(text.trim().to_string());
    }

    if let Some(choices) = response.get("choices").and_then(Value::as_array) {
        if let Some(content) = choices
            .first()
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
        {
            return Ok(content.trim().to_string());
        }
    }

    if let Some(output) = response.get("output").and_then(Value::as_array) {
        let text = output
            .iter()
            .filter_map(|item| item.get("content").and_then(Value::as_array))
            .flat_map(|parts| parts.iter())
            .filter(|part| {
                part.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind == "output_text" || kind == "text")
            })
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<String>()
            .trim()
            .to_string();
        if !text.is_empty() {
            return Ok(text);
        }
    }

    Err(ProviderError::new(
        PROVIDER_NAME,
        "OpenAI response did not contain text.",
        false,
    ))
}

fn extract_usage(response: &Value) -> (u64, u64) {
    let Some(usage) = response.get("usage") else {
        return (0, 0);
    };
    let tokens_in = usage
        .get("input_tokens")
        .or_else(|| usage.get("prompt_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let tokens_out = usage
        .get("output_tokens")
        .or_else(|| usage.get("completion_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (tokens_in, tokens_out)
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use reqwest::Client;
    use serde_json::{json, Value};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        task::JoinHandle,
    };

    use crate::provider::{
        AiCompletionRequest, ChatMessage, CircuitBreaker, Provider, ProviderError,
    };

    use super::{is_retryable_status, OpenAiProvider, RETRYABLE_STATUS};

    #[tokio::test]
    async fn responses_api_builds_request_and_normalizes_output_and_usage() {
        let (base_url, server) = mock_server(vec![(
            200,
            r#"{"output_text":"  Hello from OpenAI  ","usage":{"input_tokens":12,"output_tokens":7}}"#
                .to_string(),
        )])
        .await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;
        let mut request = AiCompletionRequest::new("current prompt");
        request.system = "system rules".to_string();
        request.history = (0..12)
            .map(|index| ChatMessage::new("user", format!("history {index}")))
            .collect();
        request.max_output_tokens = 321;

        let provider: &dyn Provider = &provider;
        let response = provider
            .complete(&request)
            .await
            .expect("request should succeed");
        let captured = server.await.expect("mock server should finish");

        assert_eq!(response.text, "Hello from OpenAI");
        assert_eq!(response.provider, "openai");
        assert_eq!(response.model, "gpt-4o-mini");
        assert_eq!((response.tokens_in, response.tokens_out), (12, 7));
        assert!(response.ok);
        assert!(!response.fallback_used);
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0].0, "/v1/responses");
        assert_eq!(captured[0].1["instructions"], "system rules");
        assert_eq!(captured[0].1["max_output_tokens"], 321);
        assert_eq!(captured[0].1["input"].as_array().unwrap().len(), 14);
        assert_eq!(captured[0].1["input"][0]["role"], "system");
        assert_eq!(captured[0].1["input"][1]["content"], "history 0");
        assert_eq!(captured[0].1["input"][12]["content"], "history 11");
        assert_eq!(captured[0].1["input"][13]["content"], "current prompt");
    }

    #[tokio::test]
    async fn responses_api_sends_bounded_multimodal_user_content() {
        let (base_url, server) = mock_server(vec![(
            200,
            r#"{"output_text":"Image received"}"#.to_string(),
        )])
        .await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;
        let mut request = AiCompletionRequest::new("Describe the attachment.");
        request.image_data_urls = vec![
            "data:image/png;base64,ZmFrZQ==".to_string(),
            "data:image/jpeg;base64,ZmFrZQ==".to_string(),
        ];

        provider.complete(&request).await.expect("request succeeds");
        let captured = server.await.expect("mock server should finish");
        let content = &captured[0].1["input"][0]["content"];
        assert_eq!(content[0]["type"], "input_text");
        assert_eq!(content[0]["text"], "Describe the attachment.");
        assert_eq!(content[1]["type"], "input_image");
        assert_eq!(content[1]["image_url"], request.image_data_urls[0]);
        assert_eq!(content[2]["image_url"], request.image_data_urls[1]);
    }

    #[tokio::test]
    async fn image_generation_decodes_base64_and_uses_configured_model() {
        let (base_url, server) =
            mock_server(vec![(200, r#"{"data":[{"b64_json":"cG5n"}]}"#.to_string())]).await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;

        let image = provider
            .generate_image("a small landscape", "image-test-model")
            .await
            .expect("valid image data should decode");
        let captured = server.await.expect("mock server should finish");

        assert_eq!(image, b"png");
        assert_eq!(captured[0].0, "/v1/images/generations");
        assert_eq!(captured[0].1["model"], "image-test-model");
        assert_eq!(captured[0].1["size"], "1024x1024");
    }

    #[tokio::test]
    async fn responses_failure_falls_back_to_chat_completions() {
        let (base_url, server) = mock_server(vec![
            (404, r#"{"error":{"message":"unsupported endpoint"}}"#.to_string()),
            (
                200,
                r#"{"choices":[{"message":{"content":"Chat fallback"}}],"usage":{"prompt_tokens":4,"completion_tokens":3}}"#
                    .to_string(),
            ),
        ])
        .await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;
        let mut request = AiCompletionRequest::new("hello");
        request.temperature = 0.25;
        request.max_output_tokens = 88;

        let response = provider
            .complete(&request)
            .await
            .expect("fallback should succeed");
        let captured = server.await.expect("mock server should finish");

        assert_eq!(response.text, "Chat fallback");
        assert_eq!((response.tokens_in, response.tokens_out), (4, 3));
        assert!(response.fallback_used);
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0].0, "/v1/responses");
        assert_eq!(captured[1].0, "/v1/chat/completions");
        assert_eq!(captured[1].1["max_tokens"], 88);
        assert_eq!(captured[1].1["temperature"], 0.25);
        assert_eq!(captured[1].1["messages"][0]["content"], "hello");
    }

    #[tokio::test]
    async fn authentication_failure_falls_back_to_chat_for_python_parity() {
        let (base_url, server) = mock_server(vec![
            (
                401,
                r#"{"error":{"message":"invalid API key"}}"#.to_string(),
            ),
            (
                401,
                r#"{"error":{"message":"invalid API key"}}"#.to_string(),
            ),
        ])
        .await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;

        let error = provider
            .complete(&AiCompletionRequest::new("hello"))
            .await
            .expect_err("authentication failure should be returned after fallback");
        let captured = server.await.expect("mock server should finish");

        assert!(error.message.contains("HTTP 401"));
        assert!(!error.retryable);
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0].0, "/v1/responses");
        assert_eq!(captured[1].0, "/v1/chat/completions");
    }

    #[tokio::test]
    async fn malformed_responses_json_falls_back_like_the_python_sdk() {
        let (base_url, server) = mock_server(vec![
            (200, "not-json".to_string()),
            (
                200,
                r#"{"choices":[{"message":{"content":"Chat fallback after invalid JSON"}}]}"#
                    .to_string(),
            ),
        ])
        .await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;

        let response = provider
            .complete(&AiCompletionRequest::new("hello"))
            .await
            .expect("chat completion should succeed after Responses JSON parsing fails");
        let captured = server.await.expect("mock server should finish");

        assert_eq!(response.text, "Chat fallback after invalid JSON");
        assert!(response.fallback_used);
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0].0, "/v1/responses");
        assert_eq!(captured[1].0, "/v1/chat/completions");
    }

    #[tokio::test]
    async fn empty_responses_content_does_not_trigger_api_fallback() {
        let (base_url, server) = mock_server(vec![(200, r#"{"output":[]}"#.to_string())]).await;
        let mut provider = test_provider(Some("test-key"));
        provider.base_url = base_url;

        let error = provider
            .complete(&AiCompletionRequest::new("hello"))
            .await
            .expect_err("content validation should fail without a second API call");
        let captured = server.await.expect("mock server should finish");

        assert!(error.message.contains("did not contain text"));
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0].0, "/v1/responses");
    }

    #[tokio::test]
    async fn missing_key_fails_without_network_access() {
        let provider = test_provider(None);
        assert!(!provider.configured());
        assert!(!provider.available());
        let error = provider
            .complete(&AiCompletionRequest::new("hello"))
            .await
            .expect_err("missing key should fail");
        assert_eq!(error.provider, "openai");
        assert!(!error.retryable);
    }

    #[test]
    fn debug_output_never_contains_api_key() {
        let provider = test_provider(Some("private-test-key"));
        let output = format!("{provider:?}");
        assert!(output.contains("api_key_configured: true"));
        assert!(!output.contains("private-test-key"));
    }

    #[test]
    fn retryable_statuses_match_python_provider_contract() {
        for status in RETRYABLE_STATUS {
            assert!(is_retryable_status(
                reqwest::StatusCode::from_u16(*status).unwrap()
            ));
        }
        assert!(!is_retryable_status(reqwest::StatusCode::UNAUTHORIZED));
        assert!(!is_retryable_status(reqwest::StatusCode::BAD_REQUEST));
    }

    fn test_provider(api_key: Option<&str>) -> OpenAiProvider {
        OpenAiProvider::with_client(
            api_key.map(ToString::to_string),
            "gpt-4o-mini",
            Duration::from_secs(2),
            10,
            Some(Arc::new(
                CircuitBreaker::new(3, Duration::from_secs(30), "test")
                    .expect("valid test breaker"),
            )),
            Client::new(),
        )
    }

    async fn mock_server(
        responses: Vec<(u16, String)>,
    ) -> (String, JoinHandle<Vec<(String, Value)>>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("mock listener should bind");
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let mut captured = Vec::new();
            for (status, body) in responses {
                let (mut stream, _) = listener.accept().await.expect("request should connect");
                let (path, request_body) = read_request(&mut stream).await;
                let request_json = serde_json::from_slice(&request_body).unwrap();
                let reason = if status < 400 { "OK" } else { "Error" };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream
                    .write_all(response.as_bytes())
                    .await
                    .expect("mock response should write");
                captured.push((path, request_json));
            }
            captured
        });
        (format!("http://{address}/v1"), task)
    }

    async fn read_request(stream: &mut TcpStream) -> (String, Vec<u8>) {
        let mut buffer = Vec::new();
        let mut chunk = [0_u8; 2048];
        let header_end = loop {
            let count = stream.read(&mut chunk).await.expect("request should read");
            assert_ne!(count, 0, "client closed before sending headers");
            buffer.extend_from_slice(&chunk[..count]);
            if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                break index;
            }
        };
        let headers = String::from_utf8_lossy(&buffer[..header_end]);
        let first_line = headers.lines().next().unwrap();
        let path = first_line.split_whitespace().nth(1).unwrap().to_string();
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        let body_start = header_end + 4;
        while buffer.len() < body_start + content_length {
            let count = stream
                .read(&mut chunk)
                .await
                .expect("request body should read");
            assert_ne!(count, 0, "client closed before sending full body");
            buffer.extend_from_slice(&chunk[..count]);
        }
        (
            path,
            buffer[body_start..body_start + content_length].to_vec(),
        )
    }

    #[test]
    fn provider_error_exposes_retryable_classification() {
        let error = ProviderError::new("openai", "timeout", true);
        assert_eq!(error.provider, "openai");
        assert!(error.retryable);
    }

    #[test]
    fn response_extracts_text_from_responses_output_blocks() {
        let value = json!({
            "output": [{"content": [
                {"type": "output_text", "text": "first "},
                {"type": "output_text", "text": "second"}
            ]}]
        });
        assert_eq!(super::extract_text(&value).unwrap(), "first second");
    }
}
