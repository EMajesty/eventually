use crate::{AiBackend, AiError, AiEvent, AiRequest, JsonlDecoder};
use async_trait::async_trait;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tempfile::Builder;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::{mpsc, watch},
};

#[derive(Debug, Clone)]
pub struct CodexOptions {
    pub executable: PathBuf,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub timeout: Duration,
    pub max_line_bytes: usize,
    pub max_output_bytes: usize,
    pub web_search: Option<bool>,
    pub mcp_executable: Option<PathBuf>,
    pub persist_sessions: bool,
}
impl Default for CodexOptions {
    fn default() -> Self {
        Self {
            executable: "codex".into(),
            model: None,
            reasoning_effort: None,
            timeout: Duration::from_secs(120),
            max_line_bytes: 1024 * 1024,
            max_output_bytes: 2 * 1024 * 1024,
            web_search: None,
            mcp_executable: None,
            persist_sessions: false,
        }
    }
}
#[derive(Debug, Clone)]
pub struct CodexBackend {
    options: CodexOptions,
}
impl CodexBackend {
    #[must_use]
    pub const fn new(options: CodexOptions) -> Self {
        Self { options }
    }
    async fn terminate(child: &mut tokio::process::Child) {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
}
#[async_trait]
impl AiBackend for CodexBackend {
    fn name(&self) -> &'static str {
        "codex"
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
        let work = Builder::new().prefix("eventually-codex-").tempdir()?;
        let mut cmd = Command::new(&self.options.executable);
        cmd.arg("exec");
        if request.resume_thread.is_some() {
            cmd.arg("resume");
        }
        cmd.args(["--json", "--skip-git-repo-check"]);
        if request.resume_thread.is_none() {
            cmd.args(["--sandbox", "read-only", "--color", "never", "--cd"])
                .arg(work.path());
            if !self.options.persist_sessions {
                cmd.arg("--ephemeral");
            }
        } else {
            // `exec resume` does not accept the top-level sandbox flag in 0.146.0.
            cmd.args(["--config", "sandbox_mode=\"read-only\""]);
        }
        cmd.args(["--config", "approval_policy=\"never\""]);
        if let Some(executable) = &self.options.mcp_executable {
            let command = executable
                .to_string_lossy()
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            cmd.args([
                "--config",
                &format!("mcp_servers.eventually.command=\"{command}\""),
            ]);
            cmd.args([
                "--config",
                "mcp_servers.eventually.args=[\"mcp\",\"serve\"]",
            ]);
            cmd.args(["--config", "mcp_servers.eventually.startup_timeout_sec=10"]);
        }
        if let Some(model) = &self.options.model {
            cmd.args(["--model", model]);
        }
        if let Some(effort) = &self.options.reasoning_effort {
            cmd.args(["--config", &format!("model_reasoning_effort=\"{effort}\"")]);
        }
        if let Some(enabled) = self.options.web_search {
            cmd.args(["--config", &format!("features.web_search={enabled}")]);
        }
        if let Some(thread) = &request.resume_thread {
            cmd.arg(thread);
        }
        cmd.arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                AiError::ExecutableNotFound(self.options.executable.clone())
            } else {
                AiError::Io(error)
            }
        })?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| AiError::Backend("missing child stdin".into()))?;
        stdin
            .write_all(request.effective_prompt().as_bytes())
            .await?;
        stdin.shutdown().await?;
        drop(stdin);
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| AiError::Backend("missing child stdout".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| AiError::Backend("missing child stderr".into()))?;
        let stderr_task = tokio::spawn(async move {
            let mut b = Vec::new();
            let _ = stderr.take(64 * 1024).read_to_end(&mut b).await;
            String::from_utf8_lossy(&b).into_owned()
        });
        let deadline = tokio::time::sleep(self.options.timeout);
        tokio::pin!(deadline);
        let mut decoder =
            JsonlDecoder::new(self.options.max_line_bytes, self.options.max_output_bytes);
        let mut buf = [0_u8; 8192];
        let mut completed = false;
        loop {
            tokio::select! {
                _ = &mut deadline => {
                    Self::terminate(&mut child).await;
                    let _ = stderr_task.await;
                    return Err(AiError::Timeout(self.options.timeout));
                }
                changed = cancel.changed() => {
                    if changed.is_ok() && *cancel.borrow() {
                        Self::terminate(&mut child).await;
                        let _ = stderr_task.await;
                        return Err(AiError::Cancelled);
                    }
                }
                read = stdout.read(&mut buf) => {
                    let n = read?;
                    if n == 0 { break; }
                    for event in decoder.push(&buf[..n]) {
                        if matches!(event, AiEvent::TurnCompleted(_)) { completed = true; }
                        if events.send(event).await.is_err() {
                            Self::terminate(&mut child).await;
                            let _ = stderr_task.await;
                            return Err(AiError::Cancelled);
                        }
                    }
                }
            }
        }
        for event in decoder.finish() {
            if matches!(event, AiEvent::TurnCompleted(_)) {
                completed = true
            }
            let _ = events.send(event).await;
        }
        let status = child.wait().await?;
        let stderr = stderr_task
            .await
            .map_err(|e| AiError::Backend(e.to_string()))?;
        if !status.success() {
            return Err(AiError::Nonzero {
                status: status.to_string(),
                stderr,
            });
        }
        if !completed {
            return Err(AiError::UnexpectedEof);
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};
    fn fake(body: &str) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("fake");
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut mode = fs::metadata(&p).unwrap().permissions();
        mode.set_mode(0o755);
        fs::set_permissions(&p, mode).unwrap();
        (d, p)
    }
    #[tokio::test]
    async fn successful_process() {
        let (_d, p) = fake(
            "printf '%s\\n' '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"cached_input_tokens\":0,\"cache_write_input_tokens\":0,\"output_tokens\":1,\"reasoning_output_tokens\":0}}'",
        );
        let (tx, _events) = mpsc::channel(8);
        let (_c, rx) = watch::channel(false);
        let o = CodexOptions {
            executable: p,
            ..CodexOptions::default()
        };
        assert!(
            CodexBackend::new(o)
                .run(
                    AiRequest {
                        prompt: "x".into(),
                        policy: crate::PromptPolicy::Ask,
                        resume_thread: None,
                    },
                    tx,
                    rx
                )
                .await
                .is_ok()
        )
    }
    #[tokio::test]
    async fn nonzero() {
        let (_d, p) = fake("echo bad >&2; exit 7");
        let (tx, _events) = mpsc::channel(8);
        let (_c, rx) = watch::channel(false);
        let o = CodexOptions {
            executable: p,
            ..CodexOptions::default()
        };
        assert!(matches!(
            CodexBackend::new(o)
                .run(
                    AiRequest {
                        prompt: "x".into(),
                        policy: crate::PromptPolicy::Ask,
                        resume_thread: None,
                    },
                    tx,
                    rx
                )
                .await,
            Err(AiError::Nonzero { .. })
        ))
    }
    #[tokio::test]
    async fn timeout() {
        let (_d, p) = fake("sleep 10");
        let (tx, mut events) = mpsc::channel(8);
        let (_c, rx) = watch::channel(false);
        let o = CodexOptions {
            executable: p,
            timeout: Duration::from_millis(100),
            ..CodexOptions::default()
        };
        let result = CodexBackend::new(o)
            .run(
                AiRequest {
                    prompt: "x".into(),
                    policy: crate::PromptPolicy::Ask,
                    resume_thread: None,
                },
                tx,
                rx,
            )
            .await;
        // Keep the receiver alive until the subprocess result is observed.
        assert!(events.try_recv().is_err());
        assert!(matches!(result, Err(AiError::Timeout(_))))
    }
    #[tokio::test]
    async fn cancel() {
        let (_d, p) = fake("while :; do :; done");
        let (tx, _events) = mpsc::channel(8);
        let (c, rx) = watch::channel(false);
        let o = CodexOptions {
            executable: p,
            ..CodexOptions::default()
        };
        let task = tokio::spawn(async move {
            CodexBackend::new(o)
                .run(
                    AiRequest {
                        prompt: "x".into(),
                        policy: crate::PromptPolicy::Ask,
                        resume_thread: None,
                    },
                    tx,
                    rx,
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        c.send(true).unwrap();
        assert!(matches!(task.await.unwrap(), Err(AiError::Cancelled)))
    }

    #[tokio::test]
    async fn missing_executable_is_explicit() {
        let (tx, _events) = mpsc::channel(8);
        let (_cancel, rx) = watch::channel(false);
        let options = CodexOptions {
            executable: PathBuf::from("/definitely/missing/eventually-codex"),
            ..CodexOptions::default()
        };
        assert!(matches!(
            CodexBackend::new(options)
                .run(
                    AiRequest {
                        prompt: "x".into(),
                        policy: crate::PromptPolicy::Ask,
                        resume_thread: None,
                    },
                    tx,
                    rx,
                )
                .await,
            Err(AiError::ExecutableNotFound(_))
        ));
    }

    #[tokio::test]
    async fn resume_uses_backend_thread_identity() {
        let (d, p) = fake(
            "printf '%s' \"$*\" > ARGS_FILE; printf '%s\\n' '{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"cached_input_tokens\":0,\"cache_write_input_tokens\":0,\"output_tokens\":1,\"reasoning_output_tokens\":0}}'",
        );
        let args_file = d.path().join("args");
        let script = fs::read_to_string(&p)
            .unwrap()
            .replace("ARGS_FILE", args_file.to_string_lossy().as_ref());
        fs::write(&p, script).unwrap();
        let (tx, _events) = mpsc::channel(8);
        let (_cancel, rx) = watch::channel(false);
        CodexBackend::new(CodexOptions {
            executable: p,
            ..Default::default()
        })
        .run(
            AiRequest {
                prompt: "continue".into(),
                policy: crate::PromptPolicy::Chat,
                resume_thread: Some("thread-7".into()),
            },
            tx,
            rx,
        )
        .await
        .unwrap();
        let args = fs::read_to_string(args_file).unwrap();
        assert!(args.contains("resume"));
        assert!(args.contains("thread-7"));
    }
}
