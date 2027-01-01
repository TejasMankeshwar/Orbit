use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Sparkline, Wrap};
use ratatui::Frame;

use crate::app::AppState;
use crate::telemetry::{format_bytes, format_uptime};

pub fn render_inspector_panel(frame: &mut Frame, area: Rect, app: &AppState) {
    let theme = &app.theme;
    let border_color = if app.inspector_focused {
        theme.accent
    } else {
        theme.border
    };

    let Some(body) = app.selected_pid.and_then(|pid| app.engine.bodies.get(&pid)) else {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border_color))
            .title(" INSPECTOR ");
        let p = Paragraph::new("Select a process body to inspect.")
            .style(Style::default().fg(theme.muted))
            .block(block);
        frame.render_widget(p, area);
        return;
    };

    let title = if app.inspector_focused {
        format!(" INSPECTOR [PID {}] [FOCUSED] ", body.pid)
    } else {
        format!(" INSPECTOR [PID {}] ", body.pid)
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 6 || inner.width < 12 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4), // Metadata
            Constraint::Length(2), // CPU sparkline
            Constraint::Length(2), // RAM sparkline
            Constraint::Length(3), // CMD
            Constraint::Min(3),    // Open Ports & Files (scrollable)
        ])
        .split(inner);

    let parent_label = match body.ppid {
        Some(ppid) => {
            if let Some(parent) = app.engine.bodies.get(&ppid) {
                format!("{ppid} ({})", parent.snapshot.name)
            } else {
                ppid.to_string()
            }
        }
        None => "-".to_string(),
    };

    let meta_lines = vec![
        Line::from(vec![
            Span::styled("Name:  ", Style::default().fg(theme.muted)),
            Span::styled(
                &body.snapshot.name,
                Style::default()
                    .fg(theme.label_selected)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("User:  ", Style::default().fg(theme.muted)),
            Span::styled(&body.snapshot.user, Style::default().fg(theme.hud_fg)),
        ]),
        Line::from(vec![
            Span::styled("State: ", Style::default().fg(theme.muted)),
            Span::styled(
                format!(
                    "{} ({})",
                    body.snapshot.status,
                    format_uptime(body.snapshot.uptime_secs)
                ),
                Style::default().fg(theme.hud_fg),
            ),
        ]),
        Line::from(vec![
            Span::styled("PPID:  ", Style::default().fg(theme.muted)),
            Span::styled(parent_label, Style::default().fg(theme.hud_fg)),
        ]),
    ];
    frame.render_widget(Paragraph::new(meta_lines), chunks[0]);

    // CPU sparkline
    let cpu_data: Vec<u64> = body.cpu_history.iter().copied().collect();
    let cpu_spark_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(chunks[1]);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("CPU:   ", Style::default().fg(theme.muted)),
            Span::styled(
                format!("{:5.1}%", body.snapshot.cpu_pct),
                Style::default().fg(theme.body_color(body.smoothed_cpu, app.cpu_alert)),
            ),
        ])),
        cpu_spark_chunks[0],
    );
    frame.render_widget(
        Sparkline::default()
            .data(&cpu_data)
            .max(100)
            .style(Style::default().fg(theme.body_color(body.smoothed_cpu, app.cpu_alert))),
        cpu_spark_chunks[1],
    );

    // RAM sparkline
    let mem_data: Vec<u64> = body.mem_history.iter().copied().collect();
    let mem_spark_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(chunks[2]);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("RAM:   ", Style::default().fg(theme.muted)),
            Span::styled(
                format!(
                    "{} ({:.1}%)",
                    format_bytes(body.snapshot.mem_bytes),
                    body.snapshot.mem_pct
                ),
                Style::default().fg(theme.mem_aura),
            ),
        ])),
        mem_spark_chunks[0],
    );
    frame.render_widget(
        Sparkline::default()
            .data(&mem_data)
            .max(1000)
            .style(Style::default().fg(theme.mem_aura)),
        mem_spark_chunks[1],
    );

    // Command line
    let cmd_lines = vec![
        Line::from(Span::styled("CMD:", Style::default().fg(theme.muted))),
        Line::from(Span::styled(
            &body.snapshot.cmd,
            Style::default().fg(theme.hud_fg),
        )),
    ];
    frame.render_widget(
        Paragraph::new(cmd_lines).wrap(Wrap { trim: true }),
        chunks[3],
    );

    // Open ports & files
    let mut detail_lines: Vec<Line> = Vec::new();
    match &app.inspect_data {
        Some(data) if data.pid == body.pid => {
            if data.permission_denied {
                detail_lines.push(Line::from(Span::styled(
                    "Restricted process (run with sudo to inspect ports/files).",
                    Style::default().fg(theme.muted),
                )));
            } else if let Some(ref err) = data.error {
                detail_lines.push(Line::from(Span::styled(
                    format!("Inspector note: {err}"),
                    Style::default().fg(theme.muted),
                )));
            } else {
                detail_lines.push(Line::from(Span::styled(
                    format!("OPEN PORTS ({}):", data.ports.len()),
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                )));
                if data.ports.is_empty() {
                    detail_lines.push(Line::from(Span::styled(
                        "  (none)",
                        Style::default().fg(theme.muted),
                    )));
                } else {
                    for port in &data.ports {
                        let line = if port.remote_addr == "*" {
                            format!("  {} {} {}", port.proto, port.local_addr, port.state)
                        } else {
                            format!(
                                "  {} {} -> {} {}",
                                port.proto, port.local_addr, port.remote_addr, port.state
                            )
                        };
                        detail_lines.push(Line::from(Span::styled(
                            line,
                            Style::default().fg(theme.hud_fg),
                        )));
                    }
                }
                detail_lines.push(Line::from(""));
                detail_lines.push(Line::from(Span::styled(
                    format!("OPEN FILES ({}):", data.files.len()),
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                )));
                if data.files.is_empty() {
                    detail_lines.push(Line::from(Span::styled(
                        "  (none)",
                        Style::default().fg(theme.muted),
                    )));
                } else {
                    for file in &data.files {
                        detail_lines.push(Line::from(Span::styled(
                            format!("  {file}"),
                            Style::default().fg(theme.label_normal),
                        )));
                    }
                }
            }
        }
        _ => {
            detail_lines.push(Line::from(Span::styled(
                "Loading open ports & files...",
                Style::default().fg(theme.muted),
            )));
        }
    }

    let scroll = app
        .inspector_scroll
        .min(detail_lines.len().saturating_sub(1) as u16);
    let details = Paragraph::new(detail_lines)
        .scroll((scroll, 0))
        .wrap(Wrap { trim: false });
    frame.render_widget(details, chunks[4]);
}
