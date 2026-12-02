//! Domain state, commands, configuration, and input handling.

pub mod command;
pub mod config;
pub mod input;
pub mod state;

pub use command::{Command, CommandError, CommandRegistry, ParsedCommand};
pub use config::{
    AiBackendKind, AuthSettings, Config, ConfigError, CredentialStorageKind, EsiSettings,
    NavigationSettings, PlanningSettings, ThemeConfig, TradingSettings,
};
pub use input::{InputEngine, InputEvent, Key, Mode};
pub use state::{
    Action, AiActivity, AppState, CharacterDataState, CharacterSummary, EntityRef, Freshness,
    OperationalContext, Page, PublicDataState,
};
