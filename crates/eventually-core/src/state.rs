use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Page {
    Dashboard,
    Market,
    Mining,
    Intelligence,
    Navigation,
    Fittings,
    Skills,
    Wallet,
    Missions,
    Advisor,
    Characters,
    Items,
    StaticData,
    Help,
}

impl Page {
    pub const ALL: [Self; 13] = [
        Self::Dashboard,
        Self::Market,
        Self::Mining,
        Self::Intelligence,
        Self::Navigation,
        Self::Fittings,
        Self::Skills,
        Self::Wallet,
        Self::Missions,
        Self::Advisor,
        Self::Characters,
        Self::Items,
        Self::StaticData,
    ];
    pub const fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Market => "Market",
            Self::Mining => "Mining",
            Self::Intelligence => "Intelligence",
            Self::Navigation => "Navigation",
            Self::Fittings => "Fittings",
            Self::Skills => "Skills",
            Self::Wallet => "Wallet",
            Self::Missions => "Missions",
            Self::Advisor => "AI advisor",
            Self::Characters => "Characters",
            Self::Items => "Item intelligence",
            Self::StaticData => "Static data",
            Self::Help => "Help",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiActivity {
    #[default]
    Idle,
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Freshness {
    #[default]
    Unavailable,
    Live,
    Cached,
    Stale,
    Refreshing,
    Offline,
}

#[derive(Debug, Clone, Default)]
pub struct PublicDataState {
    pub connectivity: String,
    pub players: Option<u64>,
    pub server_version: Option<String>,
    pub last_sync: Option<i64>,
    pub active_requests: usize,
    pub cache_entries: i64,
    pub freshness: Freshness,
    pub selected_system_id: Option<i64>,
    pub selected_system: Option<String>,
    pub security_status: Option<f64>,
    pub region: Option<String>,
    pub selected_region_id: Option<i64>,
    pub selected_region: Option<String>,
    pub constellation: Option<String>,
    pub ship_kills: Option<u64>,
    pub pod_kills: Option<u64>,
    pub npc_kills: Option<u64>,
    pub jumps: Option<u64>,
    pub selected_item_id: Option<i64>,
    pub selected_item: Option<String>,
    pub reference_price: Option<f64>,
    pub best_buy: Option<(f64, i64, i64)>,
    pub best_sell: Option<(f64, i64, i64)>,
    pub route: Vec<i64>,
    pub route_destination: Option<String>,
}
#[derive(Debug, Clone, Default)]
pub struct CharacterSummary {
    pub id: i64,
    pub name: String,
    pub scopes: Vec<String>,
    pub active: bool,
}
#[derive(Debug, Clone, Default)]
pub struct CharacterDataState {
    pub characters: Vec<CharacterSummary>,
    pub active_id: Option<i64>,
    pub auth_status: String,
    pub private_context_enabled: bool,
    pub ship_name: Option<String>,
    pub ship_type_id: Option<i64>,
    pub solar_system_id: Option<i64>,
    pub wallet_balance: Option<f64>,
    pub online: Option<bool>,
    pub total_sp: Option<i64>,
    pub trained_skills: Vec<(i64, i32)>,
    pub skill_queue: Vec<(i64, i32, Option<String>)>,
    pub mining: Vec<(String, i64, i64, i64)>,
    pub market_orders: Vec<(i64, i64, f64, i64, bool, Option<f64>)>,
    pub last_sync: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Navigate(Page),
    Back,
    Forward,
    Move(i32),
    First,
    Last,
    HalfPage(i32),
    FullPage(i32),
    NextPanel(i32),
    Activate,
    SearchNext(i32),
    Yank,
    Refresh,
    Help,
    Cancel,
    Quit,
    SubmitCommand(String),
    SubmitSearch(String),
    SubmitInsert(String),
    LeaderPending,
    Unavailable(&'static str),
    None,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub page: Page,
    pub selected: usize,
    pub scroll: u16,
    pub panel: usize,
    pub demo: bool,
    pub ai: AiActivity,
    pub status: String,
    pub error: Option<String>,
    pub public: PublicDataState,
    pub character: CharacterDataState,
    back: VecDeque<Page>,
    forward: VecDeque<Page>,
}

impl AppState {
    #[must_use]
    pub fn new(page: Page, demo: bool) -> Self {
        Self {
            page,
            selected: 0,
            scroll: 0,
            panel: 0,
            demo,
            ai: AiActivity::Idle,
            status: if demo {
                "DEMO · synthetic telemetry".into()
            } else {
                "ready".into()
            },
            error: None,
            public: PublicDataState {
                connectivity: if demo {
                    "offline demo".into()
                } else {
                    "not checked".into()
                },
                ..PublicDataState::default()
            },
            character: CharacterDataState {
                auth_status: "not configured".into(),
                ..CharacterDataState::default()
            },
            back: VecDeque::with_capacity(64),
            forward: VecDeque::with_capacity(64),
        }
    }
    pub fn navigate(&mut self, page: Page) {
        if page != self.page {
            bounded_push(&mut self.back, self.page);
            self.forward.clear();
            self.page = page;
            self.scroll = 0;
            self.selected = 0;
        }
    }
    pub fn back(&mut self) {
        if let Some(page) = self.back.pop_back() {
            bounded_push(&mut self.forward, self.page);
            self.page = page;
        }
    }
    pub fn forward(&mut self) {
        if let Some(page) = self.forward.pop_back() {
            bounded_push(&mut self.back, self.page);
            self.page = page;
        }
    }
    pub fn reduce(&mut self, action: &Action) {
        match action {
            Action::Navigate(p) => self.navigate(*p),
            Action::Back => self.back(),
            Action::Forward => self.forward(),
            Action::Move(d) => self.selected = self.selected.saturating_add_signed(*d as isize),
            Action::First => {
                self.selected = 0;
                self.scroll = 0;
            }
            Action::Last => self.selected = usize::MAX,
            Action::HalfPage(d) => {
                self.scroll = self.scroll.saturating_add_signed((*d * 10) as i16)
            }
            Action::FullPage(d) => {
                self.scroll = self.scroll.saturating_add_signed((*d * 20) as i16)
            }
            Action::NextPanel(d) => self.panel = self.panel.saturating_add_signed(*d as isize),
            Action::Unavailable(s) => self.status = format!("unavailable: {s}"),
            _ => {}
        }
    }
}
fn bounded_push(q: &mut VecDeque<Page>, p: Page) {
    if q.len() == 64 {
        q.pop_front();
    }
    q.push_back(p);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_round_trip() {
        let mut s = AppState::new(Page::Dashboard, false);
        s.navigate(Page::Market);
        s.navigate(Page::Mining);
        s.back();
        assert_eq!(s.page, Page::Market);
        s.forward();
        assert_eq!(s.page, Page::Mining)
    }
    #[test]
    fn navigation_resets_position() {
        let mut s = AppState::new(Page::Dashboard, false);
        s.scroll = 9;
        s.selected = 4;
        s.navigate(Page::Wallet);
        assert_eq!((s.scroll, s.selected), (0, 0))
    }
}
