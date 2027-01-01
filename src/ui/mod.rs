pub mod canvas;
pub mod hud;
pub mod inspector_panel;
pub mod modal;
pub mod theme;

use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{AppState, InputMode};
use crate::ui::canvas::{render_gravity_canvas, CanvasParams};
use crate::ui::hud::{render_bottom_bar, render_toast, render_top_bar};
use crate::ui::inspector_panel::render_inspector_panel;
use crate::ui::modal::{render_help_modal, render_kill_modal};

const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 18;

pub fn render_app(frame: &mut Frame, app: &AppState) {
    let area = frame.area();
    let theme = &app.theme;

    // Small terminal guard.
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let msg = vec![
            Line::from(""),
            Line::from(Span::styled(
                "Resize terminal to at least 60x18 for orbit.",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                format!("Current size: {}x{}", area.width, area.height),
                Style::default().fg(theme.muted),
            )),
        ];
        let p = Paragraph::new(msg).alignment(Alignment::Center);
        let centered = Rect {
            x: area.x,
            y: area.y + area.height.saturating_sub(3) / 2,
            width: area.width,
            height: 3.min(area.height),
        };
        frame.render_widget(p, centered);
        return;
    }

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(area);

    render_top_bar(frame, vertical[0], app);

    if app.inspector_open {
        let drawer_width = ((vertical[1].width as f32 * 0.38).round() as u16).clamp(34, 52);
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(24), Constraint::Length(drawer_width)])
            .split(vertical[1]);

        render_gravity_canvas(
            frame,
            horizontal[0],
            &CanvasParams {
                engine: &app.engine,
                particles: &app.particles,
                theme,
                selected_pid: app.selected_pid,
                group_children: app.group_children,
                cpu_alert: app.cpu_alert,
                mem_alert: app.mem_alert,
                zoom: app.zoom,
                camera_follow: app.camera_follow,
                paused: app.paused,
            },
        );
        render_inspector_panel(frame, horizontal[1], app);
    } else {
        render_gravity_canvas(
            frame,
            vertical[1],
            &CanvasParams {
                engine: &app.engine,
                particles: &app.particles,
                theme,
                selected_pid: app.selected_pid,
                group_children: app.group_children,
                cpu_alert: app.cpu_alert,
                mem_alert: app.mem_alert,
                zoom: app.zoom,
                camera_follow: app.camera_follow,
                paused: app.paused,
            },
        );
    }

    render_bottom_bar(frame, vertical[2], app);

    // Status toast overlay near bottom-right of canvas.
    if let Some((msg, is_error)) = app.active_toast() {
        render_toast(frame, vertical[1], msg, is_error, theme);
    }

    // Modal overlays.
    match app.input_mode {
        InputMode::KillConfirm => render_kill_modal(frame, area, app),
        InputMode::Help => render_help_modal(frame, area, theme),
        _ => {}
    }
}
