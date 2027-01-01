use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::app::{AppState, InputMode};
use crate::telemetry::format_bytes;
use crate::ui::theme::Theme;

pub fn render_top_bar(frame: &mut Frame, area: Rect, app: &AppState) {
    let theme = &app.theme;
    let total_cpu = app.last_system.total_cpu_pct;
    let used_mem = format_bytes(app.last_system.used_mem_bytes);
    let total_mem = format_bytes(app.last_system.total_mem_bytes);
    let body_count = app.engine.visible_ordered_pids(app.group_children).len();
    let hot_count = app
        .engine
        .bodies
        .values()
        .filter(|b| b.is_hot(app.cpu_alert))
        .count();

    let compact = area.width < 105;
    let bar_len = if compact { 6usize } else { 10usize };
    let filled = ((total_cpu / 100.0) * bar_len as f32).round() as usize;
    let filled = filled.min(bar_len);
    let cpu_bar = format!("{}{}", "|".repeat(filled), ".".repeat(bar_len - filled));

    let mut spans = vec![Span::styled(
        " ORBIT ",
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    )];
    if !compact {
        spans.push(Span::styled(
            format!("[{}] ", theme.name),
            Style::default().fg(theme.muted),
        ));
    }
    spans.extend([
        Span::styled("| ", Style::default().fg(theme.border)),
        Span::styled("CPU [", Style::default().fg(theme.hud_fg)),
        Span::styled(
            cpu_bar,
            Style::default().fg(theme.body_color(total_cpu, app.cpu_alert)),
        ),
        Span::styled(
            format!("] {:>3.0}% ", total_cpu),
            Style::default().fg(theme.hud_fg),
        ),
        Span::styled("| ", Style::default().fg(theme.border)),
        Span::styled(
            format!("RAM {used_mem}/{total_mem} "),
            Style::default().fg(theme.hud_fg),
        ),
        Span::styled("| ", Style::default().fg(theme.border)),
        Span::styled(
            if compact {
                format!("{body_count}p ")
            } else {
                format!("{body_count} bodies ")
            },
            Style::default().fg(theme.hud_fg),
        ),
        Span::styled("| ", Style::default().fg(theme.border)),
    ]);

    if hot_count > 0 {
        spans.push(Span::styled(
            format!("{hot_count} HOT "),
            Style::default()
                .fg(theme.danger)
                .add_modifier(Modifier::BOLD),
        ));
    } else {
        spans.push(Span::styled("0 HOT ", Style::default().fg(theme.muted)));
    }

    if !compact {
        spans.push(Span::styled(
            format!("| sort:{}", app.sort.label()),
            Style::default().fg(theme.accent),
        ));
        if app.group_children {
            spans.push(Span::styled(
                " [grouped]",
                Style::default().fg(theme.cpu_warm),
            ));
        }
        if app.demo {
            spans.push(Span::styled(" [DEMO]", Style::default().fg(theme.mem_aura)));
        }
    }

    let line = Line::from(spans);
    let p = Paragraph::new(line).style(Style::default().bg(theme.hud_bg).fg(theme.hud_fg));
    frame.render_widget(p, area);
}

pub fn render_bottom_bar(frame: &mut Frame, area: Rect, app: &AppState) {
    let theme = &app.theme;

    let target_line = if app.input_mode == InputMode::Filter {
        Line::from(vec![
            Span::styled(
                " /FILTER: ",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}_", app.filter_input),
                Style::default().fg(theme.label_selected),
            ),
            Span::styled(
                "   (Enter: apply, Esc: clear)",
                Style::default().fg(theme.muted),
            ),
        ])
    } else if let Some(body) = app.selected_pid.and_then(|pid| app.engine.bodies.get(&pid)) {
        let mut spans = vec![
            Span::styled(
                format!(" TARGET: [{}] {} ", body.pid, body.snapshot.name),
                Style::default()
                    .fg(theme.label_selected)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("| ", Style::default().fg(theme.border)),
            Span::styled(
                format!("CPU {:5.1}% ", body.snapshot.cpu_pct),
                Style::default().fg(theme.body_color(body.smoothed_cpu, app.cpu_alert)),
            ),
            Span::styled("| ", Style::default().fg(theme.border)),
            Span::styled(
                format!(
                    "RAM {} ({:.1}%) ",
                    format_bytes(body.snapshot.mem_bytes),
                    body.snapshot.mem_pct
                ),
                Style::default().fg(theme.hud_fg),
            ),
        ];
        if app.group_children && body.child_count > 0 {
            let state = if body.collapsed {
                "collapsed"
            } else {
                "expanded"
            };
            spans.push(Span::styled(
                format!("| {} moons ({state})", body.child_count),
                Style::default().fg(theme.muted),
            ));
        }
        Line::from(spans)
    } else {
        Line::from(Span::styled(
            " TARGET: none (no matching processes)",
            Style::default().fg(theme.muted),
        ))
    };

    let hint_text = if app.inspector_focused {
        " [INSPECTOR] Up/Down/j:scroll  [:canvas  i:close  k:kill  ?:help  q:quit"
    } else {
        " Arrows/WASD:aim  Tab:hot  i:info  k:kill  p:pause  g:group  o:sort  c:collapse  /:filter  +/-:zoom  f:follow  ?:help  q:quit"
    };

    let lines = vec![
        target_line,
        Line::from(Span::styled(hint_text, Style::default().fg(theme.muted))),
    ];
    let p = Paragraph::new(lines).style(Style::default().bg(theme.hud_bg).fg(theme.hud_fg));
    frame.render_widget(p, area);
}

pub fn render_toast(
    frame: &mut Frame,
    canvas_area: Rect,
    msg: &str,
    is_error: bool,
    theme: &Theme,
) {
    let width = (msg.chars().count() as u16 + 4).min(canvas_area.width.saturating_sub(2));
    if width < 6 || canvas_area.height < 5 {
        return;
    }
    let area = Rect {
        x: canvas_area.x + canvas_area.width.saturating_sub(width + 1),
        y: canvas_area.y + canvas_area.height.saturating_sub(4),
        width,
        height: 3,
    };
    let fg = if is_error { theme.danger } else { theme.accent };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(fg));
    let p = Paragraph::new(Span::styled(
        format!(" {msg} "),
        Style::default().fg(fg).add_modifier(Modifier::BOLD),
    ))
    .block(block)
    .style(Style::default().bg(theme.hud_bg));

    frame.render_widget(Clear, area);
    frame.render_widget(p, area);
}
