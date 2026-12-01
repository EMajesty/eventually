//! Domain state, commands, configuration, and input handling.

pub mod command;
pub mod config;
pub mod input;
pub mod state;

pub use command::{Command, CommandError, CommandRegistry, ParsedCommand};
pub use config::{AiBackendKind, Config, ConfigError, EsiSettings, ThemeConfig};
pub use input::{InputEngine, InputEvent, Key, Mode};
pub use state::{Action, AiActivity, AppState, Freshness, Page, PublicDataState};
