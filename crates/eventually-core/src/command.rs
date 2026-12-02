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
    AiStatus,
    SetTheme(String),
    Status,
    System(Option<String>),
    Intel(Option<String>),
    Market(Option<String>),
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
    Mine(MiningCommand),
    Quit,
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
                if args.len() > 1 {
                    Command::Market(Some(rest()))
                } else {
                    Command::Navigate(Page::Market)
                }
            }
            "mining" => Command::Navigate(Page::Mining),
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
            "fit" => Command::Navigate(Page::Fittings),
            "skills" => Command::Navigate(Page::Skills),
            "wallet" => Command::Navigate(Page::Wallet),
            "missions" => Command::Navigate(Page::Missions),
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
                Some("status") => Command::AiStatus,
                _ => {
                    return Err(CommandError::Invalid(
                        "ai expects cancel, usage, new, or status".into(),
                    ));
                }
            },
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
        const NAMES: [&str; 58] = [
            "help",
            "dashboard",
            "market",
            "mining",
            "intel",
            "route",
            "fit",
            "skills",
            "wallet",
            "missions",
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
}
