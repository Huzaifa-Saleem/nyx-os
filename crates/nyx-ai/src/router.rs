//! The [`AiFabric`]: a registry of providers plus policy-based routing.
//!
//! This is what makes "tons of AI options, everywhere" tractable: callers ask
//! for an outcome ("answer this, privately" / "answer this, cheapest") and the
//! fabric scores every registered provider against that [`Policy`], picks the
//! best, and transparently fails over to the next candidate on error.

use std::sync::Arc;

use crate::provider::{Privacy, Provider, ProviderError, ProviderMeta};
use crate::types::{Capability, Completion, CompletionRequest};

/// How to choose among capable providers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// On-device first; fall back to cloud by quality.
    PreferLocal,
    /// Lowest cost per token.
    Cheapest,
    /// Lowest latency.
    Fastest,
    /// Highest quality regardless of cost.
    Best,
    /// Only providers that keep data on-device or in a private endpoint.
    Private,
    /// A weighted blend of quality, cost and latency.
    Balanced,
}

impl Policy {
    /// Privacy-constrained policies exclude public-cloud providers.
    fn allows(self, privacy: Privacy) -> bool {
        match self {
            Policy::Private => privacy != Privacy::PublicCloud,
            _ => true,
        }
    }

    /// Higher is better.
    fn score(self, m: &ProviderMeta) -> f32 {
        let q = m.quality as f32; // 0..100
        match self {
            Policy::Best => q,
            Policy::Cheapest => -m.cost_per_mtok_usd, // 0 cost (on-device) wins
            Policy::Fastest => -(m.typical_latency_ms as f32),
            Policy::PreferLocal => {
                let local_bonus = if m.is_local() { 1000.0 } else { 0.0 };
                local_bonus + q
            }
            Policy::Private => {
                // Prefer on-device, then quality.
                let on_device_bonus = if m.is_local() { 1000.0 } else { 0.0 };
                on_device_bonus + q
            }
            Policy::Balanced => {
                let qn = (q / 100.0).clamp(0.0, 1.0);
                let cn = (m.cost_per_mtok_usd / 15.0).clamp(0.0, 1.0);
                let ln = (m.typical_latency_ms as f32 / 1500.0).clamp(0.0, 1.0);
                0.5 * qn + 0.25 * (1.0 - cn) + 0.25 * (1.0 - ln)
            }
        }
    }
}

/// A scored routing candidate (exposed so a UI can explain *why* a model was
/// chosen).
#[derive(Clone)]
pub struct RouteCandidate {
    pub provider: Arc<dyn Provider>,
    pub meta: ProviderMeta,
    pub score: f32,
}

/// The provider registry + router.
#[derive(Clone, Default)]
pub struct AiFabric {
    providers: Vec<Arc<dyn Provider>>,
}

impl AiFabric {
    pub fn new() -> Self {
        AiFabric { providers: Vec::new() }
    }

    pub fn with(providers: Vec<Arc<dyn Provider>>) -> Self {
        AiFabric { providers }
    }

    pub fn register(&mut self, provider: Arc<dyn Provider>) -> &mut Self {
        self.providers.push(provider);
        self
    }

    pub fn providers(&self) -> &[Arc<dyn Provider>] {
        &self.providers
    }

    pub fn len(&self) -> usize {
        self.providers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn Provider>> {
        self.providers.iter().find(|p| p.id() == id).cloned()
    }

    /// All providers that satisfy `need` and the policy's privacy constraint,
    /// ranked best-first.
    pub fn rank(&self, policy: Policy, need: &[Capability]) -> Vec<RouteCandidate> {
        let mut candidates: Vec<RouteCandidate> = self
            .providers
            .iter()
            .map(|p| (p, p.meta()))
            .filter(|(_, m)| m.supports_all(need) && policy.allows(m.privacy))
            .map(|(p, m)| {
                let score = policy.score(&m);
                RouteCandidate { provider: Arc::clone(p), meta: m, score }
            })
            .collect();

        candidates.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                // Deterministic tie-breaks: quality desc, latency asc, id asc.
                .then(b.meta.quality.cmp(&a.meta.quality))
                .then(a.meta.typical_latency_ms.cmp(&b.meta.typical_latency_ms))
                .then(a.meta.id.cmp(&b.meta.id))
        });
        candidates
    }

    /// The single best provider for a policy + capabilities.
    pub fn select(&self, policy: Policy, need: &[Capability]) -> Option<Arc<dyn Provider>> {
        self.rank(policy, need).into_iter().next().map(|c| c.provider)
    }

    /// Route and complete, failing over to the next candidate on error.
    pub async fn complete(
        &self,
        policy: Policy,
        need: &[Capability],
        req: &CompletionRequest,
    ) -> Result<Completion, ProviderError> {
        let candidates = self.rank(policy, need);
        if candidates.is_empty() {
            return Err(ProviderError::NoProvider);
        }
        let mut last = ProviderError::NoProvider;
        for c in candidates {
            match c.provider.complete(req).await {
                Ok(completion) => return Ok(completion),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Complete using a specific provider by id.
    pub async fn complete_with(
        &self,
        id: &str,
        req: &CompletionRequest,
    ) -> Result<Completion, ProviderError> {
        match self.get(id) {
            Some(p) => p.complete(req).await,
            None => Err(ProviderError::NoProvider),
        }
    }
}
