//! # nyx-ai — the Nyx OS AI Fabric
//!
//! AI is a first-class OS service in Nyx, not an app. The **Fabric** is a
//! registry of model [`Provider`]s — on-device (Ollama), private, or frontier
//! cloud (Anthropic, OpenAI, or any OpenAI-compatible endpoint) — behind one
//! interface, with **policy-based routing** and automatic failover.
//!
//! Callers express intent, not a vendor:
//!
//! ```
//! use nyx_ai::{AiFabric, Policy, Capability, MockProvider};
//! use std::sync::Arc;
//!
//! let mut fabric = AiFabric::new();
//! fabric.register(Arc::new(MockProvider::local()));     // fast, private
//! fabric.register(Arc::new(MockProvider::frontier()));  // high quality
//!
//! // "Answer privately" never leaves the device:
//! let private = fabric.select(Policy::Private, &[Capability::Chat]).unwrap();
//! assert!(private.meta().is_local());
//!
//! // "Best available" picks the frontier model:
//! let best = fabric.select(Policy::Best, &[Capability::Chat]).unwrap();
//! assert_eq!(best.meta().quality, 96);
//! ```
//!
//! The actual generation call is `async` (see [`AiFabric::complete`]).

mod provider;
mod router;
mod types;

#[cfg(feature = "net")]
mod transport;

pub mod providers;

pub use provider::{HttpRequestSpec, Privacy, Provider, ProviderError, ProviderMeta};
pub use providers::{AnthropicProvider, MockProvider, OllamaProvider, OpenAiProvider};
pub use router::{AiFabric, Policy, RouteCandidate};
pub use types::{
    estimate_tokens, Capability, Completion, CompletionRequest, FinishReason, Message, Role, Usage,
};

use std::sync::Arc;

impl AiFabric {
    /// A fully-offline fabric (on-device + frontier *mocks*) — handy for demos
    /// and tests with no network or API keys.
    pub fn demo() -> Self {
        let mut f = AiFabric::new();
        f.register(Arc::new(MockProvider::local()));
        f.register(Arc::new(MockProvider::frontier()));
        f
    }

    /// A realistic fabric assembled from the environment: a local Ollama model
    /// plus Anthropic and OpenAI if their API keys are present, with an
    /// always-available on-device mock as a last-resort fallback.
    pub fn from_env() -> Self {
        let mut f = AiFabric::new();
        f.register(Arc::new(OllamaProvider::from_env()));
        f.register(Arc::new(AnthropicProvider::from_env()));
        f.register(Arc::new(OpenAiProvider::from_env()));
        f.register(Arc::new(MockProvider::local()));
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fabric() -> AiFabric {
        AiFabric::demo()
    }

    #[test]
    fn best_picks_frontier() {
        let p = fabric().select(Policy::Best, &[Capability::Chat]).unwrap();
        assert_eq!(p.id(), "mock-frontier");
    }

    #[test]
    fn prefer_local_and_private_pick_on_device() {
        let f = fabric();
        assert!(f.select(Policy::PreferLocal, &[]).unwrap().meta().is_local());
        assert!(f.select(Policy::Private, &[]).unwrap().meta().is_local());
    }

    #[test]
    fn cheapest_and_fastest_pick_local() {
        let f = fabric();
        assert_eq!(f.select(Policy::Cheapest, &[]).unwrap().id(), "mock-local");
        assert_eq!(f.select(Policy::Fastest, &[]).unwrap().id(), "mock-local");
    }

    #[test]
    fn capability_filter_excludes_incapable() {
        // Only the frontier mock has Vision; even "cheapest" must pick it.
        let f = fabric();
        let p = f.select(Policy::Cheapest, &[Capability::Vision]).unwrap();
        assert_eq!(p.id(), "mock-frontier");
    }

    #[test]
    fn private_excludes_public_cloud() {
        // A fabric of only a public-cloud provider can't satisfy Private.
        let mut f = AiFabric::new();
        f.register(Arc::new(MockProvider::frontier())); // public cloud
        assert!(f.select(Policy::Private, &[]).is_none());
    }

    #[test]
    fn complete_routes_and_runs() {
        let f = fabric();
        let req = CompletionRequest::prompt(Some("be helpful"), "hello there");
        let c = pollster::block_on(f.complete(Policy::PreferLocal, &[], &req)).unwrap();
        assert!(c.text.contains("on-device"));
        assert!(c.usage.output_tokens > 0);
    }

    #[test]
    fn failover_skips_unconfigured_provider() {
        // Anthropic with no key ranks first under Best (quality 97) but errors;
        // the fabric must fail over to the working local mock.
        let mut f = AiFabric::new();
        f.register(Arc::new(AnthropicProvider::new(None)));
        f.register(Arc::new(MockProvider::local()));
        let req = CompletionRequest::prompt(None, "hi");
        let c = pollster::block_on(f.complete(Policy::Best, &[Capability::Chat], &req)).unwrap();
        assert_eq!(c.model, "llama-3-8b");
    }

    #[test]
    fn anthropic_request_builder() {
        let p = AnthropicProvider::new(Some("secret".into()));
        let req = CompletionRequest::prompt(Some("sys"), "hi").max_tokens(64);
        let spec = p.build_request(&req).unwrap();
        assert_eq!(spec.method, "POST");
        assert!(spec.url.ends_with("/v1/messages"));
        assert!(spec.headers.iter().any(|(k, v)| k == "x-api-key" && v == "secret"));
        assert!(spec.body.contains("\"system\":\"sys\""));
        assert!(spec.body.contains("\"max_tokens\":64"));
    }

    #[test]
    fn anthropic_no_key_errors() {
        let p = AnthropicProvider::new(None);
        let req = CompletionRequest::prompt(None, "hi");
        assert!(matches!(p.build_request(&req), Err(ProviderError::NotConfigured(_))));
    }

    #[test]
    fn anthropic_parse_response() {
        let p = AnthropicProvider::new(Some("k".into()));
        let body = r#"{"model":"claude-x","content":[{"type":"text","text":"hi there"}],
            "stop_reason":"end_turn","usage":{"input_tokens":5,"output_tokens":2}}"#;
        let c = p.parse_response(200, body).unwrap();
        assert_eq!(c.text, "hi there");
        assert_eq!(c.usage.input_tokens, 5);
        assert_eq!(c.finish, FinishReason::Stop);
    }

    #[test]
    fn anthropic_parse_error_status() {
        let p = AnthropicProvider::new(Some("k".into()));
        let body = r#"{"error":{"message":"overloaded"}}"#;
        match p.parse_response(529, body) {
            Err(ProviderError::Upstream { status, message }) => {
                assert_eq!(status, 529);
                assert_eq!(message, "overloaded");
            }
            other => panic!("expected upstream error, got {other:?}"),
        }
    }

    #[test]
    fn openai_request_and_parse() {
        let p = OpenAiProvider::new(Some("k".into()));
        let req = CompletionRequest::prompt(Some("s"), "u");
        let spec = p.build_request(&req).unwrap();
        assert!(spec.url.ends_with("/v1/chat/completions"));
        assert!(spec.headers.iter().any(|(k, v)| k == "authorization" && v == "Bearer k"));
        let body = r#"{"model":"gpt","choices":[{"message":{"content":"yo"},
            "finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1}}"#;
        let c = p.parse_response(200, body).unwrap();
        assert_eq!(c.text, "yo");
        assert_eq!(c.usage.output_tokens, 1);
    }

    #[test]
    fn ollama_request_and_parse() {
        let p = OllamaProvider::new("llama3");
        let req = CompletionRequest::prompt(None, "hello");
        let spec = p.build_request(&req).unwrap();
        assert!(spec.url.ends_with("/api/chat"));
        assert!(spec.body.contains("\"stream\":false"));
        let body = r#"{"model":"llama3","message":{"role":"assistant","content":"local reply"},
            "done":true,"prompt_eval_count":4,"eval_count":2}"#;
        let c = p.parse_response(200, body).unwrap();
        assert_eq!(c.text, "local reply");
        assert_eq!(c.usage.input_tokens, 4);
    }

    #[test]
    fn rank_exposes_scores() {
        let cands = fabric().rank(Policy::Best, &[Capability::Chat]);
        assert_eq!(cands.len(), 2);
        // Sorted best-first.
        assert!(cands[0].score >= cands[1].score);
        assert_eq!(cands[0].meta.id, "mock-frontier");
    }

    /// End-to-end transport test (only with `--features net`): stand up a tiny
    /// local HTTP server, point a real OllamaProvider at it, and verify the
    /// request is sent and the response is parsed back into a Completion.
    #[cfg(feature = "net")]
    #[test]
    fn live_http_round_trip_against_local_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap();
            let request = String::from_utf8_lossy(&buf[..n]);
            assert!(request.starts_with("POST /api/chat"), "request line: {request}");

            let body = r#"{"model":"llama3","message":{"role":"assistant","content":"hello from the local server"},"done":true,"prompt_eval_count":7,"eval_count":5}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
            stream.flush().unwrap();
        });

        let mut provider = OllamaProvider::new("llama3");
        provider.base_url = format!("http://{addr}");
        let req = CompletionRequest::prompt(None, "hi there");
        let completion = pollster::block_on(provider.complete(&req)).unwrap();

        assert_eq!(completion.text, "hello from the local server");
        assert_eq!(completion.usage.input_tokens, 7);
        assert_eq!(completion.usage.output_tokens, 5);
        server.join().unwrap();
    }
}
