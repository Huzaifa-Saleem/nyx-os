# AI Fabric (`nyx-ai`)

The **AI Fabric** is Nyx OS's model-access layer. AI in Nyx is an OS service, not an app:
any process — the **Aria** assistant, the **Oracle** command palette, or a third-party
application — asks the Fabric for an *outcome* ("answer this, privately" / "answer this,
cheapest") and the Fabric chooses a model. Callers never hard-code a vendor.

`nyx-ai` is **built and tested today** as a library crate. It is provider-agnostic and
offline-by-default: cloud request building and response parsing are pure, unit-tested
functions, and live HTTP now goes through a blocking transport behind the `net` feature
(a `ureq` send, verified end-to-end by a local round-trip test). The default build keeps
zero network dependencies.
The OS surfaces described in [The OS surfaces](#the-os-surfaces) (Aria, the Oracle, the
permission broker) are part of `nyx-shell` and are **roadmap** — but they are designed
directly against the shipped Fabric API.

---

## The `Provider` trait

Everything that can answer a prompt — an on-device model, a private endpoint, or a frontier
cloud API — implements one trait, so the router can treat them uniformly:

```rust
#[async_trait]
pub trait Provider: Send + Sync {
    /// Stable identifier, e.g. "anthropic", "ollama".
    fn id(&self) -> &str;

    /// Routing metadata — read without making a network call.
    fn meta(&self) -> ProviderMeta;

    /// Produce a completion. Implementations that need network access return
    /// `ProviderError::NotConfigured` until a transport is wired up.
    async fn complete(&self, req: &CompletionRequest) -> Result<Completion, ProviderError>;
}
```

Requests and responses are model-agnostic. The same `CompletionRequest` routes to an
8B local model or a 200K-context frontier model without change:

```rust
let req = CompletionRequest::prompt(Some("Be terse."), "Summarize this paragraph.")
    .max_tokens(256)
    .temperature(0.2);
```

A `Completion` carries the generated `text`, the resolved `model` string, token `Usage`
(`input_tokens` / `output_tokens`), and a `FinishReason` (`Stop`, `Length`, `ToolUse`,
`Filtered`).

## `ProviderMeta`: the routing fingerprint

The router never probes the network to make a decision. Instead it reads each provider's
static-ish `meta()`:

```rust
pub struct ProviderMeta {
    pub id: String,
    pub display_name: String,
    pub privacy: Privacy,          // OnDevice | PrivateCloud | PublicCloud
    pub cost_per_mtok_usd: f32,    // blended USD per million tokens (0.0 on-device)
    pub typical_latency_ms: u32,   // short-request, end-to-end
    pub quality: u8,               // heuristic 0..=100
    pub capabilities: Vec<Capability>,
    pub default_model: String,
    pub context_window: u32,
}
```

`Privacy` is the axis the OS cares about most. `OnDevice` means data never leaves the
machine; `PrivateCloud` is a self-hosted or contractually-private endpoint; `PublicCloud`
is a third-party API. `Privacy::rank()` orders them `OnDevice < PrivateCloud < PublicCloud`
so privacy-sensitive policies can prefer the most private capable option.

`Capability` (`Chat`, `Tools`, `Vision`, `Embeddings`, `Code`, `LongContext`) lets the
router filter out providers that physically cannot do the job before any scoring happens.

## Policy routing

The `AiFabric` is a registry of providers plus a router. A caller passes a `Policy` and the
capabilities it needs; the Fabric scores every registered provider and picks the best.

| Policy        | Optimizes for                                              |
| ------------- | ---------------------------------------------------------- |
| `PreferLocal` | On-device first, then fall back to cloud by quality        |
| `Cheapest`    | Lowest `cost_per_mtok_usd` (on-device, at 0.0, wins)       |
| `Fastest`     | Lowest `typical_latency_ms`                                |
| `Best`        | Highest `quality`, cost-no-object                          |
| `Private`     | Excludes `PublicCloud` entirely; prefers on-device, then quality |
| `Balanced`    | Weighted blend: 0.5·quality + 0.25·(1−cost) + 0.25·(1−latency) |

Routing happens in three stages — **filter, score, fail over**:

**1. Capability + privacy filtering.** A candidate survives only if `meta.supports_all(need)`
and the policy admits its privacy tier. `Private` is the only policy that constrains privacy:
`Policy::Private` rejects every `PublicCloud` provider, so "answer privately" provably never
reaches a public API.

**2. Scoring.** Each surviving candidate gets a `score(&ProviderMeta) -> f32` (higher wins).
`PreferLocal` and `Private` add a large on-device bonus before adding quality, so a local
model outranks any cloud model that is merely better; `Balanced` normalizes quality, cost,
and latency into `0..1` and blends them. Ranking is fully deterministic: ties break by
quality desc, then latency asc, then `id` asc.

```rust
let mut fabric = AiFabric::new();
fabric.register(Arc::new(MockProvider::local()));     // private, fast, free
fabric.register(Arc::new(MockProvider::frontier()));  // higher quality, public cloud

// "Answer privately" never leaves the device:
let p = fabric.select(Policy::Private, &[Capability::Chat]).unwrap();
assert!(p.meta().is_local());

// "Best available" picks the frontier model:
let best = fabric.select(Policy::Best, &[Capability::Chat]).unwrap();
assert_eq!(best.meta().quality, 96);
```

`rank()` returns the full ordered list of `RouteCandidate { provider, meta, score }`, which a
UI can use to *explain* why a model was chosen. `select()` returns just the winner.

**3. Failover.** `AiFabric::complete()` walks the ranked candidates in order, returning the
first success and remembering the last error if a candidate fails. This makes degraded
operation automatic — if the top-ranked provider is misconfigured or unreachable, the next
capable one answers:

```rust
let mut f = AiFabric::new();
f.register(Arc::new(AnthropicProvider::new(None))); // ranks #1 on Best, but no key
f.register(Arc::new(MockProvider::local()));        // working fallback
let c = f.complete(Policy::Best, &[Capability::Chat], &req).await?;
assert_eq!(c.model, "llama-3-8b"); // failed over to the local model
```

If nothing passes the filter, `complete()` returns `ProviderError::NoProvider`.

## The providers

Four `Provider` implementations ship today:

| Provider            | `id`        | Privacy       | Notes                                          |
| ------------------- | ----------- | ------------- | ---------------------------------------------- |
| `MockProvider`      | mock-*      | configurable  | Deterministic, fully offline; demos and tests  |
| `OllamaProvider`    | `ollama`    | `OnDevice`    | Local runtime at `localhost:11434`             |
| `AnthropicProvider` | `anthropic` | `PublicCloud` | Claude Messages API request builder            |
| `OpenAiProvider`    | `openai`    | `PublicCloud` | OpenAI-compatible Chat Completions             |

`MockProvider` answers immediately with a deterministic, on-device reply and reports
estimated token usage. `MockProvider::local()` and `MockProvider::frontier()` give the
Fabric a free private model and a high-quality cloud model with no network or keys — this
is exactly what `AiFabric::demo()` and the compositor preview's Oracle panel use to draft
replies offline.

The three real providers split their work into a **pure request builder** and a **pure
response parser**, both unit-tested, with live HTTP deliberately deferred:

```rust
let p = AnthropicProvider::new(Some("secret".into()));
let spec = p.build_request(&req)?;   // -> HttpRequestSpec { method, url, headers, body }
// ... a future transport sends `spec` ...
let completion = p.parse_response(200, body)?;
```

`build_request` produces a fully-described `HttpRequestSpec` (Anthropic hoists `system` out
of the message list and uses `x-api-key`; OpenAI uses a `Bearer` token at
`/v1/chat/completions`; Ollama posts to `/api/chat` with `"stream": false`). `parse_response`
maps each vendor's JSON — including error envelopes into `ProviderError::Upstream` — back
into the common `Completion`. The `OpenAiProvider` works against any API-compatible endpoint
by changing `base_url`, which is also how a `PrivateCloud` deployment is modeled.

**HTTP is behind the `net` feature.** With `--features net`, `complete()` on
`AnthropicProvider`, `OpenAiProvider`, or `OllamaProvider` builds the request, sends it over a
blocking `ureq` transport, and parses the response into a `Completion` — verified end-to-end by
a test that stands up a local HTTP server and round-trips a real request. Without the feature
(the default), `complete()` validates configuration (surfacing a missing key early) and returns
`ProviderError::NotConfigured`, keeping the default build dependency-free, offline, and
reproducible. Routing, scoring, failover, request building, and parsing are all real and tested
today.

`AiFabric::from_env()` assembles a realistic stack — a local Ollama model, plus Anthropic and
OpenAI if their API keys are present, with an always-available on-device mock as a
last-resort fallback. Until `net` lands, the cloud entries rank but fail over to the mock.

## The OS surfaces (roadmap)

These consumers live in `nyx-shell` (codename "Atrium", roadmap) and are designed against the
shipped Fabric API:

- **Aria** — the omnipresent system assistant. Aria is a thin shell over the Fabric: it owns
  conversation context and tool-calling, but every generation is a `fabric.complete(policy,
  need, req)` call. Its default policy is `PreferLocal`, so routine help stays on-device.
- **The Oracle (⌘K)** — the system command palette and AI omnibox. Typing a question routes
  through the Fabric; typing a command runs locally. The compositor preview already renders an
  Oracle panel whose draft reply comes from an on-device mock provider.
- **Per-app AI** — apps request capabilities (`Vision`, `Code`, `Embeddings`, …) and a policy;
  the Fabric handles model selection and failover, so apps inherit local-first behavior and new
  providers for free.

### Privacy and the permission broker

On-device-first is the default everywhere: the `Private` and `PreferLocal` policies prefer
`OnDevice` providers, and `Private` makes "this never leaves my machine" a hard guarantee by
excluding public cloud at the filter stage.

Beyond model selection, **agentic** actions — an AI reading files, sending mail, running a
command, calling a tool — are gated by the OS **permission broker** (roadmap). The Fabric
decides *which model* answers; the permission broker, working with the capability-based
sandbox (see [Architecture](ARCHITECTURE.md) and [Security](ARCHITECTURE.md)), decides *what an
AI is allowed to do* and prompts for consent on privileged actions. The two are
complementary: routing controls where your data goes, the broker controls what the AI can
touch.

## Legal note

`nyx-ai` ships no model weights and embeds no third-party API client. Use of Anthropic,
OpenAI, Ollama, or any other endpoint is subject to that provider's own terms and licenses.
The crate itself is Apache-2.0.

## See also

- [Architecture](ARCHITECTURE.md) — how the Fabric fits the broader system
- [Security](ARCHITECTURE.md) — the capability model and permission broker
- [Design System](DESIGN-SYSTEM.md) — the monochrome tokens the AI surfaces render with
