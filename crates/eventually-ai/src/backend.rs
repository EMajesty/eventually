use crate::{AiEvent, TokenUsage};
use async_trait::async_trait;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::{mpsc, watch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptPolicy {
    Ask,
    Research,
    Chat,
}
#[derive(Debug, Clone)]
pub struct AiRequest {
    pub prompt: String,
    pub policy: PromptPolicy,
    pub resume_thread: Option<String>,
}
impl AiRequest {
    #[must_use]
    pub fn effective_prompt(&self) -> String {
        let policy = match self.policy {
            PromptPolicy::Ask => {
                "Answer concisely using supplied context. Avoid unnecessary research."
            }
            PromptPolicy::Research => "Research as needed and cite source references.",
            PromptPolicy::Chat => "Continue the conversation clearly and concisely.",
        };
        format!("{policy}\n\n{}", self.prompt)
    }
}
#[derive(Debug, Error)]
pub enum AiError {
    #[error("request cancelled")]
    Cancelled,
    #[error("request timed out after {0:?}")]
    Timeout(Duration),
    #[error("subprocess I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("Codex executable not found: {0}")]
    ExecutableNotFound(std::path::PathBuf),
    #[error("subprocess exited unsuccessfully: {status}; {stderr}")]
    Nonzero { status: String, stderr: String },
    #[error("protocol ended before turn.completed")]
    UnexpectedEof,
    #[error("backend failure: {0}")]
    Backend(String),
}
#[async_trait]
pub trait AiBackend: Send + Sync {
    fn name(&self) -> &'static str;

    async fn run(
        &self,
        request: AiRequest,
        events: mpsc::Sender<AiEvent>,
        cancel: watch::Receiver<bool>,
    ) -> Result<(), AiError>;
}
#[derive(Debug, Default)]
pub struct MockBackend;
#[async_trait]
impl AiBackend for MockBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    async fn run(
        &self,
        request: AiRequest,
        events: mpsc::Sender<AiEvent>,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<(), AiError> {
        if *cancel.borrow() {
            return Err(AiError::Cancelled);
        }
        events
            .send(AiEvent::ThreadStarted {
                thread_id: "mock-session-1".into(),
            })
            .await
            .map_err(|e| AiError::Backend(e.to_string()))?;
        events
            .send(AiEvent::TurnStarted)
            .await
            .map_err(|e| AiError::Backend(e.to_string()))?;
        tokio::select! {_ = cancel.changed()=>return Err(AiError::Cancelled),_ = tokio::time::sleep(Duration::from_millis(20))=>{}}
        let answer = format!("Demo advisor response: {}", request.prompt);
        events
            .send(AiEvent::AssistantMessage(answer))
            .await
            .map_err(|e| AiError::Backend(e.to_string()))?;
        events
            .send(AiEvent::TurnCompleted(TokenUsage {
                input_tokens: request.prompt.len() as u64,
                output_tokens: 8,
                ..Default::default()
            }))
            .await
            .map_err(|e| AiError::Backend(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn conversation() {
        let (tx, mut rx) = mpsc::channel(8);
        let (_c, c) = watch::channel(false);
        MockBackend
            .run(
                AiRequest {
                    prompt: "mining".into(),
                    policy: PromptPolicy::Ask,
                    resume_thread: None,
                },
                tx,
                c,
            )
            .await
            .unwrap();
        let mut n = 0;
        while rx.recv().await.is_some() {
            n += 1
        }
        assert_eq!(n, 4)
    }
    #[tokio::test]
    async fn cancellation() {
        let (tx, _events) = mpsc::channel(8);
        let (c, rx) = watch::channel(false);
        c.send(true).unwrap();
        assert!(matches!(
            MockBackend
                .run(
                    AiRequest {
                        prompt: "x".into(),
                        policy: PromptPolicy::Ask,
                        resume_thread: None
                    },
                    tx,
                    rx
                )
                .await,
            Err(AiError::Cancelled)
        ))
    }
}
