use crate::Page;
use std::collections::VecDeque;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiPolicy {
    Ask,
    Research,
    Chat,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help(Option<String>),
    Navigate(Page),
    AiPrompt { policy: AiPolicy, prompt: String },
    AiCancel,
    AiUsage,
    AiNew,
    AiSessions,
    AiResume(String),
    AiRename(String),
    AiArchive,
    AiDelete(String),
    AiTools,
    AiPermissions,
    AiStatus,
    McpStatus,
    SetTheme(String),
    Status,
    System(Option<String>),
    Intel(Option<String>),
    Market(Option<String>),
    MarketIntel(Vec<String>),
    Acquisition(Vec<String>),
    Region(String),
    Route(Vec<String>),
    Refresh(Option<String>),
    CacheStatus,
    CacheClear { confirmed: bool },
    EsiStatus,
    Login,
    Logout { confirmed: bool },
    Characters,
    Character(Option<String>),
    AuthStatus,
    AuthScopes,
    AuthRenew,
    SdeStatus,
    SdeCheck,
    SdeInstall,
    SdeUpdate,
    SdeCancel,
    Item(String),
    Ship(String),
    Skill(String),
    Agent(String),
    Mission(MissionCommand),
    Career(Option<String>),
    SkillPlan(SkillPlanCommand),
    Goal(GoalCommand),
    Mine(MiningCommand),
    Trade(TradingCommand),
    Nearby { jumps: u16, highsec: bool },
    Waypoint(WaypointCommand),
    Bookmark(BookmarkCommand),
    Doctor(Option<String>),
    Log(Vec<String>),
    History(Vec<String>),
    Session(Vec<String>),
    Stats(Vec<String>),
    Plan(Vec<String>),
    Fit(Vec<String>),
    Industry(Vec<String>),
    Quit,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissionCommand {
    Open,
    New,
    Add(String),
    Import(String),
    Edit,
    Research(String),
    Active,
    Archive,
    ObjectiveAdd(String),
    ObjectiveDone(usize),
    Complete,
    Delete { confirmed: bool },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillPlanCommand {
    Plan(String),
    Requirements(String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalCommand {
    Open,
    Add(String),
    Inspect,
    Complete,
    Remove { confirmed: bool },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaypointCommand {
    Enable,
    Set {
        destination: String,
        append: bool,
        confirmed: bool,
    },
    Status,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarkCommand {
    Add(String),
    Remove(String),
    List,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TradingCommand {
    Overview,
    Scan {
        budget: Option<u64>,
        cargo: Option<u64>,
        jumps: Option<u16>,
        highsec: bool,
    },
    Discover {
        budget: Option<u64>,
        cargo: Option<u64>,
        jumps: Option<u16>,
        highsec: bool,
        region: Option<String>,
        group: Option<String>,
    },
    Station,
    Basket,
    Inspect,
    History(String),
    Orders,
    Watch,
    WatchAdd(String),
    WatchRemove(String),
    Refresh,
    Cancel,
    Config,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MiningCommand {
    Overview,
    Ores,
    Ore(String),
    Profile,
    Plan {
        duration_minutes: u64,
        ore: Option<String>,
    },
    Compare(String, String),
    Refine(String),
    Upgrades,
    Ledger,
    Locations {
        jumps: u16,
    },
    SessionStart,
    SessionStop,
    SessionStatus,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    pub command: Command,
    pub source: String,
}
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CommandError {
    #[error("empty command")]
    Empty,
    #[error("unknown command: {0}")]
    Unknown(String),
    #[error("{0}")]
    Invalid(String),
    #[error("unterminated quote")]
    UnterminatedQuote,
}
#[derive(Default)]
pub struct CommandRegistry {
    history: VecDeque<String>,
}
impl CommandRegistry {
    pub fn parse(&mut self, source: &str) -> Result<ParsedCommand, CommandError> {
        let source = source.trim_start_matches(':');
        let args = tokenize(source)?;
        let Some(name) = args.first() else {
            return Err(CommandError::Empty);
        };
        let rest = || args.get(1..).unwrap_or_default().join(" ");
        let command = match name.as_str() {
            "help" => Command::Help(args.get(1).cloned()),
            "dashboard" => Command::Navigate(Page::Dashboard),
            "market" => {
                if matches!(
                    args.get(1).map(String::as_str),
                    Some("coverage" | "regions" | "region" | "refresh" | "quote" | "compare")
                ) {
                    Command::MarketIntel(args[1..].to_vec())
                } else if args.len() > 1 {
                    Command::Market(Some(rest()))
                } else {
                    Command::Navigate(Page::Market)
                }
            }
            "acquire" => Command::Acquisition(args.get(1..).unwrap_or_default().to_vec()),
            "mining" => Command::Navigate(Page::Mining),
            "industry" => {
                if args.len() > 1 {
                    Command::Industry(args[1..].to_vec())
                } else {
                    Command::Navigate(Page::Industry)
                }
            }
            "intel" => {
                if args.len() > 1 {
                    Command::Intel(Some(rest()))
                } else {
                    Command::Navigate(Page::Intelligence)
                }
            }
            "route" => {
                if args.len() > 1 {
                    Command::Route(args[1..].to_vec())
                } else {
                    Command::Navigate(Page::Navigation)
                }
            }
            "nearby" => {
                let jumps = args
                    .windows(2)
                    .find(|x| x[0] == "--jumps")
                    .and_then(|x| x[1].parse().ok())
                    .unwrap_or(5);
                Command::Nearby {
                    jumps,
                    highsec: args.iter().any(|x| x == "--highsec"),
                }
            }
            "waypoint" => match args.get(1).map(String::as_str) {
                Some("enable") => Command::Waypoint(WaypointCommand::Enable),
                Some("status") => Command::Waypoint(WaypointCommand::Status),
                Some(mode @ ("set" | "append")) => {
                    let confirmed = args.last().is_some_and(|x| x == "confirm");
                    let end = args.len() - usize::from(confirmed);
                    if end <= 2 {
                        return Err(CommandError::Invalid(
                            "waypoint set/append requires a destination".into(),
                        ));
                    }
                    Command::Waypoint(WaypointCommand::Set {
                        destination: args[2..end].join(" "),
                        append: mode == "append",
                        confirmed,
                    })
                }
                _ => {
                    return Err(CommandError::Invalid(
                        "waypoint expects enable, set, append, or status".into(),
                    ));
                }
            },
            "bookmark" => match args.get(1).map(String::as_str) {
                Some("add") if args.len() > 2 => {
                    Command::Bookmark(BookmarkCommand::Add(args[2..].join(" ")))
                }
                Some("remove") if args.len() > 2 => {
                    Command::Bookmark(BookmarkCommand::Remove(args[2..].join(" ")))
                }
                Some("list") => Command::Bookmark(BookmarkCommand::List),
                _ => {
                    return Err(CommandError::Invalid(
                        "bookmark expects add <system>, remove <system>, or list".into(),
                    ));
                }
            },
            "doctor" => {
                let scope = args.get(1).cloned();
                if scope
                    .as_deref()
                    .is_some_and(|x| !matches!(x, "auth" | "esi" | "sde" | "ai" | "mcp"))
                {
                    return Err(CommandError::Invalid(
                        "doctor expects auth, esi, sde, ai, or mcp".into(),
                    ));
                }
                Command::Doctor(scope)
            }
            "log" => {
                if args.len() == 1 {
                    Command::Navigate(Page::History)
                } else {
                    Command::Log(args[1..].to_vec())
                }
            }
            "history" => {
                if args.len() == 1 {
                    Command::Navigate(Page::History)
                } else {
                    Command::History(args[1..].to_vec())
                }
            }
            "session" => Command::Session(args.get(1..).unwrap_or_default().to_vec()),
            "stats" => Command::Stats(args.get(1..).unwrap_or_default().to_vec()),
            "plan" => {
                if args.len() == 1 {
                    Command::Navigate(Page::Operations)
                } else {
                    Command::Plan(args[1..].to_vec())
                }
            }
            "fit" => {
                if args.len() == 1 {
                    Command::Navigate(Page::Fittings)
                } else {
                    Command::Fit(args[1..].to_vec())
                }
            }
            "skills" => Command::Navigate(Page::Skills),
            "wallet" => Command::Navigate(Page::Wallet),
            "missions" => Command::Navigate(Page::Missions),
            "mission" => Command::Mission(parse_mission(&args[1..])?),
            "career" => Command::Career(args.get(1).map(|_| rest())),
            "goal" => Command::Goal(parse_goal(&args[1..])?),
            "ask" | "research" | "chat" => {
                let prompt = rest();
                if prompt.is_empty() {
                    return Err(CommandError::Invalid(format!("{name} requires a prompt")));
                }
                Command::AiPrompt {
                    policy: match name.as_str() {
                        "ask" => AiPolicy::Ask,
                        "research" => AiPolicy::Research,
                        _ => AiPolicy::Chat,
                    },
                    prompt,
                }
            }
            "ai" => match args.get(1).map(String::as_str) {
                Some("cancel") => Command::AiCancel,
                Some("usage") => Command::AiUsage,
                Some("new") => Command::AiNew,
                Some("sessions") => Command::AiSessions,
                Some("resume") if args.len() > 2 => Command::AiResume(args[2..].join(" ")),
                Some("rename") if args.len() > 2 => Command::AiRename(args[2..].join(" ")),
                Some("archive") => Command::AiArchive,
                Some("delete") if args.len() > 2 => Command::AiDelete(args[2..].join(" ")),
                Some("tools") => Command::AiTools,
                Some("permissions") => Command::AiPermissions,
                Some("status") => Command::AiStatus,
                _ => {
                    return Err(CommandError::Invalid(
                        "ai expects new, sessions, resume, rename, archive, delete, cancel, usage, tools, permissions, or status".into(),
                    ));
                }
            },
            "mcp" if args.get(1).map(String::as_str) == Some("status") => Command::McpStatus,
            "set" if args.get(1).map(String::as_str) == Some("theme") => args
                .get(2)
                .map(|x| Command::SetTheme(x.clone()))
                .ok_or_else(|| CommandError::Invalid("set theme requires a name".into()))?,
            "status" => Command::Status,
            "system" => Command::System(args.get(1).map(|_| rest())),
            "region" => Command::Region(
                args.get(1)
                    .map(|_| rest())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| CommandError::Invalid("region requires a name".into()))?,
            ),
            "refresh" => Command::Refresh(args.get(1).cloned()),
            "cache" => match args.get(1).map(String::as_str) {
                Some("status") => Command::CacheStatus,
                Some("clear") => Command::CacheClear {
                    confirmed: args.get(2).is_some_and(|x| x == "confirm"),
                },
                _ => {
                    return Err(CommandError::Invalid(
                        "cache expects status or clear [confirm]".into(),
                    ));
                }
            },
            "esi" if args.get(1).map(String::as_str) == Some("status") => Command::EsiStatus,
            "login" => Command::Login,
            "logout" => Command::Logout {
                confirmed: args.get(1).is_some_and(|x| x == "confirm"),
            },
            "characters" => Command::Characters,
            "character" => Command::Character(args.get(1).map(|_| rest())),
            "auth" => match args.get(1).map(String::as_str) {
                Some("status") => Command::AuthStatus,
                Some("scopes") => Command::AuthScopes,
                Some("renew") => Command::AuthRenew,
                _ => {
                    return Err(CommandError::Invalid(
                        "auth expects status, scopes, or renew".into(),
                    ));
                }
            },
            "sde" => match args.get(1).map(String::as_str) {
                Some("status") => Command::SdeStatus,
                Some("check") => Command::SdeCheck,
                Some("install") => Command::SdeInstall,
                Some("update") => Command::SdeUpdate,
                Some("cancel") => Command::SdeCancel,
                _ => {
                    return Err(CommandError::Invalid(
                        "sde expects status, check, install, update, or cancel".into(),
                    ));
                }
            },
            "skill"
                if matches!(
                    args.get(1).map(String::as_str),
                    Some("plan" | "requirements")
                ) =>
            {
                let target = args.get(2..).unwrap_or_default().join(" ");
                if target.is_empty() {
                    return Err(CommandError::Invalid(
                        "skill plan/requirements requires a target".into(),
                    ));
                }
                Command::SkillPlan(if args[1] == "plan" {
                    SkillPlanCommand::Plan(target)
                } else {
                    SkillPlanCommand::Requirements(target)
                })
            }
            "item" | "ship" | "skill" | "agent" => {
                let value = rest();
                if value.is_empty() {
                    return Err(CommandError::Invalid(format!("{name} requires a name")));
                }
                match name.as_str() {
                    "item" => Command::Item(value),
                    "ship" => Command::Ship(value),
                    "skill" => Command::Skill(value),
                    _ => Command::Agent(value),
                }
            }
            "mine" => Command::Mine(parse_mine(&args[1..])?),
            "trade" => Command::Trade(parse_trade(&args[1..])?),
            "q" | "quit" => Command::Quit,
            _ => return Err(CommandError::Unknown(name.clone())),
        };
        if self.history.len() == 100 {
            self.history.pop_front();
        }
        self.history.push_back(source.to_owned());
        Ok(ParsedCommand {
            command,
            source: source.to_owned(),
        })
    }
    #[must_use]
    pub fn complete(&self, input: &str) -> Vec<String> {
        const NAMES: &[&str] = &[
            "help",
            "dashboard",
            "market",
            "mining",
            "intel",
            "route",
            "route compare",
            "nearby --jumps",
            "waypoint enable",
            "waypoint status",
            "waypoint set",
            "waypoint append",
            "bookmark add",
            "bookmark remove",
            "bookmark list",
            "fit",
            "skills",
            "wallet",
            "missions",
            "mission",
            "mission new",
            "mission add",
            "mission import",
            "mission objective add",
            "mission objective done",
            "mission complete",
            "mission archive",
            "agent nearby --jumps",
            "career",
            "skill plan",
            "skill requirements",
            "goal",
            "goal add",
            "goal inspect",
            "goal complete",
            "goal remove",
            "plan",
            "plan --duration",
            "plan compare",
            "plan inspect",
            "plan rejected",
            "plan assumptions",
            "plan save",
            "plan list",
            "plan load",
            "plan recalculate",
            "plan archive",
            "plan cancel",
            "ask",
            "research",
            "chat",
            "ai cancel",
            "ai usage",
            "ai new",
            "ai status",
            "set theme",
            "q",
            "status",
            "system",
            "system info",
            "region",
            "refresh",
            "refresh status",
            "refresh intel",
            "refresh market",
            "cache status",
            "cache clear",
            "esi status",
            "login",
            "logout",
            "characters",
            "character",
            "character info",
            "auth status",
            "auth scopes",
            "auth renew",
            "sde status",
            "sde check",
            "sde install",
            "sde update",
            "sde cancel",
            "item",
            "ship",
            "skill",
            "agent",
            "mine",
            "mine ores",
            "mine ore",
            "mine profile",
            "mine plan --duration",
            "mine compare",
            "mine refine",
            "mine upgrades",
            "mine ledger",
            "mine locations --jumps",
            "mine session",
            "trade",
            "trade scan",
            "trade scan --budget",
            "trade scan --cargo",
            "trade station",
            "trade basket",
            "trade inspect",
            "trade history",
            "trade orders",
            "trade watch",
            "trade watch add",
            "trade watch remove",
            "trade refresh",
            "industry",
            "industry blueprints",
            "industry jobs",
            "industry blueprint",
            "industry plan",
            "industry materials",
            "industry costs",
            "industry compare",
            "industry make-buy",
            "industry scan",
            "industry shopping",
            "industry schedule",
            "industry save",
            "industry load",
            "industry sync",
            "industry cancel",
            "doctor",
            "doctor auth",
            "doctor esi",
            "doctor sde",
            "doctor ai",
        ];
        let s = input.trim_start_matches(':');
        NAMES
            .iter()
            .filter(|x| x.starts_with(s))
            .map(|x| format!(":{x}"))
            .collect()
    }
    pub fn history(&self) -> impl Iterator<Item = &str> {
        self.history.iter().map(String::as_str)
    }
}

fn parse_mission(args: &[String]) -> Result<MissionCommand, CommandError> {
    Ok(match args.first().map(String::as_str){
        None=>MissionCommand::Open, Some("new")=>MissionCommand::New,
        Some("add") if args.len()>1=>MissionCommand::Add(args[1..].join(" ")),
        Some("import") if args.len()==2=>MissionCommand::Import(args[1].clone()),
        Some("edit")=>MissionCommand::Edit,
        Some("research") if args.len()>1=>MissionCommand::Research(args[1..].join(" ")),
        Some("active")=>MissionCommand::Active, Some("archive")=>MissionCommand::Archive,
        Some("complete")=>MissionCommand::Complete,
        Some("delete")=>MissionCommand::Delete{confirmed:args.get(1).is_some_and(|x|x=="confirm")},
        Some("objective") if args.get(1).map(String::as_str)==Some("add") && args.len()>2=>MissionCommand::ObjectiveAdd(args[2..].join(" ")),
        Some("objective") if args.get(1).map(String::as_str)==Some("done")=>MissionCommand::ObjectiveDone(args.get(2).and_then(|x|x.parse().ok()).ok_or_else(||CommandError::Invalid("mission objective done requires a number".into()))?),
        _=>return Err(CommandError::Invalid("mission expects new, add, import, edit, research, active, archive, objective add/done, complete, or delete confirm".into()))})
}
fn parse_goal(args: &[String]) -> Result<GoalCommand, CommandError> {
    Ok(match args.first().map(String::as_str) {
        None => GoalCommand::Open,
        Some("add") if args.len() > 1 => GoalCommand::Add(args[1..].join(" ")),
        Some("inspect") => GoalCommand::Inspect,
        Some("complete") => GoalCommand::Complete,
        Some("remove") => GoalCommand::Remove {
            confirmed: args.get(1).is_some_and(|x| x == "confirm"),
        },
        _ => {
            return Err(CommandError::Invalid(
                "goal expects add <title>, inspect, complete, or remove confirm".into(),
            ));
        }
    })
}
fn parse_amount(value: &str) -> Result<u64, CommandError> {
    let (number, multiplier) = match value.as_bytes().last().copied() {
        Some(b'k' | b'K') => (&value[..value.len() - 1], 1_000_f64),
        Some(b'm' | b'M') => (&value[..value.len() - 1], 1_000_000_f64),
        Some(b'b' | b'B') => (&value[..value.len() - 1], 1_000_000_000_f64),
        _ => (value, 1.0),
    };
    let parsed: f64 = number
        .parse()
        .map_err(|_| CommandError::Invalid(format!("invalid financial quantity '{value}'")))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(CommandError::Invalid(format!(
            "quantity '{value}' must be positive"
        )));
    }
    Ok((parsed * multiplier).round() as u64)
}
fn parse_trade(args: &[String]) -> Result<TradingCommand, CommandError> {
    let Some(action) = args.first().map(String::as_str) else {
        return Ok(TradingCommand::Overview);
    };
    let command = match action {
        "scan" => { let(mut budget,mut cargo,mut jumps,mut highsec)=(None,None,None,false); let mut i=1; while i<args.len(){match args[i].as_str(){"--budget"=>{i+=1;budget=Some(parse_amount(args.get(i).ok_or_else(||CommandError::Invalid("--budget requires a value".into()))?)?);},"--cargo"=>{i+=1;cargo=Some(parse_amount(args.get(i).ok_or_else(||CommandError::Invalid("--cargo requires a value".into()))?)?);},"--jumps"=>{i+=1;jumps=Some(args.get(i).ok_or_else(||CommandError::Invalid("--jumps requires a value".into()))?.parse().map_err(|_|CommandError::Invalid("invalid jump count".into()))?);},"--highsec"=>highsec=true,x=>return Err(CommandError::Invalid(format!("unknown trade scan option '{x}'")))} i+=1;} TradingCommand::Scan{budget,cargo,jumps,highsec} },
        "discover" => {let(mut budget,mut cargo,mut jumps,mut highsec,mut region,mut group)=(None,None,None,false,None,None);let mut i=1;while i<args.len(){match args[i].as_str(){"--budget"=>{i+=1;budget=Some(parse_amount(args.get(i).ok_or_else(||CommandError::Invalid("--budget requires a value".into()))?)?);},"--cargo"=>{i+=1;cargo=Some(parse_amount(args.get(i).ok_or_else(||CommandError::Invalid("--cargo requires a value".into()))?)?);},"--jumps"=>{i+=1;jumps=Some(args.get(i).ok_or_else(||CommandError::Invalid("--jumps requires a value".into()))?.parse().map_err(|_|CommandError::Invalid("invalid jump count".into()))?);},"--highsec"=>highsec=true,"--region"=>{i+=1;region=Some(args.get(i).ok_or_else(||CommandError::Invalid("--region requires a value".into()))?.clone())},"--group"=>{i+=1;group=Some(args.get(i).ok_or_else(||CommandError::Invalid("--group requires a value".into()))?.clone())},x=>return Err(CommandError::Invalid(format!("unknown trade discover option '{x}'")))}i+=1;}TradingCommand::Discover{budget,cargo,jumps,highsec,region,group}},
        "station"=>TradingCommand::Station,"basket"=>TradingCommand::Basket,"inspect"=>TradingCommand::Inspect,
        "history"=>TradingCommand::History(args.get(1..).unwrap_or_default().join(" ")).filter_history()?,
        "orders"=>TradingCommand::Orders,"watch"=>match args.get(1).map(String::as_str){None=>TradingCommand::Watch,Some("add")=>TradingCommand::WatchAdd(args.get(2..).unwrap_or_default().join(" ")),Some("remove")=>TradingCommand::WatchRemove(args.get(2..).unwrap_or_default().join(" ")), _=>return Err(CommandError::Invalid("trade watch expects add/remove <item>".into()))},
        "refresh"=>TradingCommand::Refresh,"cancel"=>TradingCommand::Cancel,"config"=>TradingCommand::Config,
        _=>return Err(CommandError::Invalid("trade expects scan, discover, station, basket, inspect, history, orders, watch, refresh, cancel, or config".into()))
    };
    command.filter_history()
}
impl TradingCommand {
    fn filter_history(self) -> Result<Self, CommandError> {
        match &self {
            Self::History(x) | Self::WatchAdd(x) | Self::WatchRemove(x) if x.is_empty() => {
                Err(CommandError::Invalid("trade item name is required".into()))
            }
            _ => Ok(self),
        }
    }
}
fn parse_mine(args: &[String]) -> Result<MiningCommand, CommandError> {
    let Some(action) = args.first().map(String::as_str) else {
        return Ok(MiningCommand::Overview);
    };
    let value = |from: usize| args.get(from..).unwrap_or_default().join(" ");
    Ok(match action {
        "ores" => MiningCommand::Ores,
        "ore" => {
            let name = value(1);
            if name.is_empty() {
                return Err(CommandError::Invalid("mine ore requires a name".into()));
            }
            MiningCommand::Ore(name)
        }
        "profile" => MiningCommand::Profile,
        "plan" => {
            let mut duration = None;
            let mut ore = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--duration" => {
                        i += 1;
                        duration = args.get(i).and_then(|x| parse_duration_minutes(x))
                    }
                    "--ore" => {
                        i += 1;
                        ore = args.get(i).cloned()
                    }
                    x => {
                        return Err(CommandError::Invalid(format!(
                            "unknown mine plan argument '{x}'"
                        )));
                    }
                }
                i += 1
            }
            MiningCommand::Plan {
                duration_minutes: duration.ok_or_else(|| {
                    CommandError::Invalid("mine plan requires --duration such as 60m".into())
                })?,
                ore,
            }
        }
        "compare" if args.len() == 3 => MiningCommand::Compare(args[1].clone(), args[2].clone()),
        "refine" => {
            let name = value(1);
            if name.is_empty() {
                return Err(CommandError::Invalid("mine refine requires an ore".into()));
            }
            MiningCommand::Refine(name)
        }
        "upgrades" => MiningCommand::Upgrades,
        "ledger" => MiningCommand::Ledger,
        "locations" => {
            let jumps = args
                .windows(2)
                .find(|x| x[0] == "--jumps")
                .and_then(|x| x[1].parse().ok())
                .unwrap_or(5);
            MiningCommand::Locations { jumps }
        }
        "session" => match args.get(1).map(String::as_str) {
            Some("start") => MiningCommand::SessionStart,
            Some("stop") => MiningCommand::SessionStop,
            Some("status") => MiningCommand::SessionStatus,
            _ => {
                return Err(CommandError::Invalid(
                    "mine session expects start, stop, or status".into(),
                ));
            }
        },
        _ => return Err(CommandError::Invalid("unknown mine subcommand".into())),
    })
}
fn parse_duration_minutes(value: &str) -> Option<u64> {
    value
        .strip_suffix('m')
        .and_then(|x| x.parse().ok())
        .or_else(|| {
            value
                .strip_suffix('h')
                .and_then(|x| x.parse::<u64>().ok())
                .map(|x| x * 60)
        })
}
fn tokenize(s: &str) -> Result<Vec<String>, CommandError> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote = None;
    let mut escape = false;
    for c in s.chars() {
        if escape {
            cur.push(c);
            escape = false;
            continue;
        }
        if c == '\\' {
            escape = true;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None
            } else {
                cur.push(c)
            }
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c)
        } else if c.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur))
            }
        } else {
            cur.push(c)
        }
    }
    if quote.is_some() {
        return Err(CommandError::UnterminatedQuote);
    }
    if escape {
        cur.push('\\')
    }
    if !cur.is_empty() {
        out.push(cur)
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_prompt() {
        let mut r = CommandRegistry::default();
        let p = r.parse(":ask \"Explain mining lasers\"").unwrap();
        assert_eq!(
            p.command,
            Command::AiPrompt {
                policy: AiPolicy::Ask,
                prompt: "Explain mining lasers".into()
            }
        )
    }
    #[test]
    fn whitespace_preserved_semantically() {
        let mut r = CommandRegistry::default();
        let p = r.parse("ask   one   'two three'").unwrap();
        assert!(matches!(p.command,Command::AiPrompt{prompt,..} if prompt=="one two three"))
    }
    #[test]
    fn invalid_args() {
        let mut r = CommandRegistry::default();
        assert!(r.parse("ask").is_err());
        assert!(r.parse("ai wat").is_err())
    }
    #[test]
    fn completion() {
        let r = CommandRegistry::default();
        assert_eq!(r.complete(":rese"), vec![":research"])
    }
    #[test]
    fn unterminated() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse("ask 'x").unwrap_err(),
            CommandError::UnterminatedQuote
        )
    }
    #[test]
    fn public_data_commands_validate() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":system Jita").unwrap().command,
            Command::System(Some("Jita".into()))
        );
        assert_eq!(
            r.parse(":route Jita Tungna").unwrap().command,
            Command::Route(vec!["Jita".into(), "Tungna".into()])
        );
        assert_eq!(
            r.parse(":cache clear").unwrap().command,
            Command::CacheClear { confirmed: false }
        );
        assert_eq!(
            r.parse(":cache clear confirm").unwrap().command,
            Command::CacheClear { confirmed: true }
        );
        assert!(r.parse(":region").is_err());
    }
    #[test]
    fn static_data_commands_validate() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":sde install").unwrap().command,
            Command::SdeInstall
        );
        assert_eq!(
            r.parse(":ship 'Republic Fleet Firetail'").unwrap().command,
            Command::Ship("Republic Fleet Firetail".into())
        );
        assert!(r.parse(":item").is_err());
        assert!(r.complete(":sde ").contains(&":sde status".into()));
    }
    #[test]
    fn mining_commands_validate() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":mine plan --duration 90m --ore Veldspar")
                .unwrap()
                .command,
            Command::Mine(MiningCommand::Plan {
                duration_minutes: 90,
                ore: Some("Veldspar".into())
            })
        );
        assert_eq!(
            r.parse(":mine compare Veldspar Scordite").unwrap().command,
            Command::Mine(MiningCommand::Compare("Veldspar".into(), "Scordite".into()))
        );
        assert!(r.parse(":mine plan").is_err());
    }
    #[test]
    fn trading_commands_and_human_quantities_validate() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":trade scan --budget 5m --cargo 400 --jumps 5 --highsec")
                .unwrap()
                .command,
            Command::Trade(TradingCommand::Scan {
                budget: Some(5_000_000),
                cargo: Some(400),
                jumps: Some(5),
                highsec: true
            })
        );
        assert!(r.parse(":trade scan --budget 5mb").is_err());
        assert!(r.parse(":trade watch add").is_err());
        assert!(matches!(
            r.parse(":trade discover --budget 10m --cargo 400 --jumps 8 --highsec")
                .unwrap()
                .command,
            Command::Trade(TradingCommand::Discover {
                budget: Some(10_000_000),
                cargo: Some(400),
                jumps: Some(8),
                highsec: true,
                ..
            })
        ));
        assert!(matches!(
            r.parse(":market coverage").unwrap().command,
            Command::MarketIntel(_)
        ));
        assert!(matches!(
            r.parse(":acquire quote 100").unwrap().command,
            Command::Acquisition(_)
        ));
    }
    #[test]
    fn navigation_commands_require_explicit_waypoint_confirmation() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":nearby --jumps 7 --highsec").unwrap().command,
            Command::Nearby {
                jumps: 7,
                highsec: true
            }
        );
        assert_eq!(
            r.parse(":waypoint append Jita confirm").unwrap().command,
            Command::Waypoint(WaypointCommand::Set {
                destination: "Jita".into(),
                append: true,
                confirmed: true
            })
        );
        assert_eq!(
            r.parse(":waypoint set Jita").unwrap().command,
            Command::Waypoint(WaypointCommand::Set {
                destination: "Jita".into(),
                append: false,
                confirmed: false
            })
        );
    }
    #[test]
    fn mission_progression_commands_preserve_multword_values_and_confirmation() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":mission objective add Acquire Civilian Data Analyzer")
                .unwrap()
                .command,
            Command::Mission(MissionCommand::ObjectiveAdd(
                "Acquire Civilian Data Analyzer".into()
            ))
        );
        assert_eq!(
            r.parse(":skill plan 'Mining Barge'").unwrap().command,
            Command::SkillPlan(SkillPlanCommand::Plan("Mining Barge".into()))
        );
        assert_eq!(
            r.parse(":goal add Fly a Venture").unwrap().command,
            Command::Goal(GoalCommand::Add("Fly a Venture".into()))
        );
        assert_eq!(
            r.parse(":mission delete").unwrap().command,
            Command::Mission(MissionCommand::Delete { confirmed: false })
        );
        assert_eq!(
            r.parse(":goal remove confirm").unwrap().command,
            Command::Goal(GoalCommand::Remove { confirmed: true })
        );
    }
    #[test]
    fn history_and_session_commands_preserve_arguments() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":history wallet --period 30d").unwrap().command,
            Command::History(vec!["wallet".into(), "--period".into(), "30d".into()])
        );
        assert_eq!(
            r.parse(":session start mining").unwrap().command,
            Command::Session(vec!["start".into(), "mining".into()])
        );
        assert_eq!(
            r.parse(":log").unwrap().command,
            Command::Navigate(Page::History)
        );
        assert_eq!(
            r.parse(":plan --duration 90m --priority profit")
                .unwrap()
                .command,
            Command::Plan(vec![
                "--duration".into(),
                "90m".into(),
                "--priority".into(),
                "profit".into()
            ])
        );
        assert_eq!(
            r.parse(":plan").unwrap().command,
            Command::Navigate(Page::Operations)
        );
    }
    #[test]
    fn fitting_commands_preserve_exact_arguments() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":fit new \"Mining Venture α\"").unwrap().command,
            Command::Fit(vec!["new".into(), "Mining Venture α".into()])
        );
        assert_eq!(
            r.parse(":fit").unwrap().command,
            Command::Navigate(Page::Fittings)
        );
    }
    #[test]
    fn industry_commands_preserve_runs_and_names() {
        let mut r = CommandRegistry::default();
        assert_eq!(
            r.parse(":industry plan \"Rifter Blueprint\" --runs 10")
                .unwrap()
                .command,
            Command::Industry(vec![
                "plan".into(),
                "Rifter Blueprint".into(),
                "--runs".into(),
                "10".into()
            ])
        );
        assert_eq!(
            r.parse(":industry").unwrap().command,
            Command::Navigate(Page::Industry)
        );
    }
}
