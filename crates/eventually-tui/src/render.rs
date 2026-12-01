use crate::{App, ChatMessage};
use eventually_core::{AiActivity, Mode, Page};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(1),
            Constraint::Length(if app.mode() == Mode::Normal { 1 } else { 2 }),
        ])
        .split(area);
    header(frame, rows[0], app);
    body(frame, rows[1], app);
    status(frame, rows[2], app);
    if app.leader_popup {
        leader(frame, area);
    }
}

fn header(frame: &mut Frame, area: Rect, app: &App) {
    let demo = if app.state.demo {
        "  [DEMO · SYNTHETIC]"
    } else {
        ""
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "EVENTUALLY",
                Style::default()
                    .fg(parse_color(&app.palette.primary, Color::Green))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!("  {}{demo}", app.state.page.title())),
        ])),
        area,
    );
}

fn body(frame: &mut Frame, area: Rect, app: &App) {
    match app.state.page {
        Page::Dashboard => {
            let text = if app.state.demo {
                "Ship       Venture\nSystem     Jita (synthetic)\nSecurity   0.9\nCargo      1,842 / 5,000 m³\nISK/hr     4.2 M (estimate)"
            } else {
                "No telemetry connected.\n\nUse --demo for clearly labeled synthetic data."
            };
            frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }).scroll((app.state.scroll, 0)), area);
        }
        Page::Advisor => advisor(frame, area, app),
        Page::Help => frame.render_widget(Paragraph::new(
            "NORMAL  j/k move · gg/G ends · Ctrl+d/u half page\n        h/l or Tab panels · / search · : command\n        Space leader · ? help · Esc normal\n\nCOMMAND :ask <prompt> · :research <prompt> · :ai cancel\n        :dashboard · :market · :mining · :intel · :route\n        :fit · :skills · :wallet · :missions · :q"
        ).wrap(Wrap { trim: false }).scroll((app.state.scroll, 0)), area),
        page => frame.render_widget(Paragraph::new(format!(
            "{}\n\nNot implemented in M001. No live data is shown.", page.title()
        )).wrap(Wrap { trim: false }), area),
    }
}

fn advisor(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines = vec![];
    for message in &app.messages {
        match message {
            ChatMessage::User(text) => {
                lines.push(Line::styled(
                    "YOU",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ));
                lines.extend(markdown(text));
            }
            ChatMessage::Assistant(text) => {
                lines.push(Line::styled(
                    "ADVISOR",
                    Style::default()
                        .fg(parse_color(&app.palette.primary, Color::Green))
                        .add_modifier(Modifier::BOLD),
                ));
                lines.extend(markdown(text));
            }
            ChatMessage::Tool { label, active } => lines.push(Line::styled(
                format!("{} {label}", if *active { "◌" } else { "✓" }),
                Style::default().fg(parse_color(&app.palette.warning, Color::Yellow)),
            )),
            ChatMessage::Diagnostic(text) => lines.push(Line::styled(
                format!("! {text}"),
                Style::default().fg(parse_color(&app.palette.error, Color::Red)),
            )),
        }
        lines.push(Line::default());
    }
    if lines.is_empty() {
        lines.push(Line::raw("Use :ask <prompt> or :research <prompt>."));
    }
    if let Some(duration) = app.duration {
        lines.push(Line::styled(
            format!("duration {:.2}s", duration.as_secs_f64()),
            Style::default().fg(parse_color(&app.palette.muted, Color::DarkGray)),
        ));
    }
    if let Some(usage) = &app.usage {
        lines.push(Line::styled(
            format!(
                "tokens in {} · cached {} · uncached {} · out {}",
                usage.input_tokens,
                usage.cached_input_tokens,
                usage.uncached_input_tokens(),
                usage.output_tokens
            ),
            Style::default().fg(parse_color(&app.palette.muted, Color::DarkGray)),
        ));
    }
    if let Some(session) = &app.session {
        lines.push(Line::styled(
            format!("session {session}"),
            Style::default().fg(parse_color(&app.palette.muted, Color::DarkGray)),
        ));
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .wrap(Wrap { trim: false })
            .scroll((app.state.scroll, 0)),
        area,
    );
}

fn markdown(text: &str) -> Vec<Line<'static>> {
    text.lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if let Some(content) = trimmed
                .strip_prefix("### ")
                .or_else(|| trimmed.strip_prefix("## "))
                .or_else(|| trimmed.strip_prefix("# "))
            {
                Line::styled(
                    content.to_owned(),
                    Style::default().add_modifier(Modifier::BOLD),
                )
            } else if let Some(content) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
            {
                Line::from(vec![
                    Span::styled("• ", Style::default().fg(Color::Green)),
                    Span::raw(clean_inline(content)),
                ])
            } else if trimmed.starts_with(char::from(96)) {
                Line::styled(trimmed.to_owned(), Style::default().fg(Color::Cyan))
            } else {
                Line::raw(clean_inline(line))
            }
        })
        .collect()
}

fn clean_inline(text: &str) -> String {
    text.replace("**", "")
        .replace("__", "")
        .replace(char::from(96), "")
}

fn status(frame: &mut Frame, area: Rect, app: &App) {
    let ai = match app.state.ai {
        AiActivity::Idle => "idle",
        AiActivity::Running => "running",
        AiActivity::Completed => "done",
        AiActivity::Cancelled => "cancelled",
        AiActivity::Failed => "failed",
    };
    let message = app.state.error.as_deref().unwrap_or(&app.state.status);
    let text = match app.mode() {
        Mode::Command => format!(":{}", app.input.buffer()),
        Mode::Search => format!("/{}", app.input.buffer()),
        mode => format!(
            "{} · {:?} · AI {ai} · {message}",
            app.state.page.title(),
            mode
        ),
    };
    let style = if app.state.error.is_some() {
        Style::default().fg(parse_color(&app.palette.error, Color::Red))
    } else {
        Style::default().fg(parse_color(&app.palette.muted, Color::DarkGray))
    };
    frame.render_widget(
        Paragraph::new(text).style(style).wrap(Wrap { trim: true }),
        area,
    );
}

fn parse_color(name: &str, fallback: Color) -> Color {
    match name {
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" | "amber" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" => Color::Magenta,
        "cyan" => Color::Cyan,
        "gray" | "grey" => Color::Gray,
        "dark-gray" | "dark-grey" => Color::DarkGray,
        "white" => Color::White,
        _ => fallback,
    }
}

fn leader(frame: &mut Frame, area: Rect) {
    let width = area.width.saturating_sub(4).min(42);
    let height = 8.min(area.height.saturating_sub(2));
    let popup = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + area.height.saturating_sub(height + 2),
        width,
        height,
    };
    frame.render_widget(Clear, popup);
    frame.render_widget(Paragraph::new(
        "d Dashboard   m Market\nn Mining      i Intelligence\nr Navigation  f Fittings\ns Skills      w Wallet\nq Missions    a AI advisor\n? Help"
    ).block(Block::default().borders(Borders::ALL).title(" leader ")).wrap(Wrap { trim: false }), popup);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eventually_ai::MockBackend;
    use eventually_core::{AppState, InputEngine};
    use ratatui::{Terminal, backend::TestBackend};
    use std::sync::Arc;

    fn draw(width: u16, height: u16) {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = App::new(
            AppState::new(Page::Dashboard, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        terminal.draw(|frame| render(frame, &app)).unwrap();
    }

    #[test]
    fn target_sizes() {
        for (w, h) in [(32, 40), (40, 60), (48, 80), (64, 100), (80, 40)] {
            draw(w, h);
        }
    }
    #[test]
    fn advisor_wraps() {
        let backend = TestBackend::new(32, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(
            AppState::new(Page::Advisor, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        app.messages.push(ChatMessage::Assistant("# Heading\n- a very long narrow response with **emphasis** and [link](https://example.test)".into()));
        terminal.draw(|frame| render(frame, &app)).unwrap();
    }
}
