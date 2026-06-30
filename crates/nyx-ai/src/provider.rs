//! The [`Provider`] abstraction: anything that can answer a
//! [`CompletionRequest`] — an on-device model, a private endpoint, or a
//! frontier cloud API — behind one trait so the [`crate::AiFabric`] router
//! can treat them uniformly.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::types::{Capability, Completion, CompletionRequest};

/// Where inference physically happens — the privacy axis the router cares
/// about most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Privacy {
    /// Runs on the user's own hardware; data never leaves the device.
    OnDevice,
    /// A self-hosted or contractually-private endpoint.
    PrivateCloud,
    /// A public third-party API.
    PublicCloud,
}

impl Privacy {
    /// Lower is more private; used for ranking under privacy-sensitive policies.
    pub fn rank(self) -> u8 {
        match self {
            Privacy::OnDevice => 0,
            Privacy::PrivateCloud => 1,
            Privacy::PublicCloud => 2,
        }
    }
}

/// Static-ish metadata describing a provider's characteristics. The router
/// scores candidates from this without making a network call.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderMeta {
    pub id: String,
    pub display_name: String,
    pub privacy: Privacy,
    /// Blended USD cost per million tokens (0.0 for on-device).
    pub cost_per_mtok_usd: f32,
    /// Typical end-to-end latency for a short request, milliseconds.
    pub typical_latency_ms: u32,
    /// Heuristic quality score in `0..=100`.
    pub quality: u8,
    pub capabilities: Vec<Capability>,
    pub default_model: String,
    /// Context window in tokens.
    pub context_window: u32,
}

impl ProviderMeta {
    pub fn has_capability(&self, c: Capability) -> bool {
        self.capabilities.contains(&c)
    }

    pub fn supports_all(&self, needed: &[Capability]) -> bool {
        needed.iter().all(|c| self.has_capability(*c))
    }

    pub fn is_local(&self) -> bool {
        self.privacy == Privacy::OnDevice
    }
}

/// Failure modes shared across providers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderError {
    /// Missing API key, disabled feature, or unreachable local runtime.
    NotConfigured(String),
    /// Transport-level failure.
    Network(String),
    /// The upstream returned a non-success status.
    Upstream { status: u16, message: String },
    /// The provider can't satisfy the request (e.g. capability missing).
    Unsupported(String),
    /// No provider matched the routing constraints.
    NoProvider,
    Timeout,
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProviderError::NotConfigured(m) => write!(f, "provider not configured: {m}"),
            ProviderError::Network(m) => write!(f, "network error: {m}"),
            ProviderError::Upstream { status, message } => {
                write!(f, "upstream error {status}: {message}")
            }
            ProviderError::Unsupported(m) => write!(f, "unsupported: {m}"),
            ProviderError::NoProvider => write!(f, "no provider satisfies the routing policy"),
            ProviderError::Timeout => write!(f, "request timed out"),
        }
    }
}

impl std::error::Error for ProviderError {}

/// A fully-described HTTP request a cloud provider would send. Producing this
/// is pure and unit-testable; performing it is left to a transport layer
/// (enabled by the `net` feature in a later milestone), keeping the default
/// build dependency-free and offline.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpRequestSpec {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// The uniform interface every model backend implements.
#[async_trait]
pub trait Provider: Send + Sync {
    /// Stable identifier, e.g. `"anthropic"`, `"ollama"`.
    fn id(&self) -> &str;

    /// Routing metadata.
    fn meta(&self) -> ProviderMeta;

    /// Produce a completion. Implementations that need network access return
    /// [`ProviderError::NotConfigured`] until a transport is wired up.
    async fn complete(&self, req: &CompletionRequest) -> Result<Completion, ProviderError>;
}
