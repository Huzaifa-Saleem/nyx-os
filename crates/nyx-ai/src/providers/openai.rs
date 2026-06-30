//! OpenAI-compatible Chat Completions provider. Works with OpenAI and any
//! API-compatible endpoint (just change `base_url`).

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::provider::{HttpRequestSpec, Privacy, Provider, ProviderError, ProviderMeta};
use crate::types::{Capability, Completion, CompletionRequest, FinishReason, Role, Usage};

pub struct OpenAiProvider {
    pub api_key: Option<String>,
    pub model: String,
    pub base_url: String,
}

impl OpenAiProvider {
    pub fn new(api_key: Option<String>) -> Self {
        OpenAiProvider {
            api_key,
            model: "gpt-4o".into(),
            base_url: "https://api.openai.com".into(),
        }
    }

    pub fn from_env() -> Self {
        OpenAiProvider::new(std::env::var("OPENAI_API_KEY").ok())
    }

    pub fn build_request(&self, req: &CompletionRequest) -> Result<HttpRequestSpec, ProviderError> {
        let key = self
            .api_key
            .as_ref()
            .ok_or_else(|| ProviderError::NotConfigured("OPENAI_API_KEY is not set".into()))?;
        let model = req.model.clone().unwrap_or_else(|| self.model.clone());

        let messages: Vec<Value> = req
            .messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                    Role::Tool => "tool",
                };
                json!({ "role": role, "content": m.content })
            })
            .collect();

        let mut body = json!({
            "model": model,
            "messages": messages,
            "max_tokens": req.max_tokens,
            "temperature": req.temperature,
        });
        if !req.stop.is_empty() {
            body["stop"] = json!(req.stop);
        }

        Ok(HttpRequestSpec {
            method: "POST",
            url: format!("{}/v1/chat/completions", self.base_url.trim_end_matches('/')),
            headers: vec![
                ("authorization".into(), format!("Bearer {key}")),
                ("content-type".into(), "application/json".into()),
            ],
            body: body.to_string(),
        })
    }

    pub fn parse_response(&self, status: u16, body: &str) -> Result<Completion, ProviderError> {
        let v: Value = serde_json::from_str(body)
            .map_err(|e| ProviderError::Network(format!("invalid JSON: {e}")))?;
        if status >= 400 {
            let msg = v["error"]["message"].as_str().unwrap_or("unknown error").to_string();
            return Err(ProviderError::Upstream { status, message: msg });
        }
        let choice = &v["choices"][0];
        let text = choice["message"]["content"].as_str().unwrap_or("").to_string();
        let finish = match choice["finish_reason"].as_str() {
            Some("stop") => FinishReason::Stop,
            Some("length") => FinishReason::Length,
            Some("tool_calls") | Some("function_call") => FinishReason::ToolUse,
            Some("content_filter") => FinishReason::Filtered,
            _ => FinishReason::Stop,
        };
        Ok(Completion {
            text,
            model: v["model"].as_str().unwrap_or(&self.model).to_string(),
            usage: Usage {
                input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32,
                output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32,
            },
            finish,
        })
    }
}

#[async_trait]
impl Provider for OpenAiProvider {
    fn id(&self) -> &str {
        "openai"
    }

    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "openai".into(),
            display_name: "OpenAI".into(),
            privacy: Privacy::PublicCloud,
            cost_per_mtok_usd: 7.5,
            typical_latency_ms: 800,
            quality: 94,
            capabilities: vec![
                Capability::Chat,
                Capability::Tools,
                Capability::Vision,
                Capability::Code,
                Capability::LongContext,
            ],
            default_model: self.model.clone(),
            context_window: 128_000,
        }
    }

    async fn complete(&self, req: &CompletionRequest) -> Result<Completion, ProviderError> {
        let spec = self.build_request(req)?;
        #[cfg(feature = "net")]
        {
            let (status, body) = crate::transport::send(&spec)?;
            self.parse_response(status, &body)
        }
        #[cfg(not(feature = "net"))]
        {
            let _ = spec;
            Err(ProviderError::NotConfigured(
                "HTTP transport not enabled; build with the `net` feature to call OpenAI".into(),
            ))
        }
    }
}
