use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::app::AppState;
use crate::telemetry::format_bytes;
use crate::ui::theme::Theme;

pub fn render_kill_modal(frame: &mut Frame, area: Rect, app: &AppState) {
    let theme = &app.theme;
    let Some(body) = app.selected_pid.and_then(|pid| app.engine.bodies.get(&pid)) else {
        return;
    };

    let is_critical = body.pid <= 1
        || body.snapshot.user == "root"
        || matches!(
            body.snapshot.name.as_str(),
            "launchd" | "systemd" | "init" | "WindowServer" | "kernel_task"
        );

    let width = 52u16.min(area.width.saturating_sub(4));
    let height = if is_critical { 10u16 } else { 9u16 }.min(area.height.saturating_sub(2));
    let modal_area = centered_rect(area, width, height);

    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(
                "PID {} ({}) - CPU {:.1}%, RAM {}",
                body.pid,
                body.snapshot.name,
                body.snapshot.cpu_pct,
                format_bytes(body.snapshot.mem_bytes)
            ),
            Style::default()
                .fg(theme.label_selected)
                .add_modifier(Modifier::BOLD),
        )),
    ];

    if is_critical {
        lines.push(Line::from(Span::styled(
            "WARNING: Critical/root system process!",
            Style::default()
                .fg(theme.danger)
                .add_modifier(Modifier::BOLD),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            "[y] SIGTERM (graceful)",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("   ", Style::default()),
        Span::styled(
            "[K] SIGKILL (force)",
            Style::default()
                .fg(theme.danger)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(Span::styled(
        "[n / Esc] Cancel",
        Style::default().fg(theme.muted),
    )));

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.danger))
        .title(Span::styled(
            " Terminate Process ",
            Style::default()
                .fg(theme.danger)
                .add_modifier(Modifier::BOLD),
        ));

    let p = Paragraph::new(lines)
        .block(block)
        .alignment(Alignment::Center)
        .style(Style::default().bg(theme.hud_bg).fg(theme.hud_fg));

    frame.render_widget(Clear, modal_area);
    frame.render_widget(p, modal_area);
}

pub fn render_help_modal(frame: &mut Frame, area: Rect, theme: &Theme) {
    let width = 62u16.min(area.width.saturating_sub(4));
    let height = 21u16.min(area.height.saturating_sub(2));
    let modal_area = centered_rect(area, width, height);

    let key = |k: &'static str, desc: &'static str| {
        Line::from(vec![
            Span::styled(
                format!("  {k:<16}"),
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(desc, Style::default().fg(theme.hud_fg)),
        ])
    };

    let lines = vec![
        Line::from(""),
        key("Arrows / WASD", "Directional cone targeting"),
        key("Tab / S-Tab", "Jump to next / previous hottest body"),
        key("i / Enter", "Toggle Inspector Drawer"),
        key("] / [", "Focus Inspector Drawer / return to canvas"),
        key("Up/Down / j", "Scroll Inspector lists (when focused)"),
        key("k", "Open Kill modal ([y] SIGTERM, [K] SIGKILL)"),
        key("p / Space", "Pause/resume physics motion"),
        key("g", "Toggle parent-child moon clustering"),
        key("c", "Collapse/expand moons of selected parent"),
        key("o", "Cycle sort mode: combined -> mem -> cpu -> io"),
        key("/", "Inline regex filter (Enter apply, Esc clear)"),
        key("+ / = / - / 0", "Zoom in / zoom out / reset zoom (1.0x)"),
        key("f", "Toggle camera follow mode"),
        key("? / Esc / q", "Close this help / quit"),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Heat: ", Style::default().fg(theme.muted)),
            Span::styled("cyan<5%  ", Style::default().fg(theme.cpu_idle)),
            Span::styled("teal<35%  ", Style::default().fg(theme.cpu_warm)),
            Span::styled("amber<75%  ", Style::default().fg(theme.cpu_high)),
            Span::styled("crimson>=alert  ", Style::default().fg(theme.cpu_alert)),
            Span::styled("ring=RAM", Style::default().fg(theme.mem_aura)),
        ]),
    ];

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent))
        .title(Span::styled(
            " Orbit Keybindings & Legend ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));

    let p = Paragraph::new(lines)
        .block(block)
        .style(Style::default().bg(theme.hud_bg).fg(theme.hud_fg));

    frame.render_widget(Clear, modal_area);
    frame.render_widget(p, modal_area);
}

fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}
