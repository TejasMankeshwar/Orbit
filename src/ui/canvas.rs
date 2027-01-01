use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::Span;
use ratatui::widgets::canvas::{Canvas, Circle, Line, Points};
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

use crate::physics::engine::PhysicsEngine;
use crate::physics::particles::ParticleSystem;
use crate::ui::theme::Theme;

pub struct CanvasParams<'a> {
    pub engine: &'a PhysicsEngine,
    pub particles: &'a ParticleSystem,
    pub theme: &'a Theme,
    pub selected_pid: Option<u32>,
    pub group_children: bool,
    pub cpu_alert: f32,
    pub mem_alert: f32,
    pub zoom: f64,
    pub camera_follow: bool,
    pub paused: bool,
}

#[derive(Clone, Copy)]
struct LabelRect {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl LabelRect {
    fn overlaps(&self, other: &LabelRect) -> bool {
        self.x1 < other.x2 && self.x2 > other.x1 && self.y1 < other.y2 && self.y2 > other.y1
    }
}

pub fn render_gravity_canvas(frame: &mut Frame, area: Rect, params: &CanvasParams<'_>) {
    if area.width < 4 || area.height < 4 {
        return;
    }

    let inner_w = area.width.saturating_sub(2).max(1) as f64;
    let inner_h = area.height.saturating_sub(2).max(1) as f64;

    // Aspect-ratio correction: terminal cells are roughly 2:1 (height:width).
    let zoom = params.zoom.clamp(0.4, 3.0);
    let y_half = 100.0 / zoom;
    let x_half = y_half * (inner_w / inner_h) * 0.5;

    let (cam_x, cam_y) = if params.camera_follow {
        params
            .selected_pid
            .and_then(|pid| params.engine.bodies.get(&pid))
            .map(|b| (b.x, b.y))
            .unwrap_or((0.0, 0.0))
    } else {
        (0.0, 0.0)
    };

    let x_bounds = [cam_x - x_half, cam_x + x_half];
    let y_bounds = [cam_y - y_half, cam_y + y_half];

    let title = if params.paused {
        " ORBIT FIELD [PAUSED] "
    } else if params.camera_follow {
        " ORBIT FIELD [FOLLOW] "
    } else {
        " ORBIT FIELD "
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(params.theme.border))
        .title(Span::styled(
            title,
            Style::default()
                .fg(params.theme.accent)
                .add_modifier(Modifier::BOLD),
        ));

    let visible_pids = params.engine.visible_ordered_pids(params.group_children);
    let pulse = params.engine.pulse_phase.sin();
    let units_per_col = (x_bounds[1] - x_bounds[0]) / inner_w;
    let units_per_row = (y_bounds[1] - y_bounds[0]) / inner_h;

    let canvas = Canvas::default()
        .block(block)
        .marker(Marker::Braille)
        .x_bounds(x_bounds)
        .y_bounds(y_bounds)
        .paint(|ctx| {
            // 1. Concentric orbital guide rings (radii 28, 56, 84) + central gravity core.
            for &r in &[28.0, 56.0, 84.0] {
                ctx.draw(&Circle {
                    x: 0.0,
                    y: 0.0,
                    radius: r,
                    color: params.theme.ring_color,
                });
            }
            ctx.draw(&Circle {
                x: 0.0,
                y: 0.0,
                radius: 1.6,
                color: params.theme.core_color,
            });
            ctx.draw(&Points {
                coords: &[(0.0, 0.0), (0.5, 0.0), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)],
                color: params.theme.core_color,
            });

            // 2. Parent-child dotted tethers (when clustering is active).
            if params.group_children {
                for &pid in &visible_pids {
                    let Some(body) = params.engine.bodies.get(&pid) else {
                        continue;
                    };
                    if let Some(ppid) = body.ppid {
                        if ppid != pid {
                            if let Some(parent) = params.engine.bodies.get(&ppid) {
                                if !parent.hidden_by_collapse && !parent.collapsed {
                                    ctx.draw(&Line {
                                        x1: parent.x,
                                        y1: parent.y,
                                        x2: body.x,
                                        y2: body.y,
                                        color: params.theme.tether_color,
                                    });
                                }
                            }
                        }
                    }
                }
            }

            // 3. Draw CPU wakes, planet bodies, and runaway/RAM auras.
            for &pid in &visible_pids {
                let Some(body) = params.engine.bodies.get(&pid) else {
                    continue;
                };
                let color = params.theme.body_color(body.smoothed_cpu, params.cpu_alert);
                let is_hot = body.is_hot(params.cpu_alert);
                let is_heavy = body.is_heavy(params.mem_alert);

                // Motion wake for active processes (CPU >= 15%).
                if body.smoothed_cpu >= 15.0 && body.wake.len() >= 2 {
                    let coords: Vec<(f64, f64)> = body.wake.iter().copied().collect();
                    ctx.draw(&Points {
                        coords: &coords,
                        color,
                    });
                }

                // Pulsing outer halo for runaway CPU processes.
                if is_hot {
                    let halo_r = body.radius + 2.4 + pulse * 1.1;
                    ctx.draw(&Circle {
                        x: body.x,
                        y: body.y,
                        radius: halo_r.max(body.radius + 1.0),
                        color: params.theme.cpu_alert,
                    });
                } else if is_heavy {
                    // Double-ring aura for heavy RAM bodies.
                    ctx.draw(&Circle {
                        x: body.x,
                        y: body.y,
                        radius: body.radius + 1.8,
                        color: params.theme.mem_aura,
                    });
                }

                // Outer disc outline.
                ctx.draw(&Circle {
                    x: body.x,
                    y: body.y,
                    radius: body.radius,
                    color,
                });

                // Inner ring for larger planets so RAM mass reads clearly at a glance.
                if body.radius >= 4.2 {
                    ctx.draw(&Circle {
                        x: body.x,
                        y: body.y,
                        radius: body.radius * 0.52,
                        color,
                    });
                }
                ctx.draw(&Points {
                    coords: &[(body.x, body.y)],
                    color,
                });
            }

            // 4. Supernova particles.
            for p in &params.particles.particles {
                let color = params.theme.particle_color(p.life);
                ctx.print(
                    p.x,
                    p.y,
                    Span::styled(p.glyph.to_string(), Style::default().fg(color)),
                );
            }

            // 5. Animated corner reticle [ + ] around selected body.
            if let Some(sel_pid) = params.selected_pid {
                if let Some(body) = params.engine.bodies.get(&sel_pid) {
                    let pad = body.radius + 2.6 + (pulse * 0.4).max(0.0);
                    let corner = (pad * 0.42).max(1.8);
                    let c = params.theme.reticle;
                    let (bx, by) = (body.x, body.y);

                    // Top-left corner
                    ctx.draw(&Line {
                        x1: bx - pad,
                        y1: by + pad,
                        x2: bx - pad + corner,
                        y2: by + pad,
                        color: c,
                    });
                    ctx.draw(&Line {
                        x1: bx - pad,
                        y1: by + pad,
                        x2: bx - pad,
                        y2: by + pad - corner,
                        color: c,
                    });
                    // Top-right corner
                    ctx.draw(&Line {
                        x1: bx + pad,
                        y1: by + pad,
                        x2: bx + pad - corner,
                        y2: by + pad,
                        color: c,
                    });
                    ctx.draw(&Line {
                        x1: bx + pad,
                        y1: by + pad,
                        x2: bx + pad,
                        y2: by + pad - corner,
                        color: c,
                    });
                    // Bottom-left corner
                    ctx.draw(&Line {
                        x1: bx - pad,
                        y1: by - pad,
                        x2: bx - pad + corner,
                        y2: by - pad,
                        color: c,
                    });
                    ctx.draw(&Line {
                        x1: bx - pad,
                        y1: by - pad,
                        x2: bx - pad,
                        y2: by - pad + corner,
                        color: c,
                    });
                    // Bottom-right corner
                    ctx.draw(&Line {
                        x1: bx + pad,
                        y1: by - pad,
                        x2: bx + pad - corner,
                        y2: by - pad,
                        color: c,
                    });
                    ctx.draw(&Line {
                        x1: bx + pad,
                        y1: by - pad,
                        x2: bx + pad,
                        y2: by - pad + corner,
                        color: c,
                    });
                }
            }

            // 6. Smart non-overlapping labels (selected, alert bodies, top 5 ranked, collapsed parents).
            let mut placed: Vec<LabelRect> = Vec::new();
            let mut label_candidates: Vec<u32> = Vec::new();

            if let Some(sel) = params.selected_pid {
                if params.engine.bodies.contains_key(&sel) {
                    label_candidates.push(sel);
                }
            }
            for &pid in &visible_pids {
                if Some(pid) == params.selected_pid {
                    continue;
                }
                if let Some(b) = params.engine.bodies.get(&pid) {
                    if b.is_hot(params.cpu_alert)
                        || b.is_heavy(params.mem_alert)
                        || b.rank < 5
                        || (params.group_children && b.collapsed && b.child_count > 0)
                    {
                        label_candidates.push(pid);
                    }
                }
            }

            for pid in label_candidates {
                let Some(body) = params.engine.bodies.get(&pid) else {
                    continue;
                };
                let is_sel = Some(pid) == params.selected_pid;
                let is_hot = body.is_hot(params.cpu_alert);
                let text = if params.group_children && body.collapsed && body.child_count > 0 {
                    format!(
                        "{} (+{})",
                        short_name(&body.snapshot.name),
                        body.child_count
                    )
                } else if is_hot {
                    format!(
                        "[!] {} ({:.0}%)",
                        short_name(&body.snapshot.name),
                        body.smoothed_cpu
                    )
                } else {
                    short_name(&body.snapshot.name)
                };

                let lx = body.x + body.radius + 1.5;
                let ly = body.y + body.radius * 0.5;
                let lw = text.chars().count() as f64 * units_per_col;
                let lh = units_per_row * 1.1;

                let rect = LabelRect {
                    x1: lx,
                    y1: ly - lh * 0.5,
                    x2: lx + lw,
                    y2: ly + lh * 0.5,
                };

                // Always show selected label; avoid overlap for others.
                let collides = !is_sel && placed.iter().any(|p| p.overlaps(&rect));
                if collides {
                    continue;
                }

                // Clip offscreen labels cleanly.
                if lx > x_bounds[1] - lw * 0.3
                    || lx < x_bounds[0]
                    || ly > y_bounds[1]
                    || ly < y_bounds[0]
                {
                    continue;
                }

                let style = if is_hot {
                    Style::default()
                        .fg(params.theme.cpu_alert)
                        .add_modifier(Modifier::BOLD)
                } else if is_sel {
                    Style::default()
                        .fg(params.theme.label_selected)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(params.theme.label_normal)
                };

                ctx.print(lx, ly, Span::styled(text, style));
                placed.push(rect);
            }
        });

    frame.render_widget(canvas, area);
}

fn short_name(name: &str) -> String {
    const MAX: usize = 16;
    if name.chars().count() <= MAX {
        name.to_string()
    } else {
        let mut s: String = name.chars().take(MAX - 1).collect();
        s.push('…');
        s
    }
}
