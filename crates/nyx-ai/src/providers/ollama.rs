//! Ollama provider — local, on-device inference. Privacy-first: data never
//! leaves the machine. Talks to a local Ollama runtime over HTTP.

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::provider::{HttpRequestSpec, Privacy, Provider, ProviderError, ProviderMeta};
use crate::types::{Capability, Completion, CompletionRequest, FinishReason, Role, Usage};

pub struct OllamaProvider {
    pub model: String,
    pub base_url: String,
}

impl OllamaProvider {
    pub fn new(model: impl Into<String>) -> Self {
        OllamaProvider {
            model: model.into(),
            base_url: "http://localhost:11434".into(),
        }
    }

    pub fn from_env() -> Self {
        let model = std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| "llama3".into());
        let mut p = OllamaProvider::new(model);
        if let Ok(url) = std::env::var("OLLAMA_HOST") {
            p.base_url = url;
        }
        p
    }

    pub fn build_request(&self, req: &CompletionRequest) -> Result<HttpRequestSpec, ProviderError> {
        let model = req.model.clone().unwrap_or_else(|| self.model.clone());
        let messages: Vec<Value> = req
            .messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::System => "system",
                    Role::Assistant => "assistant",
                    Role::Tool => "tool",
                    Role::User => "user",
                };
                json!({ "role": role, "content": m.content })
            })
            .collect();

        let body = json!({
            "model": model,
            "messages": messages,
            "stream": false,
            "options": {
                "temperature": req.temperature,
                "num_predict": req.max_tokens,
                "stop": req.stop,
            }
        });

        Ok(HttpRequestSpec {
            method: "POST",
            url: format!("{}/api/chat", self.base_url.trim_end_matches('/')),
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.to_string(),
        })
    }

    pub fn parse_response(&self, status: u16, body: &str) -> Result<Completion, ProviderError> {
        let v: Value = serde_json::from_str(body)
            .map_err(|e| ProviderError::Network(format!("invalid JSON: {e}")))?;
        if status >= 400 {
            let msg = v["error"].as_str().unwrap_or("unknown error").to_string();
            return Err(ProviderError::Upstream { status, message: msg });
        }
        let text = v["message"]["content"].as_str().unwrap_or("").to_string();
        let done = v["done"].as_bool().unwrap_or(true);
        Ok(Completion {
            text,
            model: v["model"].as_str().unwrap_or(&self.model).to_string(),
            usage: Usage {
                input_tokens: v["prompt_eval_count"].as_u64().unwrap_or(0) as u32,
                output_tokens: v["eval_count"].as_u64().unwrap_or(0) as u32,
            },
            finish: if done { FinishReason::Stop } else { FinishReason::Length },
        })
    }
}

#[async_trait]
impl Provider for OllamaProvider {
    fn id(&self) -> &str {
        "ollama"
    }

    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "ollama".into(),
            display_name: format!("Ollama · {}", self.model),
            privacy: Privacy::OnDevice,
            cost_per_mtok_usd: 0.0,
            typical_latency_ms: 220,
            quality: 78,
            capabilities: vec![Capability::Chat, Capability::Code, Capability::Tools],
            default_model: self.model.clone(),
            context_window: 8192,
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
                "HTTP transport not enabled; build with the `net` feature to call Ollama".into(),
            ))
        }
    }
}
