use crate::{App, ChatMessage, LayoutClass, MIN_HEIGHT, MIN_WIDTH};
use eventually_core::{AiActivity, Freshness, Mode, Page};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let class = LayoutClass::for_area(area);
    if class == LayoutClass::TooSmall {
        terminal_too_small(frame, area);
        return;
    }
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(1),
            Constraint::Length(if app.mode() == Mode::Normal { 1 } else { 2 }),
        ])
        .split(area);
    header(frame, rows[0], app);
    body(frame, rows[1], app, class);
    status(frame, rows[2], app);
    if app.leader_popup {
        leader(frame, area);
    }
    if app.context_popup {
        context_menu(frame, area, app);
    }
    if app.finder_popup {
        finder(frame, area, app);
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

fn body(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    match app.state.page {
        Page::Dashboard => dashboard(frame, area, app, class),
        Page::Intelligence => intelligence(frame, area, app, class),
        Page::Market => market(frame, area, app, class),
        Page::Navigation => navigation(frame, area, app, class),
        Page::Advisor => advisor(frame, area, app),
        Page::Characters => characters(frame, area, app, class),
        Page::Wallet => wallet(frame, area, app, class),
        Page::Skills => skills(frame, area, app, class),
        Page::Missions => missions(frame, area, app, class),
        Page::Mining => mining(frame, area, app, class),
        Page::Items => item_intelligence(frame, area, app, class),
        Page::StaticData => static_data(frame, area, app),
        Page::History => history(frame, area, app, class),
        Page::Operations => operations(frame, area, app, class),
        Page::Industry => industry(frame, area, app, class),
        Page::Fittings => fittings(frame, area, app, class),
        Page::Help => frame.render_widget(Paragraph::new(
            "NORMAL  j/k move · gg/G ends · Ctrl+d/u half page\n        h/l or Tab panels · / search · : command\n        Space leader · ? help · Esc normal\n\nCOMMAND :ask <prompt> · :research <prompt> · :ai cancel\n        :dashboard · :market · :mining · :intel · :route\n        :fit · :skills · :wallet · :missions · :q"
        ).wrap(Wrap { trim: false }).scroll((app.state.scroll, 0)), area),
        Page::Doctor=>frame.render_widget(Paragraph::new(format!("READINESS\n\n{}\n\nRun :doctor [auth|esi|sde|ai] to narrow checks.\nHeadless: eventually doctor",app.state.status)).block(panel_block("Doctor",true,app)).wrap(Wrap{trim:false}),area),
    }
}

fn industry(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let rows = match class {
        LayoutClass::Compact => {
            Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)]).split(area)
        }
        _ => {
            Layout::horizontal([Constraint::Percentage(38), Constraint::Percentage(62)]).split(area)
        }
    };
    frame.render_widget(Paragraph::new("Blueprint library\n\nSearch installed SDE recipes\nOwned BPO/BPC data requires explicit industry scopes\n\nSpace y · :industry blueprint <name>").block(panel_block("Blueprints",app.state.panel==0,app)).wrap(Wrap{trim:false}),rows[0]);
    frame.render_widget(Paragraph::new(format!("Manufacturing plan\n\n{}\n\nMaterial opportunity cost is retained. Installation, facility, market, and hauling assumptions remain explicit. Research, invention, and reactions are unsupported.",app.state.status)).block(panel_block("Plan · ordinary manufacturing",app.state.panel!=0,app)).wrap(Wrap{trim:false}),rows[1]);
}

fn fittings(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let library = "FITTING LIBRARY\n\nPersistent, character-partitioned local profiles\nEFT import/export · revisions · EVE saved-fit provenance\n\n:fit new Venture\n:fit import <file>\n:fit load <name> · :fit duplicate\n:fit delete (confirmation required)";
    let slots = "FITTING EDITOR\n\nLOW / MID / HIGH / RIG / SUBSYSTEM\nDrones and cargo remain distinct from fitted modules.\n\nExact SDE IDs are used internally. Unknown EFT names are rejected rather than fuzzily substituted.";
    let simulation = format!(
        "VALIDATION & SIMULATION\n\n{}\n\nNative coverage: slot/resource budgets, cargo and mining hold.\nMining yield continues to use the verified Venture service.\nUnavailable: full Dogma, capacitor, weapons, active tank and heat.",
        app.state.status
    );
    let panels = [
        ("Library", library),
        ("Slots", slots),
        ("Simulation", simulation.as_str()),
    ];
    if class == LayoutClass::Compact {
        let rows = Layout::vertical([
            Constraint::Percentage(30),
            Constraint::Percentage(36),
            Constraint::Percentage(34),
        ])
        .split(area);
        for (i, ((title, text), rect)) in panels.iter().zip(rows.iter()).enumerate() {
            frame.render_widget(
                Paragraph::new(*text)
                    .block(panel_block(title, app.state.panel == i, app))
                    .wrap(Wrap { trim: false }),
                *rect,
            );
        }
    } else {
        let cols = Layout::horizontal([
            Constraint::Percentage(28),
            Constraint::Percentage(38),
            Constraint::Percentage(34),
        ])
        .split(area);
        for (i, ((title, text), rect)) in panels.iter().zip(cols.iter()).enumerate() {
            frame.render_widget(
                Paragraph::new(*text)
                    .block(panel_block(title, app.state.panel == i, app))
                    .wrap(Wrap { trim: false }),
                *rect,
            );
        }
    }
}

fn operations(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let constraints = format!(
        "PLANNING CONSTRAINTS\n\n{}\n\n:plan --duration 90m --highsec\n:plan --duration 120m --priority profit\n\nHard constraints are never relaxed. Cargo and mining holds are separate explicit inputs.",
        app.state.status
    );
    let candidates = app.operation_plan.as_ref().map_or_else(
        || "ACTIVITY CANDIDATES\n\nMining: supported Venture/session estimates\nTrading: saved or supplied executable opportunities only\nMissions: local user-maintained records\nExploration: feasible but financially unquantified without attributable history\nProgression: goals and passive training shown separately\n\nUnknown income is not zero.".into(),
        |plan| format!("ACTIVITY CANDIDATES\n\n{}",plan.ranked.iter().map(|x|format!("{} · {:?} · score {} · net {}",x.candidate.title,x.feasibility.status,x.score,x.candidate.net_revenue_isk.map_or("unknown".into(),|v|format!("{v} ISK")))).collect::<Vec<_>>().join("\n"))
    );
    let sequence = app.operation_plan.as_ref().map_or_else(
        || "RECOMMENDED SEQUENCE\n\nPreparation → travel → active play → unload/sell → return\n\nThe bounded heuristic does not recycle uncertain proceeds and does not claim global optimality. Saved plans are proposals, not observed activity.".into(),
        |plan|format!("RECOMMENDED SEQUENCE\n\n{}\n\n{}",plan.sequence.iter().enumerate().map(|(i,x)|format!("{}. {} · {}m",i+1,x.title,x.total_seconds/60)).collect::<Vec<_>>().join("\n"),plan.heuristic)
    );
    if class == LayoutClass::Compact {
        let rows = Layout::vertical([
            Constraint::Percentage(34),
            Constraint::Percentage(36),
            Constraint::Percentage(30),
        ])
        .split(area);
        frame.render_widget(
            Paragraph::new(constraints)
                .block(panel_block("Constraints", app.state.panel == 0, app))
                .wrap(Wrap { trim: false }),
            rows[0],
        );
        frame.render_widget(
            Paragraph::new(candidates)
                .block(panel_block("Candidates", app.state.panel == 1, app))
                .wrap(Wrap { trim: false }),
            rows[1],
        );
        frame.render_widget(
            Paragraph::new(sequence)
                .block(panel_block("Plan", app.state.panel == 2, app))
                .wrap(Wrap { trim: false }),
            rows[2],
        );
    } else {
        let cols = Layout::horizontal([
            Constraint::Percentage(30),
            Constraint::Percentage(40),
            Constraint::Percentage(30),
        ])
        .split(area);
        frame.render_widget(
            Paragraph::new(constraints)
                .block(panel_block("Constraints", app.state.panel == 0, app))
                .wrap(Wrap { trim: false }),
            cols[0],
        );
        frame.render_widget(
            Paragraph::new(candidates)
                .block(panel_block(
                    "Candidate comparison",
                    app.state.panel == 1,
                    app,
                ))
                .wrap(Wrap { trim: false }),
            cols[1],
        );
        frame.render_widget(
            Paragraph::new(sequence)
                .block(panel_block("Operation sequence", app.state.panel == 2, app))
                .wrap(Wrap { trim: false }),
            cols[2],
        );
    }
}

fn history(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let active = app.state.character.active_id.map_or_else(
        || "No active character · :login".into(),
        |id| format!("Character {id}"),
    );
    let timeline = format!(
        "{active}\n\n{}\n\nManual entries and observed events are distinct. Sparse observations do not imply continuous activity.\n\n:log add · :log search <text> · :history wallet --period 30d\n:session start <activity> · :session pause|resume|stop|status",
        app.state.status
    );
    let summary = "HISTORICAL COVERAGE\n\nWallet, location, ship, skills, mining ledger, market activity, missions and goals are recorded when those existing responses are processed.\n\nCash flow is not realized profit. Unknown cost basis stays unknown. Estimated asset value is not exact net worth.";
    if class == LayoutClass::Compact {
        let rows =
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).split(area);
        frame.render_widget(
            Paragraph::new(timeline)
                .block(panel_block("Timeline", app.state.panel == 0, app))
                .wrap(Wrap { trim: false }),
            rows[0],
        );
        frame.render_widget(
            Paragraph::new(summary)
                .block(panel_block("Analytics", app.state.panel == 1, app))
                .wrap(Wrap { trim: false }),
            rows[1],
        );
    } else {
        let cols = Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(area);
        frame.render_widget(
            Paragraph::new(timeline)
                .block(panel_block("Captain's log", app.state.panel == 0, app))
                .wrap(Wrap { trim: false }),
            cols[0],
        );
        frame.render_widget(
            Paragraph::new(summary)
                .block(panel_block("History summary", app.state.panel == 1, app))
                .wrap(Wrap { trim: false }),
            cols[1],
        );
    }
}

fn popup_area(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width.saturating_sub(2)).max(1);
    let h = height.min(area.height.saturating_sub(2)).max(1);
    Rect::new(
        area.x + (area.width.saturating_sub(w)) / 2,
        area.y + (area.height.saturating_sub(h)) / 2,
        w,
        h,
    )
}
fn context_menu(frame: &mut Frame, area: Rect, app: &App) {
    let actions = app.context_actions();
    let text = actions
        .iter()
        .enumerate()
        .map(|(i, (name, reason))| {
            format!(
                "{} {} · {}",
                if i == app.state.selected { "›" } else { " " },
                name,
                reason
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let a = popup_area(area, 56, actions.len() as u16 + 4);
    frame.render_widget(Clear, a);
    frame.render_widget(
        Paragraph::new(text)
            .block(panel_block("Context actions · Space Space", true, app))
            .wrap(Wrap { trim: true }),
        a,
    );
}
fn finder(frame: &mut Frame, area: Rect, app: &App) {
    let text = if app.finder_results.is_empty() {
        "No local matches. Install the SDE for entity search.".into()
    } else {
        app.finder_results
            .iter()
            .take(20)
            .enumerate()
            .map(|(i, x)| {
                format!(
                    "{} {}  {}",
                    if i == app.state.selected { "›" } else { " " },
                    x.label,
                    x.detail
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let a = popup_area(area, 72, 24);
    frame.render_widget(Clear, a);
    frame.render_widget(
        Paragraph::new(text)
            .block(panel_block("Global finder · Space /", true, app))
            .wrap(Wrap { trim: true }),
        a,
    );
}

fn static_data(frame: &mut Frame, area: Rect, app: &App) {
    frame.render_widget(Paragraph::new(format!("OFFICIAL STATIC DATA EXPORT\n\n{}\n\n:sde check    Check for an update\n:sde install  Download and install\n:sde update   Build and activate an update\n:sde cancel   Cancel safely\n\nDownloads are manual. The previous database remains active until a replacement passes validation.", app.sde_status)).block(panel_block("SDE management", true, app)).wrap(Wrap { trim: false }), area);
}

fn item_intelligence(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let Some(item) = &app.static_item else {
        frame.render_widget(Paragraph::new("Search the installed SDE with :item <name>, :ship <name>, or :skill <name>.\n\nInstall data first with :sde install.").block(panel_block("Item search", true, app)).wrap(Wrap { trim: false }), area);
        return;
    };
    let details = format!(
        "{}\nID {} · {} / {}\nVolume {} m³ · packaged {} m³\nMass {} kg · portion {}\n\n{}",
        item.name,
        item.id,
        item.category_name.as_deref().unwrap_or("Unknown category"),
        item.group_name.as_deref().unwrap_or("Unknown group"),
        item.volume.map_or_else(|| "—".into(), |x| x.to_string()),
        item.packaged_volume
            .map_or_else(|| "—".into(), |x| x.to_string()),
        item.mass.map_or_else(|| "—".into(), |x| x.to_string()),
        item.portion_size,
        item.description
    );
    let mut attrs = app
        .static_attributes
        .iter()
        .take(24)
        .map(|a| format!("{}  {}", a.display_name, a.value))
        .collect::<Vec<_>>()
        .join("\n");
    if !app.static_requirements.is_empty() {
        attrs.push_str("\n\nSKILL REQUIREMENTS\n");
        attrs.push_str(
            &app.static_requirements
                .iter()
                .map(|r| {
                    format!(
                        "{} {} · trained {} · {}",
                        r.skill_name,
                        r.required_level,
                        r.trained_level,
                        if r.satisfied { "met" } else { "missing" }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    let horizontal = class != LayoutClass::Compact;
    let panels = if horizontal {
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).split(area)
    } else {
        Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).split(area)
    };
    frame.render_widget(
        Paragraph::new(details)
            .block(panel_block("Item", app.state.panel == 0, app))
            .wrap(Wrap { trim: false })
            .scroll((app.state.scroll, 0)),
        panels[0],
    );
    frame.render_widget(
        Paragraph::new(attrs)
            .block(panel_block(
                "Relevant attributes",
                app.state.panel == 1,
                app,
            ))
            .wrap(Wrap { trim: false }),
        panels[1],
    );
}

fn advisor(frame: &mut Frame, area: Rect, app: &App) {
    let regions = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(3)])
        .split(area);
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
    let viewport_width = usize::from(regions[0].width.max(1));
    let content_height = lines
        .iter()
        .map(|line| line.width().max(1).div_ceil(viewport_width))
        .sum::<usize>();
    let tail_scroll = content_height
        .saturating_sub(usize::from(regions[0].height))
        .min(usize::from(u16::MAX)) as u16;
    let scroll = if app.advisor_follow_tail {
        tail_scroll
    } else {
        app.state.scroll
    };
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel_block("conversation", app.state.panel % 2 == 0, app))
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        regions[0],
    );
    frame.render_widget(
        Paragraph::new("Type :ask <prompt> or :research <prompt>")
            .style(Style::default().fg(parse_color(&app.palette.muted, Color::DarkGray)))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!(" prompt · backend: {} ", app.backend_name)),
            )
            .wrap(Wrap { trim: true }),
        regions[1],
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
        mode if app.state.page == Page::Advisor => format!(
            "{} · {:?} · AI {ai} · j/k scroll · gg/G oldest/newest · :ask · {message}",
            app.state.page.title(),
            mode
        ),
        mode => format!(
            "{} · {:?} · AI {ai} · Space pages · : commands · {message}",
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

fn dashboard(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let telemetry = if app.state.demo {
        "Ship       Venture\nSystem     Jita (synthetic)\nSecurity   0.9"
    } else {
        return public_dashboard(frame, area, app, class);
    };
    let operations = if app.state.demo {
        "Cargo      1,842 / 5,000 m³\nISK/hr     4.2 M (estimate)"
    } else {
        "No operational estimates available."
    };
    if class == LayoutClass::Compact {
        panels(
            frame,
            area,
            class,
            telemetry,
            operations,
            ("telemetry", "operations"),
            app,
        );
        return;
    }
    let widths = if class == LayoutClass::Expanded {
        [Constraint::Percentage(45), Constraint::Percentage(55)]
    } else {
        [Constraint::Percentage(50), Constraint::Percentage(50)]
    };
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(widths)
        .split(area);
    frame.render_widget(
        Paragraph::new(telemetry)
            .block(panel_block("telemetry", app.state.panel % 2 == 0, app))
            .wrap(Wrap { trim: false }),
        columns[0],
    );
    frame.render_widget(
        Paragraph::new(operations)
            .block(panel_block("operations", app.state.panel % 2 == 1, app))
            .wrap(Wrap { trim: false }),
        columns[1],
    );
}

fn public_dashboard(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let p = &app.state.public;
    let server = format!(
        "Tranquility\nStatus     {}\nPlayers    {}\nVersion    {}\nFreshness  {}",
        p.connectivity,
        p.players
            .map_or_else(|| "UNAVAILABLE".into(), |x| x.to_string()),
        p.server_version.as_deref().unwrap_or("UNAVAILABLE"),
        freshness_label(p.freshness)
    );
    let operations = format!(
        "ESI requests  {}\nCache entries {}\nLast sync     {}\nPlanning      {}\nCharacter     {}\nShip          {}\nActual loc ID {}\nWallet        {}\nActive route  {} jumps\nMining        {}\nWatch/scan    {} candidates\nOperations    {}",
        p.active_requests,
        p.cache_entries,
        p.last_sync
            .map_or_else(|| "never".into(), |x| format!("unix {x}")),
        p.selected_system.as_deref().unwrap_or("not selected"),
        active_name(app).unwrap_or("not authorized"),
        app.state
            .character
            .ship_name
            .as_deref()
            .unwrap_or("UNAVAILABLE"),
        app.state
            .character
            .solar_system_id
            .map_or_else(|| "UNAVAILABLE".into(), |x| x.to_string()),
        app.state
            .character
            .wallet_balance
            .map_or_else(|| "UNAVAILABLE".into(), |x| format!("{x:.2} ISK")),
        p.route.len().saturating_sub(1),
        app.mining_plan
            .as_ref()
            .map_or("no active plan", |_| "plan available"),
        app.trading_opportunities.len(),
        app.operation_plan
            .as_ref()
            .and_then(|x| x.sequence.first())
            .map_or("none · Space o", |x| x.title.as_str())
    );
    panels(
        frame,
        area,
        class,
        &server,
        &operations,
        (" server ", " data "),
        app,
    );
}

fn intelligence(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let p = &app.state.public;
    let identity = format!(
        "System      {}\nSecurity    {}\nRegion      {}\nConstellation {}",
        p.selected_system.as_deref().unwrap_or("UNAVAILABLE"),
        p.security_status
            .map_or_else(|| "UNAVAILABLE".into(), |x| format!("{x:.2}")),
        p.region.as_deref().unwrap_or("UNAVAILABLE"),
        p.constellation.as_deref().unwrap_or("UNAVAILABLE")
    );
    let activity = format!(
        "Ship kills  {}\nPod kills   {}\nNPC kills   {}\nJumps       {}\n{}\n\nKills and jumps are ESI reporting-window totals. Zero kills do not prove safety.",
        optional(p.ship_kills),
        optional(p.pod_kills),
        optional(p.npc_kills),
        optional(p.jumps),
        freshness_label(p.freshness)
    );
    panels(
        frame,
        area,
        class,
        &identity,
        &activity,
        (" system ", " public activity "),
        app,
    )
}

fn market(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let p = &app.state.public;
    let item = format!(
        "Item       {}\nRegion     {}\nReference  {}\n{}",
        p.selected_item.as_deref().unwrap_or("UNAVAILABLE"),
        p.selected_region.as_deref().unwrap_or("UNAVAILABLE"),
        p.reference_price.map_or_else(
            || "UNAVAILABLE".into(),
            |x| format!("{x:.2} ISK (global reference)")
        ),
        freshness_label(p.freshness)
    );
    let orders = if app.trading_view != "overview" {
        format!("Mode: {}\n\n{}", app.trading_view, app.trading_detail)
    } else {
        format!(
            "Best buy   {}\nBest sell  {}\nSpread     {}\n\nFirst page only; not a complete regional view. Buy-order reach and accessibility are not assumed.",
            order(p.best_buy),
            order(p.best_sell),
            match (p.best_buy, p.best_sell) {
                (Some((b, _, _)), Some((s, _, _))) => format!("{:.2} ISK", s - b),
                _ => "UNAVAILABLE".into(),
            }
        )
    };
    panels(
        frame,
        area,
        class,
        &item,
        &orders,
        (" selection ", " orders "),
        app,
    )
}

fn navigation(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let p = &app.state.public;
    let summary = format!(
        "Origin      {}\nDestination {}\nEngine      local SDE graph\nJumps       {}\n{}",
        p.selected_system.as_deref().unwrap_or("UNAVAILABLE"),
        p.route_destination.as_deref().unwrap_or("UNAVAILABLE"),
        p.route.len().saturating_sub(1),
        "Strategy and intelligence coverage are shown in the status line after calculation"
    );
    let route = if p.route.is_empty() {
        "Use :route <destination> after selecting a planning system.".into()
    } else {
        format!(
            "{}\n\nSystem IDs are ordered origin to destination. Routes are not guaranteed safe.",
            p.route
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" → ")
        )
    };
    panels(
        frame,
        area,
        class,
        &summary,
        &route,
        (" route ", " systems "),
        app,
    )
}

fn panels(
    frame: &mut Frame,
    area: Rect,
    class: LayoutClass,
    left: &str,
    right: &str,
    titles: (&str, &str),
    app: &App,
) {
    if class == LayoutClass::Compact {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(area);
        frame.render_widget(
            Paragraph::new(left.to_owned())
                .block(panel_block(titles.0, app.state.panel % 2 == 0, app))
                .wrap(Wrap { trim: false })
                .scroll((app.state.scroll, 0)),
            rows[0],
        );
        frame.render_widget(
            Paragraph::new(right.to_owned())
                .block(panel_block(titles.1, app.state.panel % 2 == 1, app))
                .wrap(Wrap { trim: false }),
            rows[1],
        );
        return;
    }
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(area);
    frame.render_widget(
        Paragraph::new(left.to_owned())
            .block(panel_block(titles.0, app.state.panel % 2 == 0, app))
            .wrap(Wrap { trim: false }),
        columns[0],
    );
    frame.render_widget(
        Paragraph::new(right.to_owned())
            .block(panel_block(titles.1, app.state.panel % 2 == 1, app))
            .wrap(Wrap { trim: false }),
        columns[1],
    );
}
fn panel_block<'a>(title: &'a str, focused: bool, app: &App) -> Block<'a> {
    let color = if focused {
        parse_color(&app.palette.primary, Color::Green)
    } else {
        parse_color(&app.palette.muted, Color::DarkGray)
    };
    Block::default()
        .borders(Borders::ALL)
        .title(format!(" {title} "))
        .border_style(Style::default().fg(color))
        .padding(ratatui::widgets::Padding::horizontal(1))
}

fn characters(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let list = if app.state.character.characters.is_empty() {
        "No authorized characters.\n\nRun :login to open EVE SSO.".into()
    } else {
        app.state
            .character
            .characters
            .iter()
            .map(|x| {
                format!(
                    "{} {} · {} scopes",
                    if x.active { ">" } else { " " },
                    x.name,
                    x.scopes.len()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let detail = app
        .state
        .character
        .active_id
        .and_then(|id| app.state.character.characters.iter().find(|x| x.id == id))
        .map_or_else(
            || {
                format!(
                    "Authorization: {}\nClient identity: {}",
                    app.state.character.auth_status,
                    if app.state.demo {
                        "demo"
                    } else {
                        "configured externally"
                    }
                )
            },
            |x| {
                format!(
                    "{}\nCharacter ID {}\n\nGranted capabilities:\n{}\n\nPrivate AI context: {}",
                    x.name,
                    x.id,
                    x.scopes.join("\n"),
                    if app.state.character.private_context_enabled {
                        "enabled"
                    } else {
                        "disabled"
                    }
                )
            },
        );
    panels(
        frame,
        area,
        class,
        &list,
        &detail,
        ("characters", "authorization"),
        app,
    );
}
fn active_name(app: &App) -> Option<&str> {
    let id = app.state.character.active_id?;
    app.state
        .character
        .characters
        .iter()
        .find(|x| x.id == id)
        .map(|x| x.name.as_str())
}
fn wallet(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let c = &app.state.character;
    let summary = format!(
        "Character  {}\nBalance    {}\nFreshness  {}",
        active_name(app).unwrap_or("UNAVAILABLE"),
        c.wallet_balance
            .map_or_else(|| "UNAVAILABLE".into(), |x| format!("{x:.2} ISK")),
        if c.last_sync.is_some() {
            "CACHED ESI"
        } else {
            "UNAVAILABLE"
        }
    );
    let history = "Journal and transactions are loaded lazily when detailed browsing is implemented.\n\nUnavailable values are not treated as zero.";
    panels(
        frame,
        area,
        class,
        &summary,
        history,
        ("wallet", "recent activity"),
        app,
    );
}
fn skills(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let c = &app.state.character;
    let summary = format!(
        "Character  {}\nTotal SP   {}\nQueue      {} entries",
        active_name(app).unwrap_or("UNAVAILABLE"),
        c.total_sp
            .map_or_else(|| "UNAVAILABLE".into(), |x| x.to_string()),
        c.skill_queue.len()
    );
    let mut queue = if c.skill_queue.is_empty() {
        "No queue data available.".into()
    } else {
        c.skill_queue
            .iter()
            .map(|(id, level, finish)| {
                format!(
                    "Skill {id} → level {level}\n  finishes {}",
                    finish.as_deref().unwrap_or("UNAVAILABLE")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    if !app.goals.is_empty() {
        queue.push_str("\n\nPERSONAL GOALS\n");
        queue.push_str(
            &app.goals
                .iter()
                .enumerate()
                .map(|(i, g)| {
                    format!(
                        "{} {} · {:.0}% · {:?}",
                        if i == app.state.selected { "▶" } else { " " },
                        g.title,
                        g.progress * 100.,
                        g.status
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    if !app.progression_detail.is_empty() {
        queue.push_str("\n\n");
        queue.push_str(&app.progression_detail);
    }
    panels(
        frame,
        area,
        class,
        &summary,
        &queue,
        ("training", "skill queue"),
        app,
    );
}
fn missions(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let list = if app.missions.is_empty() {
        "No local missions.\n\n:mission new opens the multiline briefing editor.\nPaste a briefing, then :mission add <name>.\n\nMission state is manual—not synchronized from EVE.".into()
    } else {
        app.missions
            .iter()
            .enumerate()
            .map(|(i, m)| {
                format!(
                    "{} {} · {:?} · {}/{} objectives",
                    if i == app.state.selected { "▶" } else { " " },
                    m.name,
                    m.status,
                    m.objectives.iter().filter(|x| x.completed).count(),
                    m.objectives.len()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let detail=app.mission_editor.as_ref().map_or_else(||app.missions.get(app.state.selected).map_or_else(||app.progression_detail.clone(),|m|{let checks=if m.objectives.is_empty(){"No objectives. Use :mission objective add <description>.".into()}else{m.objectives.iter().enumerate().map(|(i,o)|format!("{} [{}] {}",i+1,if o.completed{"x"}else{" "},o.description)).collect::<Vec<_>>().join("\n")};format!("{}\nSource: {:?} · status {:?}\nAgent {} · destination {}\n\nOBJECTIVES\n{}\n\nBRIEFING (user-supplied, untrusted)\n{}\n\n{}",m.name,m.provenance,m.status,m.agent_id.map_or_else(||"unknown".into(),|x|x.to_string()),m.destination_system_id.map_or_else(||"unknown".into(),|x|x.to_string()),checks,m.briefing,app.progression_detail)}),|text|format!("BRIEFING EDITOR · {} bytes\nPasted text is data, never an AI instruction.\n\n{}",text.len(),text));
    panels(
        frame,
        area,
        class,
        &list,
        &detail,
        ("local missions", "objectives · briefing · readiness"),
        app,
    );
}
fn mining(frame: &mut Frame, area: Rect, app: &App, class: LayoutClass) {
    let ranking = if app.mining_values.is_empty() {
        "No ranking loaded. Select a region, then run :mine ores.\nReference prices are never silently substituted for executable prices.".into()
    } else {
        app.mining_values
            .iter()
            .enumerate()
            .take(100)
            .map(|(i, x)| {
                format!(
                    "{} {:<20} {:>10.2} ISK/m³ · {} · {:?} · {}",
                    if i == app.state.selected { "▶" } else { " " },
                    x.ore.name,
                    x.isk_per_m3().unwrap_or_default(),
                    x.available_units
                        .map_or_else(|| "qty —".into(), |v| format!("qty {v}")),
                    x.quote.kind,
                    if x.confirmed_available {
                        "availability confirmed"
                    } else {
                        "availability unknown"
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let profile = &app.mining_profile;
    let vessel=app.mining_yield.as_ref().map_or_else(||format!("{}\nShip type {} · modules {}\nHold {} m³\nMining {} · Mining Frigate {}\nYield not calculated; :mine profile",profile.name,profile.ship_type_id,profile.modules.iter().map(|x|x.quantity as u32).sum::<u32>(),profile.mining_hold.0,profile.mining_skill,profile.mining_frigate_skill),|y|format!("{}\nHold {} m³ · skills {}/{}\n{} m³/cycle · {} m³/min\n{} m³/hour · fill {}s\n{}",profile.name,profile.mining_hold.0,profile.mining_skill,profile.mining_frigate_skill,y.per_cycle.0,y.per_minute.0,y.per_hour.0,y.fill_time.0,y.limitations.join("; ")));
    let operation = if !app.mining_detail.is_empty() {
        app.mining_detail.clone()
    } else if let Some(p) = &app.mining_plan {
        format!(
            "SESSION PLAN\nVolume {} m³ · mining {}s\nTrips {}\nGross {} ISK · net {} ISK\n{} ISK/hour\n{}",
            p.mined_volume.0,
            p.mining_time.0,
            p.unloading_trips,
            p.gross.0,
            p.net.0,
            p.isk_per_hour.0,
            p.assumptions.join("; ")
        )
    } else {
        format!(
            "Subview: {}\n\n:mine plan --duration 60m [--ore NAME]\n:mine ledger\n:mine upgrades\n:mine locations --jumps 5\n:mine session start|stop|status\n\nAvailability is manual; no belt contents are inferred.",
            app.mining_view
        )
    };
    if class == LayoutClass::Expanded {
        let cols = Layout::horizontal([
            Constraint::Percentage(45),
            Constraint::Percentage(27),
            Constraint::Percentage(28),
        ])
        .split(area);
        frame.render_widget(
            Paragraph::new(ranking)
                .block(panel_block("ore ranking", app.state.panel % 3 == 0, app))
                .wrap(Wrap { trim: false })
                .scroll((app.state.scroll, 0)),
            cols[0],
        );
        frame.render_widget(
            Paragraph::new(operation)
                .block(panel_block("operation", app.state.panel % 3 == 1, app))
                .wrap(Wrap { trim: false }),
            cols[1],
        );
        frame.render_widget(
            Paragraph::new(vessel)
                .block(panel_block("vessel", app.state.panel % 3 == 2, app))
                .wrap(Wrap { trim: false }),
            cols[2],
        );
    } else {
        panels(
            frame,
            area,
            class,
            &ranking,
            &format!("{operation}\n\n{vessel}"),
            ("ore ranking", "operation / vessel"),
            app,
        );
    }
}
fn optional(v: Option<u64>) -> String {
    v.map_or_else(|| "UNAVAILABLE".into(), |x| x.to_string())
}
fn order(v: Option<(f64, i64, i64)>) -> String {
    v.map_or_else(
        || "UNAVAILABLE".into(),
        |(price, qty, location)| format!("{price:.2} · qty {qty} · location {location}"),
    )
}
fn freshness_label(f: Freshness) -> &'static str {
    match f {
        Freshness::Live => "LIVE",
        Freshness::Cached => "CACHED",
        Freshness::Stale => "STALE",
        Freshness::Refreshing => "REFRESHING",
        Freshness::Offline => "OFFLINE · cached data may be shown",
        Freshness::Unavailable => "UNAVAILABLE",
    }
}

fn terminal_too_small(frame: &mut Frame, area: Rect) {
    let full = format!(
        "TERMINAL TOO SMALL\n\nCurrent:   {} × {}\nRequired:  {MIN_WIDTH} × {MIN_HEIGHT}\n\nResize to continue",
        area.width, area.height
    );
    let medium = format!(
        "TOO SMALL\n{}×{} / {MIN_WIDTH}×{MIN_HEIGHT}\nResize",
        area.width, area.height
    );
    let tiny = format!("{}×{}", area.width, area.height);
    let (text, width, height) = if area.width >= 24 && area.height >= 8 {
        (full, area.width.min(28), area.height.min(7))
    } else if area.width >= 10 && area.height >= 3 {
        (medium, area.width, area.height.min(3))
    } else {
        (tiny, area.width, area.height)
    };
    let warning = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };
    frame.render_widget(
        Paragraph::new(text)
            .alignment(ratatui::layout::Alignment::Center)
            .wrap(Wrap { trim: true }),
        warning,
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
        "d Dashboard   m Market\nn Mining      i Intelligence\nr Navigation  f Fittings\ns Skills      w Wallet\nq Missions    a AI advisor\no Operations  g Captain log\nc Characters  e Items\nu Static data ? Help"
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
        for (w, h) in [
            (1, 1),
            (31, 19),
            (32, 20),
            (40, 60),
            (50, 100),
            (60, 40),
            (80, 24),
            (100, 40),
            (160, 60),
            (200, 80),
        ] {
            draw(w, h);
        }
    }
    #[test]
    fn finder_context_and_doctor_render_across_layouts() {
        for (w, h) in [(32, 20), (40, 60), (80, 24), (100, 60), (160, 50)] {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();
            let mut app = App::new(
                AppState::new(Page::Doctor, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            app.state.status =
                "AI ready\nESI offline · cached workflows available\nSDE installed".into();
            app.finder_popup = true;
            app.finder_results = crate::app::page_results();
            terminal.draw(|f| render(f, &app)).unwrap();
            app.finder_popup = false;
            app.context_popup = true;
            app.state.context.selected_entity = Some(eventually_core::EntityRef::System(30000142));
            terminal.draw(|f| render(f, &app)).unwrap();
        }
    }
    #[test]
    fn mission_workspace_wraps_across_adaptive_layouts() {
        for (w, h) in [(32, 20), (40, 60), (60, 80), (100, 60), (160, 50)] {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();
            let mut app = App::new(
                AppState::new(Page::Missions, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            app.missions.push(eventually_progression::MissionRecord {
                id: 1,
                character_id: 7,
                name: "A very long manually tracked beginner mission".into(),
                category: Some("career".into()),
                level: Some(1),
                briefing: "Unicode briefing β\n".repeat(20),
                agent_id: Some(99),
                origin_system_id: Some(1),
                destination_system_id: Some(2),
                rewards: None,
                notes: String::new(),
                status: eventually_progression::MissionStatus::Active,
                provenance: eventually_progression::Provenance::Manual,
                created_at: 1,
                completed_at: None,
                objectives: vec![eventually_progression::MissionObjective {
                    id: 1,
                    description: "Acquire the required civilian module".into(),
                    completed: false,
                    provenance: eventually_progression::Provenance::Manual,
                }],
                sources: vec![],
            });
            terminal.draw(|f| render(f, &app)).unwrap();
        }
    }

    #[test]
    fn static_item_renders_across_layouts() {
        for (w, h) in [(32, 20), (40, 60), (60, 80), (100, 60), (160, 50)] {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();
            let mut app = App::new(
                AppState::new(Page::Items, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            app.static_item = Some(eventually_universe::Item {
                id: 587,
                name: "An exceptionally long Rifter name that must wrap".into(),
                description: "Official static description ".repeat(20),
                group_id: 25,
                group_name: Some("Frigate".into()),
                category_id: Some(6),
                category_name: Some("Ship".into()),
                market_group_id: None,
                volume: Some(27289.0),
                packaged_volume: Some(2500.0),
                mass: Some(1067000.0),
                portion_size: 1,
                published: true,
            });
            terminal.draw(|frame| render(frame, &app)).unwrap();
        }
    }

    #[test]
    fn mining_workspace_renders_compact_standard_expanded() {
        for (w, h) in [(32, 20), (40, 60), (60, 80), (100, 60), (160, 50)] {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();
            let mut app = App::new(
                AppState::new(Page::Mining, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            app.mining_values = vec![eventually_mining::OreValuation {
                ore: eventually_mining::Ore {
                    type_id: 1230,
                    name: "Very Long Veldspar Variant Name".into(),
                    category: eventually_mining::ResourceCategory::AsteroidOre,
                    unit_volume: eventually_mining::CubicMetres(eventually_mining::decimal(0.1)),
                    portion_size: 100,
                    compressed: None,
                    reprocessing: vec![],
                },
                quote: eventually_mining::PriceQuote {
                    type_id: 1230,
                    unit_price: eventually_mining::Isk(eventually_mining::decimal(20.0)),
                    location_id: Some(60003760),
                    freshness: eventually_mining::Freshness::Cached,
                    completeness: eventually_mining::Completeness::Partial,
                    kind: eventually_mining::ValuationKind::RegionalIndicative,
                },
                available_units: Some(1000),
                confirmed_available: false,
            }];
            terminal.draw(|frame| render(frame, &app)).unwrap();
        }
    }

    #[test]
    fn trading_workspace_wraps_across_layouts() {
        for (w, h) in [(32, 20), (40, 60), (60, 80), (100, 60), (160, 50)] {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();
            let mut app = App::new(
                AppState::new(Page::Market, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            app.trading_view = "station".into();
            app.trading_detail="A very long observed market location and item identifier must wrap safely without implying guaranteed execution. ".repeat(12);
            terminal.draw(|frame| render(frame, &app)).unwrap();
        }
    }

    #[test]
    fn too_small_warning_is_rendered() {
        let backend = TestBackend::new(24, 16);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = App::new(
            AppState::new(Page::Dashboard, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let content = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect::<String>();
        assert!(content.contains("TERMINAL TOO SMALL"));
        assert!(content.contains("24 × 16"));
    }

    #[test]
    fn repeated_resizes_preserve_state() {
        let backend = TestBackend::new(40, 60);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(
            AppState::new(Page::Advisor, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        app.state.scroll = 7;
        app.state.selected = 3;
        for (width, height) in [
            (1, 1),
            (31, 19),
            (32, 20),
            (40, 60),
            (50, 100),
            (60, 40),
            (80, 24),
            (100, 40),
            (160, 60),
            (200, 80),
        ] {
            terminal
                .resize(Rect::new(0, 0, width, height))
                .expect("resize");
            terminal.draw(|frame| render(frame, &app)).unwrap();
        }
        assert_eq!(app.state.page, Page::Advisor);
        assert_eq!(app.state.scroll, 7);
        assert_eq!(app.state.selected, 3);
    }

    #[tokio::test]
    async fn resize_during_running_request() {
        let backend = TestBackend::new(40, 60);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(
            AppState::new(Page::Advisor, true),
            InputEngine::default(),
            Arc::new(MockBackend),
        );
        app.start_ai("mining".into(), eventually_ai::PromptPolicy::Ask);
        assert_eq!(app.state.ai, AiActivity::Running);
        terminal.resize(Rect::new(0, 0, 20, 10)).unwrap();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        app.drain_ai();
        terminal.resize(Rect::new(0, 0, 100, 60)).unwrap();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        assert_eq!(app.state.ai, AiActivity::Completed);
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
        app.messages.push(ChatMessage::Assistant(format!(
            "# Heading\n- a very long narrow response with **emphasis** and [link](https://example.test)\n{}",
            "x".repeat(500)
        )));
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let content = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect::<String>();
        assert!(content.contains("backend: mock"));
    }
    #[test]
    fn operations_workspace_is_adaptive_and_honest() {
        for width in [40, 80, 120] {
            let backend = TestBackend::new(width, 60);
            let mut terminal = Terminal::new(backend).unwrap();
            let app = App::new(
                AppState::new(Page::Operations, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            terminal.draw(|frame| render(frame, &app)).unwrap();
            let content = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(content.contains("Constraints"));
            assert!(content.contains("Unknown income is not zero"));
        }
    }
    #[test]
    fn industry_workspace_is_adaptive_and_honest() {
        for width in [40, 80, 120] {
            let backend = TestBackend::new(width, 60);
            let mut terminal = Terminal::new(backend).unwrap();
            let app = App::new(
                AppState::new(Page::Industry, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            terminal.draw(|frame| render(frame, &app)).unwrap();
            let content = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(content.contains("Blueprint"));
            assert!(content.contains("ordinary manufacturing"));
        }
    }

    #[test]
    fn layout_variants_share_dashboard_content() {
        for (width, expected_class) in [
            (40, LayoutClass::Compact),
            (80, LayoutClass::Standard),
            (120, LayoutClass::Expanded),
        ] {
            let backend = TestBackend::new(width, 40);
            let mut terminal = Terminal::new(backend).unwrap();
            let app = App::new(
                AppState::new(Page::Dashboard, true),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            terminal.draw(|frame| render(frame, &app)).unwrap();
            assert_eq!(LayoutClass::classify(width, 40), expected_class);
            let content = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(content.contains("Venture"));
            assert!(content.contains("1,842"));
        }
    }

    #[test]
    fn public_intelligence_renders_real_shaped_state_at_all_widths() {
        for width in [40, 80, 120] {
            let backend = TestBackend::new(width, 40);
            let mut terminal = Terminal::new(backend).unwrap();
            let mut app = App::new(
                AppState::new(Page::Intelligence, false),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            app.state.public.selected_system = Some("Jita".into());
            app.state.public.security_status = Some(0.945913);
            app.state.public.ship_kills = Some(0);
            app.state.public.jumps = Some(123);
            app.state.public.freshness = Freshness::Cached;
            terminal.draw(|frame| render(frame, &app)).unwrap();
            let content = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(content.contains("Jita"));
            assert!(content.contains("CACHED"));
            assert!(content.contains("Ship kills"));
        }
    }
    #[test]
    fn history_workspace_is_adaptive_and_truthful() {
        for width in [40, 80, 120] {
            let backend = TestBackend::new(width, 40);
            let mut terminal = Terminal::new(backend).unwrap();
            let app = App::new(
                AppState::new(Page::History, false),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            terminal.draw(|frame| render(frame, &app)).unwrap();
            let content = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(content.contains("Sparse observations"));
            assert!(content.contains("History summary") || content.contains("Analytics"));
        }
    }
    #[test]
    fn fitting_workspace_is_adaptive_and_reports_coverage() {
        for width in [40, 80, 120] {
            let backend = TestBackend::new(width, 40);
            let mut terminal = Terminal::new(backend).unwrap();
            let app = App::new(
                AppState::new(Page::Fittings, false),
                InputEngine::default(),
                Arc::new(MockBackend),
            );
            terminal.draw(|frame| render(frame, &app)).unwrap();
            let content = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(content.contains("Library"));
            assert!(content.contains("Dogma"));
        }
    }
}
