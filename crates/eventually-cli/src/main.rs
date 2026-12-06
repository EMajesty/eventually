use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use eventually_ai::{
    AiBackend, AiEvent, AiRequest, CodexBackend, CodexOptions, MockBackend, PromptPolicy,
};
use eventually_auth::{AuthClient, AuthConfig, CredentialStore, FileCredentialStore};
use eventually_core::{AiBackendKind, AppState, Config, InputEngine};
use eventually_esi::{
    EsiClient, EsiConfig,
    models::{RoutePreference, RouteRequest},
};
use eventually_mcp::{Capability, Limits, ServerConfig, ToolServer};
use eventually_storage::Storage;
use eventually_tui::App;
use eventually_universe::{EntityKind, SdeManager, UniverseDb};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};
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
    /// Run or inspect the local read-only MCP server.
    Mcp {
        #[command(subcommand)]
        action: McpCommand,
    },
    /// Check configuration and optional feature readiness without exposing secrets.
    Doctor { scope: Option<String> },
    /// Ask for a concise answer.
    Ask { prompt: String },
    /// Research a topic and request source references.
    Research { prompt: String },
    /// Fetch public Tranquility server status.
    Status,
    /// Resolve and inspect a public solar system.
    System { name: String },
    /// Calculate a public shortest route between named systems.
    Route { origin: String, destination: String },
    /// Manage the local official static data export.
    Sde {
        #[command(subcommand)]
        action: SdeCommand,
    },
    /// Search and inspect a static item.
    Item { name: String },
    /// Search and inspect a static ship.
    Ship { name: String },
    /// Search and inspect a static skill.
    Skill { name: String },
    /// Search for an NPC agent.
    Agent { name: String },
    /// Run deterministic mining analysis without starting the TUI.
    Mine {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Run deterministic trading analysis without starting the TUI.
    Trade {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Inspect persisted character history without starting the TUI.
    History {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Generate a deterministic bounded cross-activity plan.
    Plan {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Import, export, or inspect a local EFT fitting file.
    Fit {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Inspect blueprint recipes and ordinary manufacturing requirements.
    Industry {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}
#[derive(Debug, Subcommand)]
enum McpCommand {
    /// Serve MCP over standard input/output. Stdout is protocol-only.
    Serve,
    /// List tools enabled by the current capability configuration.
    Tools,
}
#[derive(Debug, Subcommand)]
enum SdeCommand {
    Status,
    Check,
    Install,
    Update,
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
        return match command {
            Command::Mcp { action } => headless_mcp(&config, action).await,
            Command::Doctor { scope } => doctor(&config, scope.as_deref()).await,
            Command::Ask { prompt } => headless(backend, prompt, PromptPolicy::Ask).await,
            Command::Research { prompt } => headless(backend, prompt, PromptPolicy::Research).await,
            Command::Sde { action } => headless_sde(&config, action).await,
            Command::Item { name } => headless_static(name, None).await,
            Command::Ship { name } => headless_static(name, Some(EntityKind::Ship)).await,
            Command::Skill { name } => headless_static(name, Some(EntityKind::Skill)).await,
            Command::Agent { name } => headless_static(name, Some(EntityKind::Agent)).await,
            Command::Mine { args } => headless_mine(&config, args).await,
            Command::Trade { args } => headless_trade(&config, args).await,
            Command::History { args } => headless_history(&config, args).await,
            Command::Plan { args } => headless_plan(&config, args).await,
            Command::Fit { args } => headless_fit(args).await,
            Command::Industry { args } => headless_industry(args).await,
            command => headless_esi(&config, cli.demo, command).await,
        };
    }
    let mut state = AppState::new(config.default_page, cli.demo);
    let mut input = InputEngine::new(config.leader_char());
    apply_bindings(&mut input, &config)?;
    let mut app = App::new(state.clone(), input, backend).with_theme(&config.theme);
    if !cli.demo
        && let Some(client_id) = config.auth.client_id.clone()
    {
        if config.auth.credential_storage == eventually_core::CredentialStorageKind::Keyring {
            anyhow::bail!(
                "system keyring storage is configured but unavailable in this build; select secure-file explicitly"
            )
        }
        let store: Arc<dyn CredentialStore> =
            Arc::new(FileCredentialStore::new(Config::credentials_dir()?).await?);
        let credentials = store.list().await?;
        let active_id = store.active().await?;
        let auth = AuthClient::new(AuthConfig {
            client_id,
            redirect_uri: url::Url::parse(&config.auth.redirect_uri)?,
            discovery_url: url::Url::parse(&config.auth.discovery_url)?,
            scopes: auth_scopes(
                config.navigation.waypoint_enabled,
                config.industry.private_esi_enabled,
            ),
            timeout: std::time::Duration::from_secs(config.auth.timeout_seconds),
        })?;
        app = app.with_auth(
            auth,
            store,
            credentials,
            active_id,
            config.auth.private_context_enabled,
        );
    }
    if !cli.demo {
        let client = make_esi(&config).await?;
        if let Some((id, name)) = client
            .selected_system()
            .await
            .context("restore selected system")?
        {
            state.public.selected_system_id = Some(id);
            state.public.selected_system = Some(name);
            app.state = state;
        }
        app = app.with_esi(
            client,
            config.esi.context_enabled,
            config.esi.context_max_bytes,
        );
        if let Ok(db) = UniverseDb::open(Config::universe_database_path()?).await {
            let installed = db.info().await.ok();
            app = app
                .with_universe(db)
                .with_static_context(config.sde.context_enabled, config.sde.context_max_bytes);
            if let Some(info) = installed {
                app.sde_status = format!(
                    "installed {} · build {} · offline queries ready",
                    info.release, info.build_number
                );
            }
        }
        app = app.with_sde_manager(sde_manager(&config)?);
        app = app.with_mining_storage(Storage::open(&Config::database_path()?).await?);
        app = app.with_mining_profile(mining_profile(&config));
        app = app.with_mining_assumptions(
            config.mining.travel_seconds,
            config.mining.unload_seconds,
            config.mining.uptime_percent,
            config.mining.sales_tax_percent,
        );
        app = app.with_mining_availability(config.mining.available_ore_names.clone());
        app = app.with_trading_config(config.trading.clone());
        app = app.with_navigation_config(config.navigation.clone());
        app = app.with_planning_config(config.planning.clone());
        app.initial_refresh();
    }
    eventually_tui::run(app).await.context("terminal UI")
}

async fn doctor(config: &Config, scope: Option<&str>) -> Result<()> {
    let selected = |name: &str| scope.is_none() || scope == Some(name);
    println!("EVENTUALLY readiness (secrets redacted)");
    if selected("mcp") {
        let tools = configured_capabilities(config)?;
        println!(
            "[{}] MCP: local stdio server · {} capability group(s) · no write tools",
            if config.mcp.enabled {
                "configured"
            } else {
                "optional"
            },
            tools.len()
        );
        if config.mcp.enabled {
            let executable = config
                .mcp
                .executable
                .clone()
                .or_else(|| std::env::current_exe().ok())
                .unwrap_or_else(|| "eventually".into());
            match tokio::process::Command::new(&executable)
                .arg("mcp")
                .arg("tools")
                .output()
                .await
            {
                Ok(output) if output.status.success() => println!(
                    "[ready] MCP executable: {} · {} tool(s) discoverable",
                    executable.display(),
                    String::from_utf8_lossy(&output.stdout).lines().count()
                ),
                Ok(output) => println!(
                    "[blocked] MCP executable: {} returned {}; run `eventually mcp tools` to diagnose",
                    executable.display(),
                    output.status
                ),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => println!(
                    "[blocked] MCP executable: '{}' was not found; set mcp.executable to the installed eventually binary",
                    executable.display()
                ),
                Err(error) => println!(
                    "[blocked] MCP executable check failed for {}: {error}",
                    executable.display()
                ),
            }
        } else {
            println!("[optional] MCP: set mcp.enabled = true to attach it to Codex");
        }
        if !config.mcp.private_capabilities.is_empty() {
            println!(
                "[configured] MCP private groups: {} · an active authorized character is required",
                config.mcp.private_capabilities.join(", ")
            );
        }
    }
    if selected("ai") {
        let result = tokio::process::Command::new(&config.ai.codex_executable)
            .arg("--version")
            .output()
            .await;
        match result {
            Ok(x) if x.status.success() => println!("[ready] AI: Codex executable available"),
            Ok(x) => println!("[blocked] AI: executable returned {}", x.status),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => println!(
                "[blocked] AI: '{}' not found on PATH",
                config.ai.codex_executable.display()
            ),
            Err(e) => println!("[blocked] AI: executable check failed: {e}"),
        }
    }
    if selected("esi") {
        match make_esi(config).await {
            Ok(client) => match client.status(false).await {
                Ok(x) => println!(
                    "[ready] ESI: Tranquility reachable or cached ({:?})",
                    x.source
                ),
                Err(e) => {
                    println!("[degraded] ESI: {e}; cached/static workflows may remain usable")
                }
            },
            Err(e) => println!("[blocked] ESI configuration/storage: {e}"),
        }
    }
    if selected("auth") {
        if config.auth.client_id.as_deref().is_none_or(str::is_empty) {
            println!(
                "[optional] Auth: set auth.client_id and register {}",
                config.auth.redirect_uri
            )
        } else {
            let credentials = FileCredentialStore::new(Config::credentials_dir()?).await?;
            let count = credentials.list().await?.len();
            println!(
                "[configured] Auth: client ID present · {count} stored character(s); use :login to authorize a character"
            )
        };
        println!(
            "[{}] Waypoint: {}",
            if config.navigation.waypoint_enabled {
                "optional"
            } else {
                "disabled"
            },
            if config.navigation.waypoint_enabled {
                "reauthorize for esi-ui.write_waypoint.v1"
            } else {
                "enable navigation.waypoint_enabled only if wanted"
            }
        )
    }
    if selected("sde") {
        match UniverseDb::open(Config::universe_database_path()?).await {
            Ok(db) => match db.info().await {
                Ok(i) => println!("[ready] SDE: {} build {}", i.release, i.build_number),
                Err(e) => println!("[blocked] SDE database health: {e}"),
            },
            Err(_) => println!("[optional] SDE: not installed; run eventually sde install"),
        }
    }
    Ok(())
}
async fn headless_trade(config: &Config, args: Vec<String>) -> Result<()> {
    use eventually_core::command::{Command as CoreCommand, CommandRegistry, TradingCommand};
    let source = format!("trade {}", args.join(" "));
    let mut registry = CommandRegistry::default();
    let CoreCommand::Trade(command) = registry.parse(&source)?.command else {
        unreachable!()
    };
    match command {
        TradingCommand::Overview | TradingCommand::Config => println!(
            "Trading defaults: budget {:.0} ISK · reserve {:.0} ISK · cargo {:.1} m³ · max {} jumps · tax {}% · broker {}%",
            config.trading.budget_isk,
            config.trading.capital_reserve_isk,
            config.trading.cargo_m3,
            config.trading.maximum_jumps,
            config.trading.sales_tax_percent,
            config.trading.broker_fee_percent
        ),
        TradingCommand::Scan { .. } | TradingCommand::Discover { .. } => println!(
            "A bounded scan requires selected origin/destination market data; use :trade scan in the TUI. No live prices were fabricated."
        ),
        _ => println!("This trading workflow is available in the interactive TUI."),
    }
    Ok(())
}
fn mining_profile(config: &Config) -> eventually_mining::VesselProfile {
    let x = &config.mining;
    eventually_mining::VesselProfile {
        name: "configured vessel".into(),
        ship_type_id: x.ship_type_id,
        modules: vec![eventually_mining::MiningModule {
            type_id: x.module_type_id,
            quantity: x.module_count,
        }],
        mining_hold: eventually_mining::CubicMetres(eventually_mining::decimal(x.hold_m3)),
        mining_skill: 0,
        mining_frigate_skill: 0,
        upgrade_type_id: x.upgrade_type_id,
        fleet_yield_bonus: eventually_mining::Percent(eventually_mining::decimal(
            x.fleet_yield_bonus_percent,
        )),
        manual_yield_m3_per_minute: x
            .manual_yield_m3_per_minute
            .map(|v| eventually_mining::CubicMetres(eventually_mining::decimal(v))),
        source: eventually_mining::ValueSource::Manual,
    }
}

fn sde_manager(config: &Config) -> Result<SdeManager> {
    SdeManager::new(
        url::Url::parse(&config.sde.base_url)?,
        Config::universe_database_path()?,
        &config.esi.user_agent,
    )
    .map_err(Into::into)
}
async fn headless_sde(config: &Config, action: SdeCommand) -> Result<()> {
    let manager = sde_manager(config)?;
    match action {
        SdeCommand::Status => match manager.installed().await? {
            Some(x) => println!(
                "installed {} · build {} · {} tables · {} bytes",
                x.release, x.build_number, x.table_count, x.database_size_bytes
            ),
            None => println!("not installed"),
        },
        SdeCommand::Check => {
            let remote = manager.discover().await?;
            let installed = manager.installed().await?;
            println!(
                "available {} · installed {}",
                remote.release,
                installed
                    .map(|x| x.release)
                    .unwrap_or_else(|| "none".into())
            );
        }
        SdeCommand::Install | SdeCommand::Update => {
            let info = manager
                .install(tokio_util::sync::CancellationToken::new(), |p| {
                    eprintln!("{p:?}")
                })
                .await?;
            println!("installed {} · build {}", info.release, info.build_number);
        }
    }
    Ok(())
}
async fn headless_static(name: String, kind: Option<EntityKind>) -> Result<()> {
    let db = UniverseDb::open(Config::universe_database_path()?).await?;
    let found = db
        .search(&name, 20)
        .await?
        .into_iter()
        .find(|x| kind.is_none_or(|k| x.kind == k))
        .with_context(|| format!("'{name}' not found in installed SDE"))?;
    if matches!(
        found.kind,
        EntityKind::Item | EntityKind::Ship | EntityKind::Skill
    ) {
        let item = db.item(found.id).await?.context("item record missing")?;
        println!(
            "{} ({}) · {} · volume {:?} m³",
            item.name,
            item.id,
            item.group_name.unwrap_or_else(|| "unknown group".into()),
            item.volume
        );
    } else {
        println!("{} ({}) · {:?}", found.name, found.id, found.kind);
    }
    Ok(())
}
async fn headless_industry(args: Vec<String>) -> Result<()> {
    let query = args
        .iter()
        .skip_while(|x| matches!(x.as_str(), "blueprint" | "plan" | "materials"))
        .take_while(|x| x.as_str() != "--runs")
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    anyhow::ensure!(
        !query.is_empty(),
        "usage: eventually industry blueprint <name> [--runs N]"
    );
    let runs = args
        .windows(2)
        .find(|x| x[0] == "--runs")
        .and_then(|x| x[1].parse::<u32>().ok())
        .unwrap_or(1);
    let db = UniverseDb::open(Config::universe_database_path()?).await?;
    let found = db.search_blueprints(&query, 10).await?;
    let first = found
        .first()
        .context("blueprint not found in installed SDE")?;
    let rows = db.blueprint_materials(first.id).await?;
    let seed = rows
        .first()
        .context("blueprint has no ordinary manufacturing recipe")?;
    let recipe = eventually_industry::Recipe {
        blueprint_type_id: seed.blueprint_type_id,
        product_type_id: seed.product_type_id,
        product_quantity: seed.product_quantity.try_into()?,
        base_time_seconds: seed.time_seconds.try_into()?,
        materials: rows
            .iter()
            .map(|x| {
                Ok(eventually_industry::Material {
                    type_id: x.material_type_id,
                    quantity: x.material_quantity.try_into()?,
                })
            })
            .collect::<Result<Vec<_>>>()?,
    };
    println!(
        "{} · product {} x{} · {} runs",
        first.name, recipe.product_type_id, recipe.product_quantity, runs
    );
    for m in
        eventually_industry::requirements(&recipe, runs, eventually_industry::Modifiers::default())?
    {
        println!("{} x{}", m.type_id, m.required_quantity);
    }
    println!(
        "base production time: {} seconds",
        eventually_industry::production_time_seconds(
            &recipe,
            runs,
            eventually_industry::Modifiers::default()
        )?
    );
    eprintln!(
        "Neutral ME/TE/facility modifiers; ordinary manufacturing only. Owned materials retain opportunity cost."
    );
    Ok(())
}
async fn headless_mine(config: &Config, args: Vec<String>) -> Result<()> {
    use eventually_core::{Command as CoreCommand, CommandRegistry};
    use eventually_mining::*;
    let source = format!("mine {}", args.join(" "));
    let command = CommandRegistry::default().parse(&source)?.command;
    let CoreCommand::Mine(command) = command else {
        unreachable!()
    };
    let profile = VesselProfile {
        name: "Venture baseline".into(),
        ship_type_id: VENTURE_TYPE_ID,
        modules: vec![MiningModule {
            type_id: MINER_I_TYPE_ID,
            quantity: 2,
        }],
        mining_hold: CubicMetres(decimal(4000.0)),
        mining_skill: 0,
        mining_frigate_skill: 0,
        upgrade_type_id: None,
        fleet_yield_bonus: Percent::ZERO,
        manual_yield_m3_per_minute: None,
        source: ValueSource::Estimated,
    };
    match command {
        eventually_core::command::MiningCommand::Profile => {
            let y = venture_yield(&profile)?;
            println!(
                "Venture baseline: {} m³/cycle · {} m³/min · {} m³/hour · hold fills in {}s",
                y.per_cycle.0, y.per_minute.0, y.per_hour.0, y.fill_time.0
            )
        }
        eventually_core::command::MiningCommand::Ores => {
            let db = UniverseDb::open(Config::universe_database_path()?).await?;
            let prices = make_esi(config).await?.market_prices(false).await?;
            let mut rows = Vec::new();
            for record in db.ores().await? {
                if let (Some(volume), Some(price)) = (
                    record.item.volume,
                    prices
                        .data
                        .iter()
                        .find(|x| x.type_id == record.item.id)
                        .and_then(|x| x.average_price.or(x.adjusted_price)),
                ) {
                    if volume > 0.0 {
                        rows.push((price / volume, record.item.name, price, volume))
                    }
                }
            }
            rows.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (row, name, price, volume) in rows.into_iter().take(30) {
                println!("{name:<24} {row:>12.2} ISK/m³ · reference {price:.2} · {volume} m³")
            }
            eprintln!("Reference valuation only; not an executable regional order.")
        }
        eventually_core::command::MiningCommand::Plan {
            duration_minutes, ..
        } => {
            let y = venture_yield(&profile)?;
            println!(
                "{} minute baseline: up to {} m³ before travel/unloading assumptions; use the TUI with :mine ores for market-valued planning",
                duration_minutes,
                y.per_minute.0 * rust_decimal::Decimal::from(duration_minutes)
            )
        }
        other => anyhow::bail!(
            "headless mining subcommand {other:?} is available in the interactive workspace"
        ),
    };
    Ok(())
}

fn auth_scopes(waypoint_enabled: bool, industry_enabled: bool) -> Vec<String> {
    let mut scopes = vec![
        "esi-location.read_location.v1",
        "esi-location.read_ship_type.v1",
        "esi-location.read_online.v1",
        "esi-skills.read_skills.v1",
        "esi-skills.read_skillqueue.v1",
        "esi-wallet.read_character_wallet.v1",
        "esi-assets.read_assets.v1",
        "esi-industry.read_character_mining.v1",
        "esi-markets.read_character_orders.v1",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    if waypoint_enabled {
        scopes.push("esi-ui.write_waypoint.v1".into());
    }
    if industry_enabled {
        scopes.extend([
            "esi-characters.read_blueprints.v1".into(),
            "esi-industry.read_character_jobs.v1".into(),
        ]);
    }
    scopes
}

async fn make_esi(config: &Config) -> Result<EsiClient> {
    let storage = Storage::open(&Config::database_path()?)
        .await
        .context("open ESI cache")?;
    let settings = &config.esi;
    EsiClient::new(
        EsiConfig {
            base_url: settings.base_url.clone(),
            sde_base_url: settings.sde_base_url.clone(),
            compatibility_date: settings.compatibility_date.clone(),
            user_agent: settings.user_agent.clone(),
            connect_timeout: std::time::Duration::from_secs(settings.connect_timeout_seconds),
            request_timeout: std::time::Duration::from_secs(settings.request_timeout_seconds),
            max_concurrency: settings.max_concurrency,
            max_retries: settings.max_retries,
            ..EsiConfig::default()
        },
        storage,
    )
    .context("configure ESI")
}

async fn headless_esi(config: &Config, demo: bool, command: Command) -> Result<()> {
    if demo {
        anyhow::bail!("public ESI commands are disabled in offline demo mode");
    }
    let client = make_esi(config).await?;
    match command {
        Command::Status => {
            let value = client.status(false).await?;
            println!(
                "Tranquility: {} players · version {} · {:?}",
                value.data.players, value.data.server_version, value.source
            );
        }
        Command::System { name } => {
            let ids = client.resolve_ids(std::slice::from_ref(&name)).await?;
            let found = ids
                .data
                .systems
                .first()
                .with_context(|| format!("system '{name}' not found"))?;
            let value = client.system(found.id, false).await?;
            println!(
                "{} ({}) · security {:.2} · constellation {} · {:?}",
                found.name,
                found.id,
                value.data.security_status,
                value.data.constellation_id,
                value.source
            );
        }
        Command::Route {
            origin,
            destination,
        } => {
            let names = vec![origin.clone(), destination.clone()];
            let ids = client.resolve_ids(&names).await?;
            let find = |name: &str| {
                ids.data
                    .systems
                    .iter()
                    .find(|x| x.name.eq_ignore_ascii_case(name))
                    .map(|x| x.id)
            };
            let request = RouteRequest {
                origin: find(&origin).with_context(|| format!("system '{origin}' not found"))?,
                destination: find(&destination)
                    .with_context(|| format!("system '{destination}' not found"))?,
                preference: RoutePreference::Shorter,
                security_penalty: 50,
            };
            let route = client.route(&request).await?;
            println!(
                "{} jumps: {}",
                route.data.len().saturating_sub(1),
                route
                    .data
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" -> ")
            );
        }
        Command::Ask { .. }
        | Command::Research { .. }
        | Command::Sde { .. }
        | Command::Item { .. }
        | Command::Ship { .. }
        | Command::Skill { .. }
        | Command::Agent { .. }
        | Command::History { .. }
        | Command::Fit { .. } => unreachable!(),
        Command::Industry { .. } => unreachable!(),
        Command::Plan { .. } => unreachable!(),
        Command::Mine { .. } => unreachable!(),
        Command::Trade { .. } => unreachable!(),
        Command::Doctor { .. } | Command::Mcp { .. } => unreachable!(),
    }
    Ok(())
}
async fn headless_history(_config: &Config, args: Vec<String>) -> Result<()> {
    let store = FileCredentialStore::new(Config::credentials_dir()?).await?;
    let character = store
        .active()
        .await?
        .context("history requires an active character")?;
    let storage = Storage::open(&Config::database_path()?).await?;
    let days = args
        .windows(2)
        .find(|x| x[0] == "--period")
        .and_then(|x| x[1].trim_end_matches('d').parse::<i64>().ok())
        .unwrap_or(30)
        .clamp(1, 3650);
    let since = eventually_storage::unix_now() - days * 86_400;
    let scope = args.first().map(String::as_str).unwrap_or("summary");
    match scope {
        "wallet" => println!(
            "{}",
            serde_json::to_string_pretty(
                &storage
                    .observations(
                        Some(character),
                        Some(eventually_history::ObservationKind::WalletBalance),
                        since,
                        500
                    )
                    .await?
            )?
        ),
        "mining" => println!(
            "{}",
            serde_json::to_string_pretty(
                &storage
                    .observations(
                        Some(character),
                        Some(eventually_history::ObservationKind::MiningLedger),
                        since,
                        500
                    )
                    .await?
            )?
        ),
        "skills" => println!(
            "{}",
            serde_json::to_string_pretty(
                &storage
                    .observations(
                        Some(character),
                        Some(eventually_history::ObservationKind::TotalSkillPoints),
                        since,
                        500
                    )
                    .await?
            )?
        ),
        "sessions" => println!(
            "{}",
            serde_json::to_string_pretty(&storage.activity_sessions(character, 500).await?)?
        ),
        _ => println!(
            "{}",
            serde_json::to_string_pretty(
                &storage.career_events(Some(character), since, 500).await?
            )?
        ),
    }
    Ok(())
}
async fn headless_plan(config: &Config, args: Vec<String>) -> Result<()> {
    use eventually_planner::{
        ActivityCategory as A, PreferenceProfile as P, SecurityCategory as S,
    };
    use std::collections::BTreeSet;
    let value = |flag: &str| {
        args.windows(2)
            .find(|x| x[0] == flag)
            .map(|x| x[1].as_str())
    };
    let duration = value("--duration")
        .map(parse_duration)
        .transpose()?
        .unwrap_or(u64::from(config.planning.default_duration_minutes) * 60);
    let profile = match value("--priority")
        .unwrap_or(&config.planning.preference_profile)
        .to_ascii_lowercase()
        .as_str()
    {
        "profit" => P::Profit,
        "progression" => P::Progression,
        "conservative" => P::Conservative,
        "casual" => P::Casual,
        "balanced" => P::Balanced,
        x => anyhow::bail!("unknown planning priority '{x}'"),
    };
    let budget = value("--budget")
        .map(parse_human_isk)
        .transpose()?
        .unwrap_or(config.trading.budget_isk);
    let request = eventually_planner::PlanningRequest {
        duration_seconds: duration,
        capital_isk: eventually_mining::decimal(budget),
        capital_reserve_isk: eventually_mining::decimal(config.planning.capital_reserve_isk),
        maximum_expenditure_isk: eventually_mining::decimal(budget),
        cargo_m3: eventually_mining::decimal(config.trading.cargo_m3),
        mining_hold_m3: eventually_mining::decimal(config.mining.hold_m3),
        character_location: None,
        planning_origin: None,
        maximum_jumps: config.planning.maximum_jumps,
        allowed_security: BTreeSet::from([S::High]),
        avoided_systems: BTreeSet::new(),
        avoided_regions: BTreeSet::new(),
        return_system: None,
        allowed_activities: BTreeSet::from([
            A::Mining,
            A::Trading,
            A::Mission,
            A::Exploration,
            A::Progression,
        ]),
        preference_profile: profile,
        weights: eventually_planner::Weights::profile(profile),
    };
    let mut mining = eventually_planner::candidate(
        "mining:configured",
        A::Mining,
        "Configured mining session",
        duration,
        None,
    );
    mining.required.mining_hold_m3 = eventually_mining::decimal(config.mining.hold_m3);
    mining.required.resource_availability_confirmed = None;
    mining.quality.completeness_percent = 60;
    mining
        .unsupported
        .push("income needs a selected ore, executable quote, and supported yield profile".into());
    let mut explore = eventually_planner::candidate(
        "exploration:nearby",
        A::Exploration,
        "Nearby-system exploration",
        duration,
        None,
    );
    explore.required.resource_availability_confirmed = None;
    explore.quality.completeness_percent = 50;
    explore
        .unsupported
        .push("no live signatures, site contents, or expected loot income".into());
    let mut progression = eventually_planner::candidate(
        "progression:review",
        A::Progression,
        "Review active goals and prerequisites",
        900,
        None,
    );
    progression.progression = Some(rust_decimal::Decimal::ONE);
    progression
        .assumptions
        .push("passive training consumes no active session time".into());
    let result = eventually_planner::plan(
        request,
        vec![mining, explore, progression],
        config.planning.candidate_limit.min(10),
    )?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
fn parse_duration(value: &str) -> Result<u64> {
    let (n, m) = value.split_at(value.len().saturating_sub(1));
    let n: u64 = n
        .parse()
        .context("duration must be like 30m, 2h, or 900s")?;
    match m {
        "s" => Ok(n),
        "m" => Ok(n * 60),
        "h" => Ok(n * 3600),
        _ => anyhow::bail!("duration must be like 30m, 2h, or 900s"),
    }
}
fn parse_human_isk(value: &str) -> Result<f64> {
    let lower = value.to_ascii_lowercase();
    let (n, m) = if lower.ends_with('m') {
        (&lower[..lower.len() - 1], 1_000_000.0)
    } else if lower.ends_with('k') {
        (&lower[..lower.len() - 1], 1_000.0)
    } else {
        (lower.as_str(), 1.0)
    };
    Ok(n.parse::<f64>()
        .context("budget must be a number, optionally suffixed k or m")?
        * m)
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
            "characters" | "character" => Action::Navigate(Page::Characters),
            "history" | "log" => Action::Navigate(Page::History),
            "operations" | "plan" => Action::Navigate(Page::Operations),
            "industry" => Action::Navigate(Page::Industry),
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
            mcp_executable: config.mcp.enabled.then(|| {
                config
                    .mcp
                    .executable
                    .clone()
                    .or_else(|| std::env::current_exe().ok())
                    .unwrap_or_else(|| "eventually".into())
            }),
            persist_sessions: config.ai.resume_sessions,
        })),
    }
}

async fn headless(backend: Arc<dyn AiBackend>, prompt: String, policy: PromptPolicy) -> Result<()> {
    let (tx, mut rx) = mpsc::channel(128);
    let (_cancel_tx, cancel_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        backend
            .run(
                AiRequest {
                    prompt,
                    policy,
                    resume_thread: None,
                },
                tx,
                cancel_rx,
            )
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

fn configured_capabilities(config: &Config) -> Result<BTreeSet<Capability>> {
    let mut capabilities = BTreeSet::from([Capability::PublicUniverse, Capability::LocalAnalytics]);
    for name in &config.mcp.private_capabilities {
        let capability = match name.as_str() {
            "private-skills" => Capability::PrivateSkills,
            "private-wallet" => Capability::PrivateWallet,
            "private-mining" => Capability::PrivateMining,
            "private-missions" => Capability::PrivateMissions,
            "private-goals" => Capability::PrivateGoals,
            "private-history" => Capability::PrivateHistory,
            "private-fittings" => Capability::PrivateFittings,
            other => anyhow::bail!("unknown MCP capability '{other}'"),
        };
        capabilities.insert(capability);
    }
    Ok(capabilities)
}

async fn headless_fit(args: Vec<String>) -> Result<()> {
    use eventually_fitting::{ResolvedType, Slot};
    use std::collections::BTreeMap;
    let action = args.first().map(String::as_str).unwrap_or("help");
    let path = args
        .get(1)
        .context("fit import/export/validate/simulate requires an EFT file")?;
    let text = tokio::fs::read_to_string(path)
        .await
        .context("read EFT fitting")?;
    let db = UniverseDb::open(Config::universe_database_path()?)
        .await
        .context("open installed SDE; run eventually sde install")?;
    let mut names = Vec::new();
    if let Some(header) = text.lines().next() {
        if let Some(inner) = header.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            if let Some((ship, _)) = inner.split_once(',') {
                names.push(ship.trim().to_owned());
            }
        }
    }
    for line in text.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        for part in line.split(',') {
            let name = part
                .trim()
                .rsplit_once(" x")
                .filter(|(_, q)| q.parse::<u32>().is_ok())
                .map_or(part.trim(), |(n, _)| n.trim());
            names.push(name.to_owned());
        }
    }
    names.sort();
    names.dedup();
    let mut resolved = BTreeMap::new();
    for name in names {
        let hit = db
            .search(&name, 8)
            .await?
            .into_iter()
            .find(|x| x.name.eq_ignore_ascii_case(&name))
            .with_context(|| format!("unknown EFT item '{name}'"))?;
        let item = db
            .item(hit.id)
            .await?
            .with_context(|| format!("missing SDE type {}", hit.id))?;
        let group = item.group_name.unwrap_or_default().to_ascii_lowercase();
        let slot = if hit.kind == EntityKind::Ship {
            Slot::Cargo
        } else if group.contains("drone") {
            Slot::Drone
        } else if group.contains("rig") {
            Slot::Rig
        } else if group.contains("subsystem") {
            Slot::Subsystem
        } else if group.contains("low") || group.contains("upgrade") {
            Slot::Low
        } else if group.contains("shield")
            || group.contains("propulsion")
            || group.contains("scanner")
        {
            Slot::Mid
        } else {
            Slot::High
        };
        resolved.insert(
            name.to_ascii_lowercase(),
            ResolvedType {
                type_id: i32::try_from(hit.id).context("type ID out of range")?,
                slot,
            },
        );
    }
    let fit = eventually_fitting::parse_eft(&text, |name| {
        resolved.get(&name.to_ascii_lowercase()).cloned()
    })?;
    match action {
        "import" | "export" => print!("{}", eventually_fitting::export_eft(&fit)),
        "validate" => println!(
            "parsed {} on {} with {} entries; structural validation requires resolved SDE Dogma metadata",
            fit.name,
            fit.ship_name,
            fit.items.len()
        ),
        "simulate" => println!(
            "{}: native baseline available after structural SDE metadata resolution; full Dogma simulation is unsupported",
            fit.name
        ),
        _ => anyhow::bail!("fit expects import, export, validate, or simulate"),
    };
    Ok(())
}

async fn headless_mcp(config: &Config, action: McpCommand) -> Result<()> {
    let universe = UniverseDb::open(Config::universe_database_path()?)
        .await
        .ok();
    let storage = Some(Storage::open(&Config::database_path()?).await?);
    let capabilities = configured_capabilities(config)?;
    let character_id = if capabilities.iter().any(Capability::is_private) {
        let store = FileCredentialStore::new(Config::credentials_dir()?).await?;
        store.active().await?
    } else {
        None
    };
    let server = ToolServer::new(
        universe,
        storage,
        ServerConfig {
            capabilities,
            limits: Limits {
                max_calls: config.mcp.max_tool_calls,
                max_concurrent: config.mcp.max_concurrent_tools,
                max_result_bytes: config.mcp.max_result_bytes,
                max_search_results: config.mcp.max_search_results,
                timeout: std::time::Duration::from_secs(config.mcp.tool_timeout_seconds),
            },
            character_id,
        },
    );
    match action {
        McpCommand::Serve => eventually_mcp::serve_stdio(server)
            .await
            .context("MCP server"),
        McpCommand::Tools => {
            for tool in server.tool_names() {
                println!("{tool}");
            }
            Ok(())
        }
    }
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
