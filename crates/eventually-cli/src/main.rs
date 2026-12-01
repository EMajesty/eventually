use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use eventually_ai::{
    AiBackend, AiEvent, AiRequest, CodexBackend, CodexOptions, MockBackend, PromptPolicy,
};
use eventually_core::{AiBackendKind, AppState, Config, InputEngine};
use eventually_tui::App;
use std::{path::PathBuf, sync::Arc};
use tokio::sync::{mpsc, watch};
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "eventually",
    version,
    about = "Keyboard-driven EVE Online operations and intelligence terminal"
)]
struct Cli {
    /// Use clearly labeled, deterministic synthetic telemetry and AI.
    #[arg(long)]
    demo: bool,
    /// Load configuration from this TOML file.
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Ask for a concise answer.
    Ask { prompt: String },
    /// Research a topic and request source references.
    Research { prompt: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    let config = Config::load(cli.config.as_deref()).context("configuration")?;
    let backend = make_backend(&config, cli.demo);
    if let Some(command) = cli.command {
        let (prompt, policy) = match command {
            Command::Ask { prompt } => (prompt, PromptPolicy::Ask),
            Command::Research { prompt } => (prompt, PromptPolicy::Research),
        };
        return headless(backend, prompt, policy).await;
    }
    let state = AppState::new(config.default_page, cli.demo);
    let mut input = InputEngine::new(config.leader_char());
    apply_bindings(&mut input, &config)?;
    eventually_tui::run(App::new(state, input, backend).with_theme(&config.theme))
        .await
        .context("terminal UI")
}

fn apply_bindings(input: &mut InputEngine, config: &Config) -> Result<()> {
    use crossterm::event::{KeyCode, KeyModifiers};
    use eventually_core::{Action, Key, Page};
    for (binding, target) in &config.keybindings {
        let sequence = binding.strip_prefix("normal.").unwrap_or(binding);
        let keys = sequence
            .chars()
            .map(|character| Key {
                code: KeyCode::Char(character),
                modifiers: KeyModifiers::NONE,
            })
            .collect();
        let action = match target.as_str() {
            "dashboard" => Action::Navigate(Page::Dashboard),
            "market" => Action::Navigate(Page::Market),
            "mining" => Action::Navigate(Page::Mining),
            "intel" => Action::Navigate(Page::Intelligence),
            "route" => Action::Navigate(Page::Navigation),
            "fit" => Action::Navigate(Page::Fittings),
            "skills" => Action::Navigate(Page::Skills),
            "wallet" => Action::Navigate(Page::Wallet),
            "missions" => Action::Navigate(Page::Missions),
            "advisor" | "ask" => Action::Navigate(Page::Advisor),
            "help" => Action::Help,
            "quit" => Action::Quit,
            other => anyhow::bail!("unknown keybinding action '{other}'"),
        };
        input.bind(keys, action).map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

fn effective_backend(config: &Config, demo: bool) -> AiBackendKind {
    if demo {
        AiBackendKind::Mock
    } else {
        config.ai.backend
    }
}

fn make_backend(config: &Config, demo: bool) -> Arc<dyn AiBackend> {
    match effective_backend(config, demo) {
        AiBackendKind::Mock => Arc::new(MockBackend),
        AiBackendKind::Codex => Arc::new(CodexBackend::new(CodexOptions {
            executable: config.ai.codex_executable.clone(),
            model: config.ai.model.clone(),
            reasoning_effort: config.ai.reasoning_effort.clone(),
            timeout: config.timeout(),
            max_line_bytes: config.ai.max_line_bytes,
            max_output_bytes: config.ai.max_output_bytes,
            web_search: config.ai.web_search,
        })),
    }
}

async fn headless(backend: Arc<dyn AiBackend>, prompt: String, policy: PromptPolicy) -> Result<()> {
    let (tx, mut rx) = mpsc::channel(128);
    let (_cancel_tx, cancel_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        backend
            .run(AiRequest { prompt, policy }, tx, cancel_rx)
            .await
    });
    while let Some(event) = rx.recv().await {
        match event {
            AiEvent::AssistantMessage(text) => println!("{text}"),
            AiEvent::Diagnostic(text) => eprintln!("diagnostic: {text}"),
            _ => {}
        }
    }
    task.await.context("AI task failed")?.context("AI request")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_precedence_is_explicit() {
        let mut config = Config::default();
        assert_eq!(effective_backend(&config, false), AiBackendKind::Codex);
        assert_eq!(make_backend(&config, false).name(), "codex");

        config.ai.backend = AiBackendKind::Mock;
        assert_eq!(effective_backend(&config, false), AiBackendKind::Mock);
        assert_eq!(make_backend(&config, false).name(), "mock");

        config.ai.backend = AiBackendKind::Codex;
        assert_eq!(effective_backend(&config, true), AiBackendKind::Mock);
        assert_eq!(make_backend(&config, true).name(), "mock");
    }
}
