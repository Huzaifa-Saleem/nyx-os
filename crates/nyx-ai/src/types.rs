//! Core request/response types for the Nyx AI Fabric.
//!
//! These are provider-agnostic: the same [`CompletionRequest`] can be routed
//! to an on-device model or a frontier cloud model without change.

use serde::{Deserialize, Serialize};

/// Who authored a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

/// A single chat message. Content is plain text for now; multimodal parts can
/// be layered on later without breaking routing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Message { role: Role::System, content: content.into() }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Message { role: Role::User, content: content.into() }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Message { role: Role::Assistant, content: content.into() }
    }
}

/// Things a model can do — used by the router to filter candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Chat,
    Tools,
    Vision,
    Embeddings,
    Code,
    LongContext,
}

/// A model-agnostic completion request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub messages: Vec<Message>,
    pub max_tokens: u32,
    pub temperature: f32,
    #[serde(default)]
    pub stop: Vec<String>,
    /// Override the provider's default model, if set.
    #[serde(default)]
    pub model: Option<String>,
}

impl Default for CompletionRequest {
    fn default() -> Self {
        CompletionRequest {
            messages: Vec::new(),
            max_tokens: 1024,
            temperature: 0.7,
            stop: Vec::new(),
            model: None,
        }
    }
}

impl CompletionRequest {
    pub fn new(messages: Vec<Message>) -> Self {
        CompletionRequest { messages, ..Default::default() }
    }

    /// Convenience: a single user turn with an optional system prompt.
    pub fn prompt(system: Option<&str>, user: &str) -> Self {
        let mut messages = Vec::new();
        if let Some(s) = system {
            messages.push(Message::system(s));
        }
        messages.push(Message::user(user));
        CompletionRequest::new(messages)
    }

    pub fn max_tokens(mut self, n: u32) -> Self {
        self.max_tokens = n;
        self
    }
    pub fn temperature(mut self, t: f32) -> Self {
        self.temperature = t;
        self
    }
    pub fn model(mut self, m: impl Into<String>) -> Self {
        self.model = Some(m.into());
        self
    }

    /// The concatenated system messages, if any (some providers want them
    /// hoisted out of the message list).
    pub fn system_prompt(&self) -> Option<String> {
        let joined: Vec<&str> = self
            .messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.content.as_str())
            .collect();
        if joined.is_empty() {
            None
        } else {
            Some(joined.join("\n\n"))
        }
    }
}

/// Token accounting for a completion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u32,
    pub output_tokens: u32,
}

impl Usage {
    pub fn total(&self) -> u32 {
        self.input_tokens + self.output_tokens
    }
}

/// Why generation stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    Length,
    ToolUse,
    Filtered,
}

/// A completed generation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Completion {
    pub text: String,
    pub model: String,
    pub usage: Usage,
    pub finish: FinishReason,
}

/// A rough token estimate (~4 chars/token) for offline accounting and the
/// mock provider. Real providers report exact usage.
pub fn estimate_tokens(text: &str) -> u32 {
    ((text.chars().count() as f32 / 4.0).ceil() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_builds_messages() {
        let r = CompletionRequest::prompt(Some("be terse"), "hello");
        assert_eq!(r.messages.len(), 2);
        assert_eq!(r.messages[0].role, Role::System);
        assert_eq!(r.system_prompt().as_deref(), Some("be terse"));
    }

    #[test]
    fn builder_chains() {
        let r = CompletionRequest::prompt(None, "hi").max_tokens(256).temperature(0.2).model("x");
        assert_eq!(r.max_tokens, 256);
        assert_eq!(r.temperature, 0.2);
        assert_eq!(r.model.as_deref(), Some("x"));
        assert!(r.system_prompt().is_none());
    }

    #[test]
    fn token_estimate_nonzero() {
        assert!(estimate_tokens("") == 1);
        assert!(estimate_tokens("the quick brown fox") >= 4);
    }
}
