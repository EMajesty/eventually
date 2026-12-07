use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_write_input_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_output_tokens: u64,
}
impl TokenUsage {
    #[must_use]
    pub fn uncached_input_tokens(&self) -> u64 {
        self.input_tokens.saturating_sub(self.cached_input_tokens)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolState {
    Active,
    Completed,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiEvent {
    /// Application-side persistence handshake; this is never emitted by Codex JSONL.
    SessionReady {
        session_id: i64,
        name: String,
        resumed: bool,
        history: Vec<(String, String)>,
        prompt: String,
    },
    ThreadStarted {
        thread_id: String,
    },
    TurnStarted,
    AssistantMessage(String),
    Tool {
        name: String,
        detail: Option<String>,
        state: ToolState,
    },
    TurnCompleted(TokenUsage),
    Diagnostic(String),
    Unknown {
        kind: Option<String>,
    },
}

pub struct JsonlDecoder {
    buffer: Vec<u8>,
    max_line: usize,
    max_retained: usize,
    retained: usize,
    discarding: bool,
}
impl JsonlDecoder {
    #[must_use]
    pub fn new(max_line: usize, max_retained: usize) -> Self {
        Self {
            buffer: vec![],
            max_line,
            max_retained,
            retained: 0,
            discarding: false,
        }
    }
    pub fn push(&mut self, chunk: &[u8]) -> Vec<AiEvent> {
        let mut out = vec![];
        for &b in chunk {
            if self.discarding {
                if b == b'\n' {
                    self.discarding = false;
                    out.push(AiEvent::Diagnostic(
                        "JSONL line exceeded configured limit".into(),
                    ))
                }
                continue;
            }
            if b == b'\n' {
                if !self.buffer.is_empty() {
                    out.push(self.parse_line())
                }
                continue;
            }
            if self.buffer.len() >= self.max_line {
                self.buffer.clear();
                self.discarding = true
            } else {
                self.buffer.push(b)
            }
        }
        out
    }
    pub fn finish(&mut self) -> Vec<AiEvent> {
        if self.discarding {
            self.discarding = false;
            return vec![AiEvent::Diagnostic(
                "JSONL line exceeded configured limit at EOF".into(),
            )];
        }
        if self.buffer.is_empty() {
            vec![]
        } else {
            vec![
                self.parse_line(),
                AiEvent::Diagnostic("unexpected EOF without JSONL newline".into()),
            ]
        }
    }
    fn parse_line(&mut self) -> AiEvent {
        let bytes = std::mem::take(&mut self.buffer);
        let value: serde_json::Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => return AiEvent::Diagnostic(format!("malformed JSONL: {e}")),
        };
        let kind = value
            .get("type")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        match kind.as_deref() {
            Some("thread.started") => value.get("thread_id").and_then(|x| x.as_str()).map_or_else(
                || AiEvent::Diagnostic("thread.started missing thread_id".into()),
                |x| AiEvent::ThreadStarted {
                    thread_id: x.into(),
                },
            ),
            Some("turn.started") => AiEvent::TurnStarted,
            Some("turn.completed") => match value.get("usage").cloned().map(serde_json::from_value)
            {
                Some(Ok(u)) => AiEvent::TurnCompleted(u),
                _ => AiEvent::Diagnostic("turn.completed has invalid usage".into()),
            },
            Some("item.started") | Some("item.completed") => {
                self.item(&value, kind.as_deref() == Some("item.completed"))
            }
            _ => AiEvent::Unknown { kind },
        }
    }
    fn item(&mut self, v: &serde_json::Value, completed: bool) -> AiEvent {
        let Some(item) = v.get("item") else {
            return AiEvent::Diagnostic("item event missing item".into());
        };
        let typ = item
            .get("type")
            .and_then(|x| x.as_str())
            .unwrap_or("unknown");
        if typ == "agent_message" {
            let text = item.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let available = self.max_retained.saturating_sub(self.retained);
            let clipped = &text.as_bytes()[..text.len().min(available)];
            self.retained += clipped.len();
            return AiEvent::AssistantMessage(String::from_utf8_lossy(clipped).into_owned());
        }
        let detail = item
            .get("query")
            .and_then(|x| x.as_str())
            .filter(|x| !x.is_empty())
            .or_else(|| {
                item.get("action")
                    .and_then(|a| a.get("query"))
                    .and_then(|x| x.as_str())
            })
            .map(str::to_owned);
        AiEvent::Tool {
            name: typ.into(),
            detail,
            state: if completed {
                ToolState::Completed
            } else {
                ToolState::Active
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observed_fixture() {
        let raw = include_bytes!("../../../fixtures/codex/observed-0.146.0.jsonl");
        let mut d = JsonlDecoder::new(1024 * 1024, 1024 * 1024);
        let events = d.push(raw);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, AiEvent::AssistantMessage(_)))
                .count(),
            2
        );
        assert!(
            matches!(events.last(),Some(AiEvent::TurnCompleted(u)) if u.cached_input_tokens==30592)
        )
    }
    #[test]
    fn chunks_and_messages() {
        let mut d = JsonlDecoder::new(1024, 1024);
        assert!(d.push(b"{\"type\":\"thread.st").is_empty());
        let e = d.push(b"arted\",\"thread_id\":\"abc\"}\n");
        assert_eq!(
            e,
            vec![AiEvent::ThreadStarted {
                thread_id: "abc".into()
            }]
        )
    }
    #[test]
    fn duplicate_keys_tolerated() {
        let mut d = JsonlDecoder::new(2048, 2048);
        let e=d.push(br#"{"type":"item.completed","item":{"id":"item_1","type":"web_search","id":"exec-x","query":"eve"}}
"#);
        assert!(
            matches!(&e[0],AiEvent::Tool{name,detail:Some(q),..} if name=="web_search"&&q=="eve")
        )
    }
    #[test]
    fn unknowns_safe() {
        let mut d = JsonlDecoder::new(99, 99);
        assert!(matches!(
            d.push(b"{\"type\":\"future\"}\n")[0],
            AiEvent::Unknown { .. }
        ));
        assert!(matches!(d.push(b"nope\n")[0], AiEvent::Diagnostic(_)))
    }
    #[test]
    fn overlong_recovers() {
        let mut d = JsonlDecoder::new(4, 99);
        let e = d.push(b"12345\n{}\n");
        assert!(matches!(e[0], AiEvent::Diagnostic(_)))
    }
    #[test]
    fn unexpected_eof() {
        let mut d = JsonlDecoder::new(99, 99);
        d.push(b"{}");
        assert_eq!(d.finish().len(), 2)
    }
    #[test]
    fn accounting() {
        let u = TokenUsage {
            input_tokens: 10,
            cached_input_tokens: 7,
            ..Default::default()
        };
        assert_eq!(u.uncached_input_tokens(), 3)
    }
}
