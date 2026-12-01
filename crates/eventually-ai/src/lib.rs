//! Asynchronous, interchangeable advisor backends.
mod backend;
mod codex;
mod protocol;

pub use backend::{AiBackend, AiError, AiRequest, MockBackend, PromptPolicy};
pub use codex::{CodexBackend, CodexOptions};
pub use protocol::{AiEvent, JsonlDecoder, TokenUsage, ToolState};
