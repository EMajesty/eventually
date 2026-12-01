use eventually_ai::{AiBackend, AiEvent, AiRequest, PromptPolicy, TokenUsage};
use eventually_core::{
    Action, AiActivity, AppState, Command, CommandRegistry, InputEngine, InputEvent, Key, Mode,
    Page, ThemeConfig,
};
use futures::FutureExt;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatMessage {
    User(String),
    Assistant(String),
    Tool { label: String, active: bool },
    Diagnostic(String),
}

#[derive(Debug, Clone)]
pub struct Palette {
    pub primary: String,
    pub muted: String,
    pub warning: String,
    pub error: String,
}

pub struct App {
    pub state: AppState,
    pub input: InputEngine,
    pub commands: CommandRegistry,
    pub messages: Vec<ChatMessage>,
    pub usage: Option<TokenUsage>,
    pub session: Option<String>,
    pub started: Option<Instant>,
    pub duration: Option<Duration>,
    pub leader_popup: bool,
    pub search: String,
    pub palette: Palette,
    pub backend_name: &'static str,
    pub advisor_follow_tail: bool,
    backend: Arc<dyn AiBackend>,
    events_tx: mpsc::Sender<AiEvent>,
    pub events_rx: mpsc::Receiver<AiEvent>,
    cancel: Option<watch::Sender<bool>>,
    task: Option<JoinHandle<Result<(), eventually_ai::AiError>>>,
    pub quit: bool,
}

impl App {
    #[must_use]
    pub fn new(state: AppState, input: InputEngine, backend: Arc<dyn AiBackend>) -> Self {
        let (events_tx, events_rx) = mpsc::channel(128);
        let backend_name = backend.name();
        Self {
            state,
            input,
            commands: CommandRegistry::default(),
            messages: vec![],
            usage: None,
            session: None,
            started: None,
            duration: None,
            leader_popup: false,
            search: String::new(),
            palette: Palette {
                primary: "green".into(),
                muted: "dark-gray".into(),
                warning: "yellow".into(),
                error: "red".into(),
            },
            backend_name,
            advisor_follow_tail: true,
            backend,
            events_tx,
            events_rx,
            cancel: None,
            task: None,
            quit: false,
        }
    }

    #[must_use]
    pub fn with_theme(mut self, theme: &ThemeConfig) -> Self {
        self.palette = Palette {
            primary: theme.primary.clone(),
            muted: theme.muted.clone(),
            warning: theme.warning.clone(),
            error: theme.error.clone(),
        };
        self
    }

    pub fn key(&mut self, key: Key) {
        let event = self.input.handle(key);
        self.leader_popup = matches!(event, InputEvent::Leader(_));
        if let InputEvent::Action(action) = event {
            self.action(action);
        }
    }

    pub fn action(&mut self, action: Action) {
        match action {
            Action::SubmitCommand(text) => self.command(&text),
            Action::SubmitSearch(text) => {
                self.search = text;
                self.state.status = "search updated".into();
            }
            Action::Navigate(page) => self.state.navigate(page),
            Action::Quit => self.quit = true,
            Action::Cancel => self.cancel_ai(),
            Action::Help => self.state.navigate(Page::Help),
            Action::Yank => {
                self.state.status =
                    "yank unavailable: terminal clipboard integration is not configured".into()
            }
            Action::Refresh => self.state.status = "refresh unavailable on this page".into(),
            Action::First if self.state.page == Page::Advisor => {
                self.state.scroll = 0;
                self.advisor_follow_tail = false;
            }
            Action::Last if self.state.page == Page::Advisor => {
                self.state.scroll = u16::MAX;
                self.advisor_follow_tail = true;
            }
            Action::Move(delta) if self.state.page == Page::Advisor => {
                self.state.scroll = self.state.scroll.saturating_add_signed(delta as i16);
                self.advisor_follow_tail = false;
            }
            Action::HalfPage(delta) if self.state.page == Page::Advisor => {
                self.state.scroll = self.state.scroll.saturating_add_signed((delta * 10) as i16);
                self.advisor_follow_tail = false;
            }
            Action::FullPage(delta) if self.state.page == Page::Advisor => {
                self.state.scroll = self.state.scroll.saturating_add_signed((delta * 20) as i16);
                self.advisor_follow_tail = false;
            }
            Action::SearchNext(_) => {
                self.state.status = if self.search.is_empty() {
                    "search unavailable: enter a pattern with / first".into()
                } else {
                    format!("no further match for '{}'", self.search)
                }
            }
            Action::Activate if self.state.page == Page::Advisor => {
                self.state.status = "press :ask <prompt> to ask the advisor".into()
            }
            Action::Activate => {
                self.state.status = "inspect unavailable on this placeholder page".into()
            }
            other => self.state.reduce(&other),
        }
    }

    fn command(&mut self, text: &str) {
        match self.commands.parse(text) {
            Ok(parsed) => match parsed.command {
                Command::Navigate(page) => self.state.navigate(page),
                Command::Help(_) => self.state.navigate(Page::Help),
                Command::AiPrompt { policy, prompt } => {
                    let policy = match policy {
                        eventually_core::command::AiPolicy::Ask => PromptPolicy::Ask,
                        eventually_core::command::AiPolicy::Research => PromptPolicy::Research,
                        eventually_core::command::AiPolicy::Chat => PromptPolicy::Chat,
                    };
                    self.start_ai(prompt, policy);
                }
                Command::AiCancel => self.cancel_ai(),
                Command::AiUsage => {
                    self.state.status = self.usage.as_ref().map_or_else(
                        || "no AI usage available".into(),
                        |u| {
                            format!(
                                "tokens in {} (cached {}, uncached {}), out {}",
                                u.input_tokens,
                                u.cached_input_tokens,
                                u.uncached_input_tokens(),
                                u.output_tokens
                            )
                        },
                    )
                }
                Command::AiNew => {
                    self.messages.clear();
                    self.session = None;
                    self.usage = None;
                    self.state.status = "new conversation".into();
                }
                Command::AiStatus => {
                    self.state.status = format!(
                        "AI {:?} · backend {} · session {}",
                        self.state.ai,
                        self.backend_name,
                        self.session.as_deref().unwrap_or("none")
                    )
                }
                Command::SetTheme(name) => {
                    self.state.status =
                        format!("theme '{name}' selected; restart to apply configured palette")
                }
                Command::Quit => self.quit = true,
            },
            Err(error) => self.state.error = Some(error.to_string()),
        }
    }

    pub fn start_ai(&mut self, prompt: String, policy: PromptPolicy) {
        if self.task.as_ref().is_some_and(|task| !task.is_finished()) {
            self.state.error = Some("AI request already running; use :ai cancel".into());
            return;
        }
        self.state.navigate(Page::Advisor);
        self.messages.push(ChatMessage::User(prompt.clone()));
        self.state.ai = AiActivity::Running;
        self.state.error = None;
        if self.advisor_follow_tail {
            self.state.scroll = u16::MAX;
        }
        self.started = Some(Instant::now());
        self.duration = None;
        let backend = Arc::clone(&self.backend);
        let tx = self.events_tx.clone();
        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.cancel = Some(cancel_tx);
        self.task = Some(tokio::spawn(async move {
            backend
                .run(AiRequest { prompt, policy }, tx, cancel_rx)
                .await
        }));
    }

    pub fn cancel_ai(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(true);
            self.state.ai = AiActivity::Cancelled;
            self.duration = self.started.map(|started| started.elapsed());
            self.state.status = "AI request cancelled".into();
        } else {
            self.state.status = "no active AI request".into();
        }
    }

    pub fn drain_ai(&mut self) {
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                AiEvent::ThreadStarted { thread_id } => self.session = Some(thread_id),
                AiEvent::TurnStarted => {}
                AiEvent::AssistantMessage(text) => {
                    self.messages.push(ChatMessage::Assistant(text));
                    if self.advisor_follow_tail {
                        self.state.scroll = u16::MAX;
                    }
                }
                AiEvent::Tool {
                    name,
                    detail,
                    state,
                } => self.messages.push(ChatMessage::Tool {
                    label: detail.map_or(name.clone(), |detail| format!("{name}: {detail}")),
                    active: matches!(state, eventually_ai::ToolState::Active),
                }),
                AiEvent::TurnCompleted(usage) => {
                    self.usage = Some(usage);
                    self.state.ai = AiActivity::Completed;
                    self.duration = self.started.map(|started| started.elapsed());
                }
                AiEvent::Diagnostic(message) => {
                    self.messages.push(ChatMessage::Diagnostic(message))
                }
                AiEvent::Unknown { kind } => self.messages.push(ChatMessage::Diagnostic(format!(
                    "ignored protocol event: {}",
                    kind.unwrap_or_else(|| "unknown".into())
                ))),
            }
        }
        if self.task.as_ref().is_some_and(JoinHandle::is_finished) {
            let task = self.task.take().expect("task was checked");
            match task.now_or_never() {
                Some(Ok(Err(error))) if !matches!(self.state.ai, AiActivity::Cancelled) => {
                    self.state.ai = AiActivity::Failed;
                    let diagnostic = error.to_string();
                    self.messages
                        .push(ChatMessage::Diagnostic(diagnostic.clone()));
                    self.state.error = Some(diagnostic);
                }
                Some(Err(error)) => {
                    self.state.ai = AiActivity::Failed;
                    self.state.error = Some(error.to_string());
                }
                _ => {}
            }
            self.duration = self.started.map(|started| started.elapsed());
            self.cancel = None;
        }
    }

    #[must_use]
    pub fn mode(&self) -> Mode {
        self.input.mode()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(true);
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};
    use eventually_ai::{CodexBackend, CodexOptions, MockBackend};

    fn key(app: &mut App, code: KeyCode) {
        app.key(Key {
            code,
            modifiers: KeyModifiers::NONE,
        });
    }

    #[tokio::test]
    async fn end_to_end_keyboard_workflow() {
        let mut app = App::new(
            AppState::new(Page::Dashboard, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        key(&mut app, KeyCode::Char(' '));
        key(&mut app, KeyCode::Char('a'));
        assert_eq!(app.state.page, Page::Advisor);
        key(&mut app, KeyCode::Char(':'));
        for character in "ask Explain mining".chars() {
            key(&mut app, KeyCode::Char(character));
        }
        key(&mut app, KeyCode::Enter);
        tokio::time::sleep(Duration::from_millis(30)).await;
        app.drain_ai();
        assert!(
            app.messages
                .iter()
                .any(|message| matches!(message, ChatMessage::Assistant(_)))
        );
        key(&mut app, KeyCode::Char('j'));
        key(&mut app, KeyCode::Char('g'));
        key(&mut app, KeyCode::Char('g'));
        key(&mut app, KeyCode::Char('G'));
        key(&mut app, KeyCode::Esc);
        key(&mut app, KeyCode::Char(' '));
        key(&mut app, KeyCode::Char('d'));
        assert_eq!(app.state.page, Page::Dashboard);
    }

    #[test]
    fn advisor_scroll_following_is_explicit() {
        let mut app = App::new(
            AppState::new(Page::Advisor, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        key(&mut app, KeyCode::Char('k'));
        assert!(!app.advisor_follow_tail);
        let scroll = app.state.scroll;
        app.messages.push(ChatMessage::Assistant("new".into()));
        assert_eq!(app.state.scroll, scroll);
        key(&mut app, KeyCode::Char('G'));
        assert!(app.advisor_follow_tail);
        assert_eq!(app.state.scroll, u16::MAX);
        key(&mut app, KeyCode::Char('g'));
        key(&mut app, KeyCode::Char('g'));
        assert_eq!(app.state.scroll, 0);
    }

    #[tokio::test]
    async fn missing_codex_is_visible_in_tui_state() {
        let options = CodexOptions {
            executable: "/definitely/missing/eventually-codex".into(),
            ..CodexOptions::default()
        };
        let mut app = App::new(
            AppState::new(Page::Advisor, false),
            InputEngine::default(),
            Arc::new(CodexBackend::new(options)),
        );
        assert_eq!(app.backend_name, "codex");
        app.start_ai("test".into(), PromptPolicy::Ask);
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(1)).await;
            app.drain_ai();
            if app.state.ai == AiActivity::Failed {
                break;
            }
        }
        assert_eq!(app.state.ai, AiActivity::Failed);
        assert!(app.messages.iter().any(|message| matches!(
            message,
            ChatMessage::Diagnostic(text) if text.contains("executable not found")
        )));
    }
}
