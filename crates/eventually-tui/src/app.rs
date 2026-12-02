use eventually_ai::{AiBackend, AiEvent, AiRequest, PromptPolicy, TokenUsage};
use eventually_auth::{AuthClient, CharacterCredential, CredentialStore};
use eventually_core::{
    Action, AiActivity, AppState, Command, CommandRegistry, Freshness, InputEngine, InputEvent,
    Key, Mode, Page, ThemeConfig,
};
use eventually_esi::{DataSource, EsiClient, models::RoutePreference};
use eventually_universe::{
    Attribute, EntityKind, Item, Progress, RequirementStatus, SdeManager, UniverseDb,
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
use tokio_util::sync::CancellationToken;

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

#[derive(Debug)]
enum EsiEvent {
    Status(eventually_esi::Cached<eventually_esi::models::ServerStatus>),
    System {
        id: i64,
        name: String,
        data: eventually_esi::Cached<eventually_esi::models::SolarSystem>,
        constellation: Option<String>,
        region: Option<String>,
    },
    Region {
        id: i64,
        name: String,
    },
    Item {
        id: i64,
        name: String,
    },
    Intel {
        jumps: Option<u64>,
        ship: Option<u64>,
        pod: Option<u64>,
        npc: Option<u64>,
        source: DataSource,
        fetched_at: i64,
    },
    Market {
        reference: Option<f64>,
        buy: Option<(f64, i64, i64)>,
        sell: Option<(f64, i64, i64)>,
        source: DataSource,
        fetched_at: i64,
    },
    Route {
        destination: String,
        systems: eventually_esi::Cached<Vec<i64>>,
    },
    CacheCount(i64),
    CacheCleared(u64),
    CharacterTelemetry {
        ship: Option<eventually_esi::models::CharacterShip>,
        location: Option<eventually_esi::models::CharacterLocation>,
        online: Option<eventually_esi::models::CharacterOnline>,
        wallet: Option<f64>,
        skills: Option<eventually_esi::models::CharacterSkills>,
        queue: Vec<eventually_esi::models::SkillQueueEntry>,
        mining: Vec<eventually_esi::models::MiningEntry>,
    },
    Error(String),
}
enum AuthEvent {
    Authorized(CharacterCredential),
    Removed(i64),
    Failed(String),
}
enum UniverseEvent {
    Found(Item, Vec<Attribute>, Vec<RequirementStatus>),
    Status(String),
    Installed(UniverseDb, String),
    Failed(String),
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
    pub static_item: Option<Item>,
    pub static_attributes: Vec<Attribute>,
    pub static_requirements: Vec<RequirementStatus>,
    pub sde_status: String,
    auth: Option<AuthClient>,
    credentials: Option<Arc<dyn CredentialStore>>,
    auth_tx: mpsc::Sender<AuthEvent>,
    auth_rx: mpsc::Receiver<AuthEvent>,
    auth_cancel: Option<CancellationToken>,
    auth_task: Option<JoinHandle<()>>,
    esi: Option<EsiClient>,
    esi_tx: mpsc::Sender<EsiEvent>,
    esi_rx: mpsc::Receiver<EsiEvent>,
    esi_tasks: Vec<JoinHandle<()>>,
    universe: Option<UniverseDb>,
    sde_manager: Option<SdeManager>,
    universe_tx: mpsc::Sender<UniverseEvent>,
    universe_rx: mpsc::Receiver<UniverseEvent>,
    sde_cancel: Option<CancellationToken>,
    context_enabled: bool,
    context_max_bytes: usize,
    static_context_enabled: bool,
    static_context_max_bytes: usize,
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
        let (esi_tx, esi_rx) = mpsc::channel(64);
        let (auth_tx, auth_rx) = mpsc::channel(8);
        let (universe_tx, universe_rx) = mpsc::channel(32);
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
            static_item: None,
            static_attributes: vec![],
            static_requirements: vec![],
            sde_status: "not installed".into(),
            auth: None,
            credentials: None,
            auth_tx,
            auth_rx,
            auth_cancel: None,
            auth_task: None,
            esi: None,
            esi_tx,
            esi_rx,
            esi_tasks: Vec::new(),
            universe: None,
            sde_manager: None,
            universe_tx,
            universe_rx,
            sde_cancel: None,
            context_enabled: true,
            context_max_bytes: 4096,
            static_context_enabled: true,
            static_context_max_bytes: 4096,
            backend,
            events_tx,
            events_rx,
            cancel: None,
            task: None,
            quit: false,
        }
    }

    #[must_use]
    pub fn with_universe(mut self, db: UniverseDb) -> Self {
        self.universe = Some(db);
        self.sde_status = "installed · offline queries ready".into();
        self
    }
    #[must_use]
    pub fn with_static_context(mut self, enabled: bool, max_bytes: usize) -> Self {
        self.static_context_enabled = enabled;
        self.static_context_max_bytes = max_bytes;
        self
    }
    #[must_use]
    pub fn with_sde_manager(mut self, manager: SdeManager) -> Self {
        self.sde_manager = Some(manager);
        self
    }

    #[must_use]
    pub fn with_auth(
        mut self,
        client: AuthClient,
        store: Arc<dyn CredentialStore>,
        credentials: Vec<CharacterCredential>,
        active_id: Option<i64>,
        private_context_enabled: bool,
    ) -> Self {
        self.state.character.characters = credentials
            .into_iter()
            .map(|value| eventually_core::CharacterSummary {
                id: value.character_id,
                name: value.character_name,
                scopes: value.scopes,
                active: false,
            })
            .collect();
        self.state.character.active_id = active_id
            .filter(|id| self.state.character.characters.iter().any(|x| x.id == *id))
            .or_else(|| self.state.character.characters.first().map(|x| x.id));
        for value in &mut self.state.character.characters {
            value.active = Some(value.id) == self.state.character.active_id;
        }
        self.state.character.auth_status = "ready".into();
        self.state.character.private_context_enabled = private_context_enabled;
        self.auth = Some(client);
        self.credentials = Some(store);
        self
    }

    #[must_use]
    pub fn with_esi(
        mut self,
        client: EsiClient,
        context_enabled: bool,
        context_max_bytes: usize,
    ) -> Self {
        self.esi = Some(client);
        self.context_enabled = context_enabled;
        self.context_max_bytes = context_max_bytes;
        self
    }

    pub fn initial_refresh(&mut self) {
        if self.state.demo {
            return;
        }
        self.refresh_status(false);
        self.refresh_cache_count();
        self.refresh_character(false);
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
            Action::Cancel => {
                if let Some(cancel) = &self.auth_cancel {
                    cancel.cancel();
                    self.state.character.auth_status = "cancelled".into();
                } else {
                    self.cancel_ai();
                }
            }
            Action::Help => self.state.navigate(Page::Help),
            Action::Yank => {
                self.state.status =
                    "yank unavailable: terminal clipboard integration is not configured".into()
            }
            Action::Refresh => self.refresh_page(true),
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
                    let prompt = self.attach_context(prompt);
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
                Command::Status | Command::EsiStatus => self.refresh_status(true),
                Command::Login => self.start_login(),
                Command::Logout { confirmed: false } => {
                    self.state.status =
                        "logout removes the active character credential; run :logout confirm".into()
                }
                Command::Logout { confirmed: true } => self.logout(),
                Command::Characters => self.state.navigate(Page::Characters),
                Command::Character(name) => self.select_character(name),
                Command::AuthStatus => {
                    self.state.status = format!(
                        "auth {} · {} character(s)",
                        self.state.character.auth_status,
                        self.state.character.characters.len()
                    )
                }
                Command::AuthScopes => {
                    self.state.status = self.active_character().map_or_else(
                        || "no active character".into(),
                        |x| format!("granted scopes: {}", x.scopes.join(", ")),
                    )
                }
                Command::AuthRenew => {
                    self.state.status = "reauthorization starts a new consent flow".into();
                    self.start_login();
                }
                Command::SdeStatus => {
                    self.state.navigate(Page::StaticData);
                    self.report_sde_status();
                }
                Command::SdeCheck => self.check_sde(),
                Command::SdeInstall | Command::SdeUpdate => self.install_sde(),
                Command::SdeCancel => {
                    if let Some(c) = self.sde_cancel.take() {
                        c.cancel();
                        self.sde_status = "cancelled · previous database preserved".into()
                    } else {
                        self.state.status = "no SDE import running".into()
                    }
                }
                Command::Item(name) => self.find_static(name, None),
                Command::Ship(name) => self.find_static(name, Some(EntityKind::Ship)),
                Command::Skill(name) => self.find_static(name, Some(EntityKind::Skill)),
                Command::Agent(name) => self.find_static(name, Some(EntityKind::Agent)),
                Command::System(name) => match name.as_deref() {
                    Some("info") | None => self.refresh_selected_system(true),
                    Some(name) => self.select_system(name.to_owned()),
                },
                Command::Intel(name) => {
                    self.state.navigate(Page::Intelligence);
                    if let Some(name) = name {
                        self.select_system(name);
                    } else {
                        self.refresh_intel(true);
                    }
                }
                Command::Market(name) => {
                    self.state.navigate(Page::Market);
                    if let Some(name) = name {
                        self.select_item(name);
                    } else {
                        self.refresh_market(true);
                    }
                }
                Command::Region(name) => self.select_region(name),
                Command::Route(arguments) => self.lookup_route(arguments),
                Command::Refresh(scope) => match scope.as_deref() {
                    None => self.refresh_page(true),
                    Some("status") => self.refresh_status(true),
                    Some("intel") => self.refresh_intel(true),
                    Some("market") => self.refresh_market(true),
                    Some(other) => {
                        self.state.error = Some(format!("unknown refresh scope '{other}'"))
                    }
                },
                Command::CacheStatus => self.refresh_cache_count(),
                Command::CacheClear { confirmed: false } => {
                    self.state.status =
                        "cache clear is destructive; run :cache clear confirm".into()
                }
                Command::CacheClear { confirmed: true } => self.clear_cache(),
                Command::Quit => self.quit = true,
            },
            Err(error) => self.state.error = Some(error.to_string()),
        }
    }

    fn report_sde_status(&mut self) {
        let Some(db) = self.universe.clone() else {
            self.state.status = "SDE not installed · run :sde install".into();
            return;
        };
        let tx = self.universe_tx.clone();
        let trained = std::collections::HashMap::from_iter(
            self.state.character.trained_skills.iter().copied(),
        );
        tokio::spawn(async move {
            let e = match db.info().await {
                Ok(i) => UniverseEvent::Status(format!(
                    "installed {} · build {} · {} tables · {} MiB",
                    i.release,
                    i.build_number,
                    i.table_count,
                    i.database_size_bytes / 1_048_576
                )),
                Err(e) => UniverseEvent::Failed(e.to_string()),
            };
            let _ = tx.send(e).await;
        });
    }
    fn check_sde(&mut self) {
        let Some(manager) = self.sde_manager.clone() else {
            self.state.error = Some("SDE manager unavailable in demo mode".into());
            return;
        };
        self.state.navigate(Page::StaticData);
        self.sde_status = "checking official manifest…".into();
        let tx = self.universe_tx.clone();
        tokio::spawn(async move {
            let e = match manager.discover().await {
                Ok(m) => UniverseEvent::Status(format!(
                    "available {} · build {}",
                    m.release, m.build_number
                )),
                Err(e) => UniverseEvent::Failed(e.to_string()),
            };
            let _ = tx.send(e).await;
        });
    }
    fn install_sde(&mut self) {
        let Some(manager) = self.sde_manager.clone() else {
            self.state.error = Some("SDE manager unavailable in demo mode".into());
            return;
        };
        if self.sde_cancel.is_some() {
            self.state.status = "SDE import already running".into();
            return;
        }
        self.state.navigate(Page::StaticData);
        let cancel = CancellationToken::new();
        self.sde_cancel = Some(cancel.clone());
        let tx = self.universe_tx.clone();
        tokio::spawn(async move {
            let progress_tx = tx.clone();
            let result = manager
                .install(cancel, move |p| {
                    let _ = progress_tx.try_send(UniverseEvent::Status(match p {
                        Progress::Discovering => "discovering release".into(),
                        Progress::Downloading {
                            table,
                            completed,
                            total,
                            bytes,
                        } => format!("downloading {table} · {completed}/{total} · {bytes} bytes"),
                        Progress::Importing {
                            table,
                            completed,
                            total,
                        } => format!("importing {table} · {completed}/{total}"),
                        Progress::Validating => "validating replacement database".into(),
                        Progress::Activating => "activating replacement database".into(),
                        Progress::Complete { release } => format!("installed {release}"),
                    }));
                })
                .await;
            let e = match result {
                Ok(i) => match UniverseDb::open(
                    eventually_core::Config::universe_database_path().unwrap_or_default(),
                )
                .await
                {
                    Ok(db) => UniverseEvent::Installed(db, i.release),
                    Err(e) => UniverseEvent::Failed(e.to_string()),
                },
                Err(e) => UniverseEvent::Failed(e.to_string()),
            };
            let _ = tx.send(e).await;
        });
    }
    fn find_static(&mut self, name: String, kind: Option<EntityKind>) {
        let Some(db) = self.universe.clone() else {
            self.state.error = Some("static database not installed; run :sde install".into());
            return;
        };
        let tx = self.universe_tx.clone();
        tokio::spawn(async move {
            let e = async {
                let found = db
                    .search(&name, 25)
                    .await?
                    .into_iter()
                    .find(|x| kind.is_none_or(|k| x.kind == k))
                    .ok_or_else(|| {
                        eventually_universe::Error::Invalid(format!("'{name}' not found"))
                    })?;
                let item = db.item(found.id).await?.ok_or_else(|| {
                    eventually_universe::Error::Invalid("entity has no item detail".into())
                })?;
                let attrs = db.attributes(item.id).await?;
                let requirements = db.evaluate_requirements(item.id, &trained).await?;
                Ok::<_, eventually_universe::Error>((item, attrs, requirements))
            }
            .await;
            let _ = tx
                .send(match e {
                    Ok((i, a, r)) => UniverseEvent::Found(i, a, r),
                    Err(e) => UniverseEvent::Failed(e.to_string()),
                })
                .await;
        });
    }

    pub fn drain_universe(&mut self) {
        while let Ok(event) = self.universe_rx.try_recv() {
            match event {
                UniverseEvent::Found(item, attrs, requirements) => {
                    self.static_attributes = attrs;
                    self.static_requirements = requirements;
                    self.state.status = format!("static item selected: {}", item.name);
                    self.static_item = Some(item);
                    self.state.navigate(Page::Items)
                }
                UniverseEvent::Status(s) => {
                    self.sde_status = s.clone();
                    self.state.status = s
                }
                UniverseEvent::Installed(db, release) => {
                    self.universe = Some(db);
                    self.sde_cancel = None;
                    self.sde_status = format!("installed {release} · offline queries ready")
                }
                UniverseEvent::Failed(e) => {
                    self.sde_cancel = None;
                    self.state.error = Some(e)
                }
            }
        }
    }

    fn start_login(&mut self) {
        self.state.navigate(Page::Characters);
        let (Some(client), Some(store)) = (self.auth.clone(), self.credentials.clone()) else {
            self.state.error = Some("authentication is not configured; set auth.client_id".into());
            return;
        };
        if self.auth_task.as_ref().is_some_and(|x| !x.is_finished()) {
            self.state.status = "authorization already running; Esc cancels".into();
            return;
        }
        let cancel = CancellationToken::new();
        self.auth_cancel = Some(cancel.clone());
        let tx = self.auth_tx.clone();
        self.state.character.auth_status = "waiting for browser authorization".into();
        self.auth_task = Some(tokio::spawn(async move {
            let event = match client.authorize(store.as_ref(), cancel).await {
                Ok(value) => AuthEvent::Authorized(value),
                Err(error) => AuthEvent::Failed(error.to_string()),
            };
            let _ = tx.send(event).await;
        }));
    }
    fn logout(&mut self) {
        let (Some(id), Some(store)) = (self.state.character.active_id, self.credentials.clone())
        else {
            self.state.status = "no active character".into();
            return;
        };
        let tx = self.auth_tx.clone();
        tokio::spawn(async move {
            let event = match store.remove(id).await {
                Ok(()) => AuthEvent::Removed(id),
                Err(e) => AuthEvent::Failed(e.to_string()),
            };
            let _ = tx.send(event).await;
        });
    }
    fn select_character(&mut self, name: Option<String>) {
        if name.as_deref() == Some("info") || name.is_none() {
            self.state.navigate(Page::Characters);
            return;
        }
        let name = name.expect("checked");
        let id = self
            .state
            .character
            .characters
            .iter()
            .find(|x| x.name.eq_ignore_ascii_case(&name))
            .map(|x| x.id);
        if let Some(id) = id {
            self.state.character.active_id = Some(id);
            for value in &mut self.state.character.characters {
                value.active = value.id == id;
            }
            self.state.status = format!("active character: {name}");
            if let Some(store) = self.credentials.clone() {
                tokio::spawn(async move {
                    let _ = store.set_active(Some(id)).await;
                });
            }
            self.refresh_character(false);
        } else {
            self.state.error = Some(format!("authorized character '{name}' not found"));
        }
    }
    fn active_character(&self) -> Option<&eventually_core::CharacterSummary> {
        let id = self.state.character.active_id?;
        self.state.character.characters.iter().find(|x| x.id == id)
    }
    fn refresh_character(&mut self, force: bool) {
        let (Some(id), Some(client), Some(auth), Some(store)) = (
            self.state.character.active_id,
            self.esi.clone(),
            self.auth.clone(),
            self.credentials.clone(),
        ) else {
            return;
        };
        self.state.character.auth_status = "synchronizing".into();
        self.spawn_esi(async move {
            let credential = match auth.refresh(store.as_ref(), id).await {
                Ok(x) => x,
                Err(e) => return EsiEvent::Error(format!("character authorization: {e}")),
            };
            let context = credential.scopes.join(" ");
            let token = credential.access_token;
            let (location, ship, online, wallet, skills, queue, mining) = tokio::join!(
                client.character_location(id, &context, &token, force),
                client.character_ship(id, &context, &token, force),
                client.character_online(id, &context, &token, force),
                client.character_wallet(id, &context, &token, force),
                client.character_skills(id, &context, &token, force),
                client.character_skillqueue(id, &context, &token, force),
                client.character_mining(id, &context, &token, force),
            );
            EsiEvent::CharacterTelemetry {
                ship: ship.ok().map(|x| x.data),
                location: location.ok().map(|x| x.data),
                online: online.ok().map(|x| x.data),
                wallet: wallet.ok().map(|x| x.data),
                skills: skills.ok().map(|x| x.data),
                queue: queue.map_or_else(|_| vec![], |x| x.data),
                mining: mining.map_or_else(|_| vec![], |x| x.data),
            }
        });
    }
    pub fn drain_auth(&mut self) {
        while let Ok(event) = self.auth_rx.try_recv() {
            match event {
                AuthEvent::Authorized(value) => {
                    self.state.character.active_id = Some(value.character_id);
                    self.state
                        .character
                        .characters
                        .retain(|x| x.id != value.character_id);
                    self.state
                        .character
                        .characters
                        .push(eventually_core::CharacterSummary {
                            id: value.character_id,
                            name: value.character_name.clone(),
                            scopes: value.scopes,
                            active: true,
                        });
                    for x in &mut self.state.character.characters {
                        x.active = x.id == value.character_id;
                    }
                    self.state.character.auth_status = "authorized".into();
                    self.state.status = format!("authorized {}", value.character_name);
                    self.refresh_character(false);
                }
                AuthEvent::Removed(id) => {
                    self.state.character.characters.retain(|x| x.id != id);
                    self.state.character.active_id = None;
                    if let Some(store) = self.credentials.clone() {
                        tokio::spawn(async move {
                            let _ = store.set_active(None).await;
                        });
                    }
                    self.state.character.auth_status = "credential removed".into();
                }
                AuthEvent::Failed(error) => {
                    self.state.character.auth_status = "failed".into();
                    self.state.error = Some(error);
                }
            }
        }
        if self.auth_task.as_ref().is_some_and(JoinHandle::is_finished) {
            self.auth_task = None;
            self.auth_cancel = None;
        }
    }
    #[must_use]
    pub fn auth_running(&self) -> bool {
        self.auth_task.as_ref().is_some_and(|x| !x.is_finished())
    }

    fn spawn_esi(&mut self, future: impl std::future::Future<Output = EsiEvent> + Send + 'static) {
        self.state.public.active_requests += 1;
        let tx = self.esi_tx.clone();
        self.esi_tasks.retain(|task| !task.is_finished());
        self.esi_tasks.push(tokio::spawn(async move {
            let _ = tx.send(future.await).await;
        }));
    }

    fn refresh_status(&mut self, force: bool) {
        let Some(client) = self.esi.clone() else {
            self.state.status = "ESI unavailable in demo mode".into();
            return;
        };
        self.state.public.connectivity = "connecting".into();
        self.state.public.freshness = Freshness::Refreshing;
        self.spawn_esi(async move {
            client
                .status(force)
                .await
                .map(EsiEvent::Status)
                .unwrap_or_else(|e| EsiEvent::Error(e.to_string()))
        });
    }
    fn refresh_cache_count(&mut self) {
        if let Some(client) = self.esi.clone() {
            self.spawn_esi(async move {
                client
                    .cache_count()
                    .await
                    .map(EsiEvent::CacheCount)
                    .unwrap_or_else(|e| EsiEvent::Error(e.to_string()))
            });
        }
    }
    fn clear_cache(&mut self) {
        if let Some(client) = self.esi.clone() {
            self.spawn_esi(async move {
                client
                    .clear_cache()
                    .await
                    .map(EsiEvent::CacheCleared)
                    .unwrap_or_else(|e| EsiEvent::Error(e.to_string()))
            });
        }
    }
    fn select_system(&mut self, name: String) {
        let Some(client) = self.esi.clone() else {
            return;
        };
        self.spawn_esi(async move {
            match client.resolve_ids(std::slice::from_ref(&name)).await {
                Ok(ids) => match ids.data.systems.first() {
                    Some(found) => {
                        system_event(client.clone(), found.id, found.name.clone(), false).await
                    }
                    None => EsiEvent::Error(format!("system '{name}' not found")),
                },
                Err(e) => EsiEvent::Error(e.to_string()),
            }
        });
    }
    fn select_region(&mut self, name: String) {
        let Some(client) = self.esi.clone() else {
            return;
        };
        self.spawn_esi(async move {
            match client.resolve_ids(std::slice::from_ref(&name)).await {
                Ok(ids) => ids.data.regions.first().map_or_else(
                    || EsiEvent::Error(format!("region '{name}' not found")),
                    |r| EsiEvent::Region {
                        id: r.id,
                        name: r.name.clone(),
                    },
                ),
                Err(e) => EsiEvent::Error(e.to_string()),
            }
        });
    }
    fn select_item(&mut self, name: String) {
        let Some(client) = self.esi.clone() else {
            return;
        };
        self.spawn_esi(async move {
            match client.resolve_ids(std::slice::from_ref(&name)).await {
                Ok(ids) => ids.data.inventory_types.first().map_or_else(
                    || EsiEvent::Error(format!("item '{name}' not found")),
                    |r| EsiEvent::Item {
                        id: r.id,
                        name: r.name.clone(),
                    },
                ),
                Err(e) => EsiEvent::Error(e.to_string()),
            }
        });
    }
    fn refresh_selected_system(&mut self, force: bool) {
        let (Some(client), Some(id), Some(name)) = (
            self.esi.clone(),
            self.state.public.selected_system_id,
            self.state.public.selected_system.clone(),
        ) else {
            self.state.error = Some("select a planning system with :system <name>".into());
            return;
        };
        self.spawn_esi(async move { system_event(client, id, name, force).await });
    }
    fn refresh_intel(&mut self, force: bool) {
        let (Some(client), Some(id)) = (self.esi.clone(), self.state.public.selected_system_id)
        else {
            self.state.error = Some("select a planning system with :system <name>".into());
            return;
        };
        self.state.public.freshness = Freshness::Refreshing;
        self.spawn_esi(async move {
            let (j, k) = tokio::join!(client.system_jumps(force), client.system_kills(force));
            match (j, k) {
                (Ok(jumps), Ok(kills)) => {
                    let jump = jumps
                        .data
                        .iter()
                        .find(|x| x.system_id == id)
                        .map(|x| x.ship_jumps);
                    let kill = kills.data.iter().find(|x| x.system_id == id);
                    EsiEvent::Intel {
                        jumps: jump,
                        ship: kill.map(|x| x.ship_kills),
                        pod: kill.map(|x| x.pod_kills),
                        npc: kill.map(|x| x.npc_kills),
                        source: if jumps.source == DataSource::StaleCache
                            || kills.source == DataSource::StaleCache
                        {
                            DataSource::StaleCache
                        } else {
                            jumps.source
                        },
                        fetched_at: jumps.fetched_at.min(kills.fetched_at),
                    }
                }
                (Err(e), _) | (_, Err(e)) => EsiEvent::Error(e.to_string()),
            }
        });
    }
    fn refresh_market(&mut self, force: bool) {
        let (Some(client), Some(region), Some(item)) = (
            self.esi.clone(),
            self.state.public.selected_region_id,
            self.state.public.selected_item_id,
        ) else {
            self.state.error =
                Some("select an item and region with :market <item> and :region <name>".into());
            return;
        };
        self.state.public.freshness = Freshness::Refreshing;
        self.spawn_esi(async move {
            let (p, o) = tokio::join!(
                client.market_prices(force),
                client.market_orders(region, "all", 1, force)
            );
            match (p, o) {
                (Ok(prices), Ok(orders)) => {
                    let reference = prices
                        .data
                        .iter()
                        .find(|x| x.type_id == item)
                        .and_then(|x| x.average_price.or(x.adjusted_price));
                    let buy = orders
                        .data
                        .iter()
                        .filter(|x| x.type_id == item && x.is_buy_order)
                        .max_by(|a, b| a.price.total_cmp(&b.price))
                        .map(|x| (x.price, x.volume_remain, x.location_id));
                    let sell = orders
                        .data
                        .iter()
                        .filter(|x| x.type_id == item && !x.is_buy_order)
                        .min_by(|a, b| a.price.total_cmp(&b.price))
                        .map(|x| (x.price, x.volume_remain, x.location_id));
                    EsiEvent::Market {
                        reference,
                        buy,
                        sell,
                        source: orders.source,
                        fetched_at: orders.fetched_at,
                    }
                }
                (Err(e), _) | (_, Err(e)) => EsiEvent::Error(e.to_string()),
            }
        });
    }
    fn lookup_route(&mut self, args: Vec<String>) {
        let Some(client) = self.esi.clone() else {
            return;
        };
        let (selected_id, selected_name) = (
            self.state.public.selected_system_id,
            self.state.public.selected_system.clone(),
        );
        if args.is_empty() {
            return;
        }
        self.state.navigate(Page::Navigation);
        self.spawn_esi(async move {
            let (origin_name, dest_name) = if args.len() == 1 {
                let Some(origin) = selected_name else {
                    return EsiEvent::Error("select an origin system first".into());
                };
                (origin, args[0].clone())
            } else {
                (args[0].clone(), args[1].clone())
            };
            let names = vec![origin_name.clone(), dest_name.clone()];
            match client.resolve_ids(&names).await {
                Ok(ids) => {
                    let find = |n: &str| {
                        ids.data
                            .systems
                            .iter()
                            .find(|x| x.name.eq_ignore_ascii_case(n))
                            .map(|x| x.id)
                    };
                    let origin = find(&origin_name).or(selected_id);
                    let dest = find(&dest_name);
                    match (origin, dest) {
                        (Some(origin), Some(destination)) => {
                            let req = eventually_esi::models::RouteRequest {
                                origin,
                                destination,
                                preference: RoutePreference::Shorter,
                                security_penalty: 50,
                            };
                            client
                                .route(&req)
                                .await
                                .map(|systems| EsiEvent::Route {
                                    destination: dest_name,
                                    systems,
                                })
                                .unwrap_or_else(|e| EsiEvent::Error(e.to_string()))
                        }
                        _ => EsiEvent::Error("route system name not found".into()),
                    }
                }
                Err(e) => EsiEvent::Error(e.to_string()),
            }
        });
    }
    fn refresh_page(&mut self, force: bool) {
        match self.state.page {
            Page::Dashboard => self.refresh_status(force),
            Page::Intelligence => self.refresh_intel(force),
            Page::Market => self.refresh_market(force),
            Page::Navigation => self.state.status = "repeat :route to recalculate".into(),
            Page::Wallet | Page::Skills | Page::Mining | Page::Characters => {
                self.refresh_character(force)
            }
            _ => self.state.status = "refresh unavailable on this page".into(),
        }
    }

    fn attach_context(&mut self, prompt: String) -> String {
        if !self.context_enabled || self.state.demo {
            return prompt;
        }
        let mut context = build_public_context(&self.state, self.context_max_bytes);
        if self.static_context_enabled
            && let Some(item) = &self.static_item
        {
            let verified = format!(
                "\nOfficial SDE item: {} (type {}). Group: {}. Volume: {:?} m3. Installed static data; base values, not character-adjusted.\n",
                item.name,
                item.id,
                item.group_name.as_deref().unwrap_or("unknown"),
                item.volume
            );
            let verified = format!("{verified}SDE status: {}\n", self.sde_status);
            if verified.len() <= self.static_context_max_bytes
                && context.len() + verified.len()
                    <= self.context_max_bytes + self.static_context_max_bytes
            {
                context.push_str(&verified);
            }
            let requirements = self
                .static_requirements
                .iter()
                .map(|r| {
                    if self.state.character.private_context_enabled {
                        format!(
                            "{} {} (trained {}, {})",
                            r.skill_name,
                            r.required_level,
                            r.trained_level,
                            if r.satisfied { "met" } else { "missing" }
                        )
                    } else {
                        format!("{} {}", r.skill_name, r.required_level)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let requirements = format!("Official recursive skill requirements: {requirements}\n");
            if !self.static_requirements.is_empty()
                && requirements.len() <= self.static_context_max_bytes
                && context.len() + requirements.len()
                    <= self.context_max_bytes + self.static_context_max_bytes
            {
                context.push_str(&requirements);
            }
        }
        if context.is_empty() {
            prompt
        } else {
            self.state.status = format!("AI context attached ({} bytes)", context.len());
            format!(
                "{prompt}\n\n[EVENTUALLY supplied public data; distinguish facts from interpretation]\n{context}"
            )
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

    pub fn drain_esi(&mut self) {
        while let Ok(event) = self.esi_rx.try_recv() {
            self.state.public.active_requests = self.state.public.active_requests.saturating_sub(1);
            match event {
                EsiEvent::Status(data) => {
                    self.state.public.players = Some(data.data.players);
                    self.state.public.server_version = Some(data.data.server_version);
                    self.state.public.last_sync = Some(data.fetched_at);
                    self.state.public.connectivity = "connected".into();
                    self.state.public.freshness = freshness(data.source);
                    self.state.status = "server status updated".into();
                }
                EsiEvent::System {
                    id,
                    name,
                    data,
                    constellation,
                    region,
                } => {
                    self.state.public.selected_system_id = Some(id);
                    self.state.public.selected_system = Some(name.clone());
                    self.state.public.security_status = Some(data.data.security_status);
                    self.state.public.constellation = constellation;
                    self.state.public.region = region;
                    self.state.public.last_sync = Some(data.fetched_at);
                    self.state.public.freshness = freshness(data.source);
                    self.state.status = format!("planning system selected: {name}");
                    if self.state.page == Page::Intelligence {
                        self.refresh_intel(false);
                    }
                }
                EsiEvent::Region { id, name } => {
                    self.state.public.selected_region_id = Some(id);
                    self.state.public.selected_region = Some(name.clone());
                    self.state.status = format!("market region selected: {name}");
                    self.refresh_market(false);
                }
                EsiEvent::Item { id, name } => {
                    self.state.public.selected_item_id = Some(id);
                    self.state.public.selected_item = Some(name.clone());
                    self.state.status = format!("market item selected: {name}");
                    self.refresh_market(false);
                }
                EsiEvent::Intel {
                    jumps,
                    ship,
                    pod,
                    npc,
                    source,
                    fetched_at,
                } => {
                    self.state.public.jumps = jumps;
                    self.state.public.ship_kills = ship;
                    self.state.public.pod_kills = pod;
                    self.state.public.npc_kills = npc;
                    self.state.public.freshness = freshness(source);
                    self.state.public.last_sync = Some(fetched_at);
                    self.state.status = "public activity metrics updated".into();
                }
                EsiEvent::Market {
                    reference,
                    buy,
                    sell,
                    source,
                    fetched_at,
                } => {
                    self.state.public.reference_price = reference;
                    self.state.public.best_buy = buy;
                    self.state.public.best_sell = sell;
                    self.state.public.freshness = freshness(source);
                    self.state.public.last_sync = Some(fetched_at);
                    self.state.status = "first page of regional orders updated".into();
                }
                EsiEvent::Route {
                    destination,
                    systems,
                } => {
                    self.state.public.route = systems.data;
                    self.state.public.route_destination = Some(destination);
                    self.state.public.freshness = freshness(systems.source);
                    self.state.public.last_sync = Some(systems.fetched_at);
                    self.state.status = "route updated; safety is not guaranteed".into();
                }
                EsiEvent::CacheCount(n) => {
                    self.state.public.cache_entries = n;
                    self.state.status = format!("cache contains {n} responses");
                }
                EsiEvent::CacheCleared(n) => {
                    self.state.public.cache_entries = 0;
                    self.state.status = format!("cleared {n} cached responses");
                }
                EsiEvent::CharacterTelemetry {
                    ship,
                    location,
                    online,
                    wallet,
                    skills,
                    queue,
                    mining,
                } => {
                    self.state.character.ship_name = ship.as_ref().map(|x| x.ship_name.clone());
                    self.state.character.ship_type_id = ship.map(|x| x.ship_type_id);
                    self.state.character.solar_system_id = location.map(|x| x.solar_system_id);
                    self.state.character.online = online.map(|x| x.online);
                    self.state.character.wallet_balance = wallet;
                    self.state.character.trained_skills = skills
                        .as_ref()
                        .map(|x| {
                            x.skills
                                .iter()
                                .map(|s| (s.skill_id, s.trained_skill_level))
                                .collect()
                        })
                        .unwrap_or_default();
                    self.state.character.total_sp = skills.map(|x| x.total_sp);
                    self.state.character.skill_queue = queue
                        .into_iter()
                        .map(|x| (x.skill_id, x.finished_level, x.finish_date))
                        .collect();
                    self.state.character.mining = mining
                        .into_iter()
                        .map(|x| (x.date, x.type_id, x.quantity, x.solar_system_id))
                        .collect();
                    self.state.character.last_sync = Some(eventually_storage::unix_now());
                    self.state.character.auth_status = "synchronized".into();
                }
                EsiEvent::Error(error) => {
                    self.state.public.connectivity = "offline or unavailable".into();
                    self.state.public.freshness = Freshness::Offline;
                    self.state.error = Some(error);
                }
            }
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
        if let Some(cancel) = self.auth_cancel.take() {
            cancel.cancel();
        }
        if let Some(task) = self.auth_task.take() {
            task.abort();
        }
        for task in self.esi_tasks.drain(..) {
            task.abort();
        }
    }
}

fn freshness(source: DataSource) -> Freshness {
    match source {
        DataSource::Network => Freshness::Live,
        DataSource::Cache | DataSource::Validated => Freshness::Cached,
        DataSource::StaleCache => Freshness::Stale,
    }
}

async fn system_event(client: EsiClient, id: i64, name: String, force: bool) -> EsiEvent {
    match client.system(id, force).await {
        Ok(data) => {
            let constellation = client
                .constellation(data.data.constellation_id, force)
                .await
                .ok();
            let region_id = data
                .data
                .region_id
                .or_else(|| constellation.as_ref().map(|value| value.data.region_id));
            let region = match region_id {
                Some(region_id) => client
                    .region(region_id, force)
                    .await
                    .ok()
                    .map(|value| value.data.name),
                None => None,
            };
            if let Err(error) = client.set_selected_system(id, &name).await {
                return EsiEvent::Error(error.to_string());
            }
            EsiEvent::System {
                id,
                name,
                data,
                constellation: constellation.map(|value| value.data.name),
                region,
            }
        }
        Err(error) => EsiEvent::Error(error.to_string()),
    }
}

#[must_use]
pub fn build_public_context(state: &AppState, max_bytes: usize) -> String {
    let mut fields = Vec::new();
    fields.push(format!("current_page: {}", state.page.title()));
    if let Some(name) = &state.public.selected_system {
        fields.push(format!("planning_system: {name} (not character location)"));
    }
    if let Some(sec) = state.public.security_status {
        fields.push(format!("security_status: {sec:.2}"));
    }
    if let Some(name) = &state.public.selected_item {
        fields.push(format!("selected_item: {name}"));
    }
    if let Some(v) = state.public.jumps {
        fields.push(format!("jumps_reported: {v}"));
    }
    if let Some(v) = state.public.ship_kills {
        fields.push(format!(
            "ship_kills_reported: {v}; zero does not prove safety"
        ));
    }
    if let Some(v) = state.public.reference_price {
        fields.push(format!(
            "global_reference_price: {v:.2}; not an executable order"
        ));
    }
    if let Some(ts) = state.public.last_sync {
        fields.push(format!("data_timestamp_unix: {ts}"));
    }
    fields.push(format!("freshness: {:?}", state.public.freshness));
    let mut text = fields.join("\n");
    while text.len() > max_bytes {
        text.pop();
    }
    text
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

    #[test]
    fn public_context_is_bounded_and_labeled() {
        let mut state = AppState::new(Page::Intelligence, false);
        state.public.selected_system = Some("X".repeat(500));
        state.public.ship_kills = Some(0);
        state.public.last_sync = Some(42);
        let context = build_public_context(&state, 256);
        assert!(context.len() <= 256);
        assert!(context.contains("planning_system"));
    }
}
