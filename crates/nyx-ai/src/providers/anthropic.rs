//! Anthropic (Claude) provider. The request builder and response parser are
//! pure and unit-tested; the actual HTTP send is deferred to the `net`
//! transport milestone.

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::provider::{HttpRequestSpec, Privacy, Provider, ProviderError, ProviderMeta};
use crate::types::{Capability, Completion, CompletionRequest, FinishReason, Role, Usage};

pub struct AnthropicProvider {
    pub api_key: Option<String>,
    pub model: String,
    pub base_url: String,
    pub version: String,
}

impl AnthropicProvider {
    pub fn new(api_key: Option<String>) -> Self {
        AnthropicProvider {
            api_key,
            model: "claude-opus-4-8".into(),
            base_url: "https://api.anthropic.com".into(),
            version: "2023-06-01".into(),
        }
    }

    /// From the environment (`ANTHROPIC_API_KEY`).
    pub fn from_env() -> Self {
        AnthropicProvider::new(std::env::var("ANTHROPIC_API_KEY").ok())
    }

    pub fn build_request(&self, req: &CompletionRequest) -> Result<HttpRequestSpec, ProviderError> {
        let key = self
            .api_key
            .as_ref()
            .ok_or_else(|| ProviderError::NotConfigured("ANTHROPIC_API_KEY is not set".into()))?;
        let model = req.model.clone().unwrap_or_else(|| self.model.clone());

        // Anthropic takes `system` separately; only user/assistant in messages.
        let messages: Vec<Value> = req
            .messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| {
                let role = match m.role {
                    Role::Assistant => "assistant",
                    _ => "user",
                };
                json!({ "role": role, "content": m.content })
            })
            .collect();

        let mut body = json!({
            "model": model,
            "max_tokens": req.max_tokens,
            "temperature": req.temperature,
            "messages": messages,
        });
        if let Some(sys) = req.system_prompt() {
            body["system"] = json!(sys);
        }
        if !req.stop.is_empty() {
            body["stop_sequences"] = json!(req.stop);
        }

        Ok(HttpRequestSpec {
            method: "POST",
            url: format!("{}/v1/messages", self.base_url.trim_end_matches('/')),
            headers: vec![
                ("x-api-key".into(), key.clone()),
                ("anthropic-version".into(), self.version.clone()),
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
        let text = v["content"]
            .as_array()
            .and_then(|parts| parts.iter().find_map(|p| p["text"].as_str()))
            .unwrap_or("")
            .to_string();
        let finish = match v["stop_reason"].as_str() {
            Some("end_turn") | Some("stop_sequence") => FinishReason::Stop,
            Some("max_tokens") => FinishReason::Length,
            Some("tool_use") => FinishReason::ToolUse,
            _ => FinishReason::Stop,
        };
        Ok(Completion {
            text,
            model: v["model"].as_str().unwrap_or(&self.model).to_string(),
            usage: Usage {
                input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0) as u32,
                output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0) as u32,
            },
            finish,
        })
    }
}

#[async_trait]
impl Provider for AnthropicProvider {
    fn id(&self) -> &str {
        "anthropic"
    }

    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "anthropic".into(),
            display_name: "Claude".into(),
            privacy: Privacy::PublicCloud,
            cost_per_mtok_usd: 9.0,
            typical_latency_ms: 900,
            quality: 97,
            capabilities: vec![
                Capability::Chat,
                Capability::Tools,
                Capability::Vision,
                Capability::Code,
                Capability::LongContext,
            ],
            default_model: self.model.clone(),
            context_window: 200_000,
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
                "HTTP transport not enabled; build with the `net` feature to call Anthropic".into(),
            ))
        }
    }
}
