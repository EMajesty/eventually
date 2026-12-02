use crate::{Action, Page};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Command,
    Search,
    Insert,
    Visual,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}
impl From<KeyEvent> for Key {
    fn from(v: KeyEvent) -> Self {
        Self {
            code: v.code,
            modifiers: v.modifiers,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    Action(Action),
    ModeChanged(Mode),
    BufferChanged(String),
    Leader(Vec<(char, Page)>),
    Ignored,
}

pub struct InputEngine {
    mode: Mode,
    buffer: String,
    cursor: usize,
    pending: Vec<Key>,
    history: VecDeque<String>,
    history_pos: Option<usize>,
    leader: char,
    overrides: HashMap<Vec<Key>, Action>,
}
impl Default for InputEngine {
    fn default() -> Self {
        Self::new(' ')
    }
}
impl InputEngine {
    pub fn new(leader: char) -> Self {
        Self {
            mode: Mode::Normal,
            buffer: String::new(),
            cursor: 0,
            pending: vec![],
            history: VecDeque::with_capacity(100),
            history_pos: None,
            leader,
            overrides: HashMap::new(),
        }
    }
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }
    #[must_use]
    pub fn buffer(&self) -> &str {
        &self.buffer
    }
    pub fn bind(&mut self, seq: Vec<Key>, action: Action) -> Result<(), String> {
        if self.overrides.contains_key(&seq) {
            return Err("binding conflict".into());
        }
        self.overrides.insert(seq, action);
        Ok(())
    }
    pub fn handle(&mut self, key: Key) -> InputEvent {
        if key.code == KeyCode::Esc {
            self.mode = Mode::Normal;
            self.buffer.clear();
            self.cursor = 0;
            self.pending.clear();
            return InputEvent::ModeChanged(Mode::Normal);
        }
        if self.mode != Mode::Normal {
            return self.handle_edit(key);
        }
        self.pending.push(key);
        if let Some(a) = self.overrides.get(&self.pending).cloned() {
            self.pending.clear();
            return InputEvent::Action(a);
        }
        if self
            .overrides
            .keys()
            .any(|sequence| sequence.starts_with(&self.pending))
        {
            return InputEvent::Ignored;
        }
        let plain = |c| Key {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::NONE,
        };
        if self.pending == [plain(self.leader)] {
            return InputEvent::Leader(leader_entries());
        }
        if self.pending.len() == 2 && self.pending[0] == plain(self.leader) {
            let a = match self.pending[1].code {
                KeyCode::Char(c) if c == self.leader => Action::ContextMenu,
                KeyCode::Char('/') => Action::GlobalFinder,
                KeyCode::Char('d') => Action::Navigate(Page::Dashboard),
                KeyCode::Char('m') => Action::Navigate(Page::Market),
                KeyCode::Char('n') => Action::Navigate(Page::Mining),
                KeyCode::Char('i') => Action::Navigate(Page::Intelligence),
                KeyCode::Char('r') => Action::Navigate(Page::Navigation),
                KeyCode::Char('f') => Action::Navigate(Page::Fittings),
                KeyCode::Char('s') => Action::Navigate(Page::Skills),
                KeyCode::Char('w') => Action::Navigate(Page::Wallet),
                KeyCode::Char('q') => Action::Navigate(Page::Missions),
                KeyCode::Char('a') => Action::Navigate(Page::Advisor),
                KeyCode::Char('c') => Action::Navigate(Page::Characters),
                KeyCode::Char('g') => Action::Navigate(Page::History),
                KeyCode::Char('o') => Action::Navigate(Page::Operations),
                KeyCode::Char('y') => Action::Navigate(Page::Industry),
                KeyCode::Char('?') => Action::Navigate(Page::Help),
                _ => Action::Unavailable("leader binding"),
            };
            self.pending.clear();
            return InputEvent::Action(a);
        }
        if self.pending == [plain('g')] {
            return InputEvent::Ignored;
        }
        if self.pending == [plain('g'), plain('g')] {
            self.pending.clear();
            return InputEvent::Action(Action::First);
        }
        let a = match key {
            Key {
                code: KeyCode::Char('j'),
                modifiers: KeyModifiers::NONE,
            } => Action::Move(1),
            Key {
                code: KeyCode::Char('k'),
                modifiers: KeyModifiers::NONE,
            } => Action::Move(-1),
            Key {
                code: KeyCode::Char('h'),
                modifiers: KeyModifiers::NONE,
            }
            | Key {
                code: KeyCode::BackTab,
                ..
            } => Action::NextPanel(-1),
            Key {
                code: KeyCode::Char('l'),
                modifiers: KeyModifiers::NONE,
            }
            | Key {
                code: KeyCode::Tab, ..
            } => Action::NextPanel(1),
            Key {
                code: KeyCode::Char('G'),
                ..
            } => Action::Last,
            Key {
                code: KeyCode::Char('d'),
                modifiers: KeyModifiers::CONTROL,
            } => Action::HalfPage(1),
            Key {
                code: KeyCode::Char('u'),
                modifiers: KeyModifiers::CONTROL,
            } => Action::HalfPage(-1),
            Key {
                code: KeyCode::Char('f'),
                modifiers: KeyModifiers::CONTROL,
            } => Action::FullPage(1),
            Key {
                code: KeyCode::Char('b'),
                modifiers: KeyModifiers::CONTROL,
            } => Action::FullPage(-1),
            Key {
                code: KeyCode::Enter,
                ..
            } => Action::Activate,
            Key {
                code: KeyCode::Char('o'),
                modifiers: KeyModifiers::CONTROL,
            } => Action::Back,
            Key {
                code: KeyCode::Char('i'),
                modifiers: KeyModifiers::CONTROL,
            } => Action::Forward,
            Key {
                code: KeyCode::Char('n'),
                modifiers: KeyModifiers::NONE,
            } => Action::SearchNext(1),
            Key {
                code: KeyCode::Char('N'),
                ..
            } => Action::SearchNext(-1),
            Key {
                code: KeyCode::Char('y'),
                ..
            } => Action::Yank,
            Key {
                code: KeyCode::Char('r'),
                ..
            } => Action::Refresh,
            Key {
                code: KeyCode::Char('?'),
                ..
            } => Action::Help,
            Key {
                code: KeyCode::Char('/'),
                ..
            } => return self.enter(Mode::Search),
            Key {
                code: KeyCode::Char(':'),
                ..
            } => return self.enter(Mode::Command),
            _ => Action::Unavailable("binding"),
        };
        self.pending.clear();
        InputEvent::Action(a)
    }
    fn enter(&mut self, m: Mode) -> InputEvent {
        self.mode = m;
        self.buffer.clear();
        self.cursor = 0;
        InputEvent::ModeChanged(m)
    }
    pub fn begin_search(&mut self) {
        self.mode = Mode::Search;
        self.buffer.clear();
        self.cursor = 0;
        self.pending.clear();
    }
    fn handle_edit(&mut self, key: Key) -> InputEvent {
        match key.code {
            KeyCode::Enter => {
                let text = self.buffer.clone();
                if !text.is_empty() {
                    if self.history.len() == 100 {
                        self.history.pop_front();
                    }
                    self.history.push_back(text.clone())
                }
                let mode = self.mode;
                self.mode = Mode::Normal;
                self.buffer.clear();
                self.cursor = 0;
                self.history_pos = None;
                InputEvent::Action(match mode {
                    Mode::Command => Action::SubmitCommand(text),
                    Mode::Search => Action::SubmitSearch(text),
                    _ => Action::SubmitInsert(text),
                })
            }
            KeyCode::Char(c) => {
                self.buffer.insert(self.cursor, c);
                self.cursor += c.len_utf8();
                InputEvent::BufferChanged(self.buffer.clone())
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    let n = self.buffer[..self.cursor]
                        .char_indices()
                        .last()
                        .map_or(0, |(i, _)| i);
                    self.buffer.drain(n..self.cursor);
                    self.cursor = n
                }
                InputEvent::BufferChanged(self.buffer.clone())
            }
            KeyCode::Delete => {
                if let Some(c) = self.buffer[self.cursor..].chars().next() {
                    self.buffer.drain(self.cursor..self.cursor + c.len_utf8());
                }
                InputEvent::BufferChanged(self.buffer.clone())
            }
            KeyCode::Left => {
                if self.cursor > 0 {
                    self.cursor = self.buffer[..self.cursor]
                        .char_indices()
                        .last()
                        .map_or(0, |(i, _)| i)
                }
                InputEvent::BufferChanged(self.buffer.clone())
            }
            KeyCode::Right => {
                if let Some(c) = self.buffer[self.cursor..].chars().next() {
                    self.cursor += c.len_utf8()
                }
                InputEvent::BufferChanged(self.buffer.clone())
            }
            KeyCode::Home => {
                self.cursor = 0;
                InputEvent::BufferChanged(self.buffer.clone())
            }
            KeyCode::End => {
                self.cursor = self.buffer.len();
                InputEvent::BufferChanged(self.buffer.clone())
            }
            KeyCode::Up => self.history(-1),
            KeyCode::Down => self.history(1),
            _ => InputEvent::Ignored,
        }
    }
    fn history(&mut self, d: i32) -> InputEvent {
        if self.history.is_empty() {
            return InputEvent::Ignored;
        }
        let p = self.history_pos.unwrap_or(self.history.len());
        let n = p
            .saturating_add_signed(d as isize)
            .min(self.history.len() - 1);
        self.history_pos = Some(n);
        self.buffer = self.history[n].clone();
        self.cursor = self.buffer.len();
        InputEvent::BufferChanged(self.buffer.clone())
    }
}
fn leader_entries() -> Vec<(char, Page)> {
    vec![
        ('d', Page::Dashboard),
        ('m', Page::Market),
        ('n', Page::Mining),
        ('i', Page::Intelligence),
        ('r', Page::Navigation),
        ('f', Page::Fittings),
        ('s', Page::Skills),
        ('w', Page::Wallet),
        ('q', Page::Missions),
        ('a', Page::Advisor),
        ('c', Page::Characters),
        ('g', Page::History),
        ('o', Page::Operations),
        ('y', Page::Industry),
        ('e', Page::Items),
        ('u', Page::StaticData),
        ('?', Page::Help),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn k(c: char) -> Key {
        Key {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::NONE,
        }
    }
    #[test]
    fn leader_nav() {
        let mut e = InputEngine::default();
        e.handle(k(' '));
        assert_eq!(
            e.handle(k('a')),
            InputEvent::Action(Action::Navigate(Page::Advisor))
        )
    }
    #[test]
    fn contextual_and_finder_bindings_are_distinct() {
        let mut e = InputEngine::default();
        e.handle(k(' '));
        assert_eq!(e.handle(k(' ')), InputEvent::Action(Action::ContextMenu));
        e.handle(k(' '));
        assert_eq!(e.handle(k('/')), InputEvent::Action(Action::GlobalFinder));
    }
    #[test]
    fn gg() {
        let mut e = InputEngine::default();
        assert_eq!(e.handle(k('g')), InputEvent::Ignored);
        assert_eq!(e.handle(k('g')), InputEvent::Action(Action::First))
    }
    #[test]
    fn command_edit() {
        let mut e = InputEngine::default();
        e.handle(k(':'));
        e.handle(k('a'));
        e.handle(k('b'));
        e.handle(Key {
            code: KeyCode::Left,
            modifiers: KeyModifiers::NONE,
        });
        e.handle(k('x'));
        assert_eq!(e.buffer(), "axb")
    }
    #[test]
    fn escape_cancels() {
        let mut e = InputEngine::default();
        e.handle(k('/'));
        e.handle(k('x'));
        assert_eq!(
            e.handle(Key {
                code: KeyCode::Esc,
                modifiers: KeyModifiers::NONE
            }),
            InputEvent::ModeChanged(Mode::Normal)
        );
        assert!(e.buffer().is_empty())
    }
    #[test]
    fn duplicate_binding_rejected() {
        let mut e = InputEngine::default();
        let s = vec![k('z')];
        e.bind(s.clone(), Action::Quit).unwrap();
        assert!(e.bind(s, Action::Help).is_err())
    }
}
