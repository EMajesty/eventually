use crate::{App, render};
use crossterm::{
    event::{DisableBracketedPaste, EnableBracketedPaste, Event, EventStream, KeyEventKind},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use eventually_core::{AiActivity, Key};
use futures::StreamExt;
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    io::{self, stdout},
    time::Duration,
};

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), DisableBracketedPaste, LeaveAlternateScreen);
    }
}

pub async fn run(mut app: App) -> io::Result<()> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
    let _restore = Restore;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
    let mut reader = EventStream::new();
    terminal.draw(|frame| render(frame, &app))?;
    while !app.quit {
        if matches!(app.state.ai, AiActivity::Running)
            || app.state.public.active_requests > 0
            || app.auth_running()
            || app.progression_running()
        {
            tokio::select! {
                event = reader.next() => if let Some(Ok(event)) = event { handle_event(&mut app, event); },
                () = tokio::time::sleep(Duration::from_millis(50)) => { app.drain_ai(); app.drain_esi(); app.drain_auth(); app.drain_universe(); app.drain_mining(); app.drain_trading(); app.drain_progression(); },
            }
        } else if let Some(Ok(event)) = reader.next().await {
            handle_event(&mut app, event);
        } else {
            break;
        }
        app.drain_ai();
        app.drain_esi();
        app.drain_universe();
        app.drain_mining();
        app.drain_trading();
        app.drain_progression();
        app.drain_auth();
        terminal.draw(|frame| render(frame, &app))?;
    }
    Ok(())
}

fn handle_event(app: &mut App, event: Event) {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => app.key(Key::from(key)),
        Event::Paste(text) => app.paste(text),
        Event::Resize(_, _) => {}
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eventually_ai::MockBackend;
    use eventually_core::{AppState, InputEngine, Page};
    use std::sync::Arc;
    #[test]
    fn resize_is_safe() {
        let mut app = App::new(
            AppState::new(Page::Dashboard, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        handle_event(&mut app, Event::Resize(32, 40));
        assert_eq!(app.state.page, Page::Dashboard);
    }
}
