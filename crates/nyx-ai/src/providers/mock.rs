//! A deterministic, fully-offline provider. It needs no network and is used
//! both for tests and as a stand-in "on-device" model in demos.

use async_trait::async_trait;

use crate::provider::{Privacy, Provider, ProviderError, ProviderMeta};
use crate::types::{Capability, Completion, CompletionRequest, FinishReason, Usage, estimate_tokens};

/// A configurable mock model.
#[derive(Clone)]
pub struct MockProvider {
    meta: ProviderMeta,
}

impl MockProvider {
    pub fn new(meta: ProviderMeta) -> Self {
        MockProvider { meta }
    }

    /// A fast, private, on-device model (Llama-class).
    pub fn local() -> Self {
        MockProvider::new(ProviderMeta {
            id: "mock-local".into(),
            display_name: "Llama 3 (on-device)".into(),
            privacy: Privacy::OnDevice,
            cost_per_mtok_usd: 0.0,
            typical_latency_ms: 180,
            quality: 74,
            capabilities: vec![Capability::Chat, Capability::Code, Capability::Tools],
            default_model: "llama-3-8b".into(),
            context_window: 8192,
        })
    }

    /// A high-quality but costlier cloud model.
    pub fn frontier() -> Self {
        MockProvider::new(ProviderMeta {
            id: "mock-frontier".into(),
            display_name: "Frontier (cloud)".into(),
            privacy: Privacy::PublicCloud,
            cost_per_mtok_usd: 9.0,
            typical_latency_ms: 850,
            quality: 96,
            capabilities: vec![
                Capability::Chat,
                Capability::Code,
                Capability::Tools,
                Capability::Vision,
                Capability::LongContext,
            ],
            default_model: "frontier-xl".into(),
            context_window: 200_000,
        })
    }
}

#[async_trait]
impl Provider for MockProvider {
    fn id(&self) -> &str {
        &self.meta.id
    }

    fn meta(&self) -> ProviderMeta {
        self.meta.clone()
    }

    async fn complete(&self, req: &CompletionRequest) -> Result<Completion, ProviderError> {
        let last_user = req
            .messages
            .iter()
            .rev()
            .find(|m| matches!(m.role, crate::types::Role::User))
            .map(|m| m.content.as_str())
            .unwrap_or("");
        let text = format!(
            "[{}] Acknowledged: \"{}\". Here is a concise, helpful response.",
            self.meta.display_name, last_user
        );
        let input = req
            .messages
            .iter()
            .map(|m| estimate_tokens(&m.content))
            .sum::<u32>();
        Ok(Completion {
            usage: Usage {
                input_tokens: input,
                output_tokens: estimate_tokens(&text),
            },
            model: req.model.clone().unwrap_or_else(|| self.meta.default_model.clone()),
            finish: FinishReason::Stop,
            text,
        })
    }
}
