use std::f64::consts::TAU;

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::Span;
use ratatui::widgets::canvas::{Canvas, Context, Line, Points};
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

use crate::physics::body::PhysicsBody;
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
    let y_half = 108.0 / zoom;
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
    let max_label_chars = if area.width < 60 { 11 } else { 15 };

    let canvas = Canvas::default()
        .block(block)
        .marker(Marker::Braille)
        .x_bounds(x_bounds)
        .y_bounds(y_bounds)
        .paint(|ctx| {
            // 1. Subtle sparse orbital guide rings (radii 30, 58, 86) so they never fight planets.
            for &r in &[30.0, 58.0, 86.0] {
                draw_dotted_ring(ctx, 0.0, 0.0, r, 4.6, params.theme.ring_color);
            }

            // Central gravity core marker.
            draw_smooth_circle(ctx, 0.0, 0.0, 2.0, params.theme.core_color);
            ctx.draw(&Points {
                coords: &[(0.0, 0.0), (0.8, 0.0), (-0.8, 0.0), (0.0, 0.8), (0.0, -0.8)],
                color: params.theme.core_color,
            });

            // 2. Sparse dotted parent-child tethers (when clustering is active).
            if params.group_children {
                for &pid in &visible_pids {
                    let Some(body) = params.engine.bodies.get(&pid) else {
                        continue;
                    };
                    if let Some(ppid) = body.ppid {
                        if ppid != pid {
                            if let Some(parent) = params.engine.bodies.get(&ppid) {
                                if !parent.hidden_by_collapse && !parent.collapsed {
                                    draw_dotted_tether(
                                        ctx,
                                        parent.x,
                                        parent.y,
                                        body.x,
                                        body.y,
                                        params.theme.tether_color,
                                    );
                                }
                            }
                        }
                    }
                }
            }

            // 3. Draw non-selected planets first so selected body & reticle win cell color priority.
            for &pid in &visible_pids {
                if Some(pid) == params.selected_pid {
                    continue;
                }
                if let Some(body) = params.engine.bodies.get(&pid) {
                    draw_body(ctx, body, params, pulse);
                }
            }

            // 4. Draw selected planet + crisp animated corner reticle on top.
            if let Some(sel_pid) = params.selected_pid {
                if let Some(body) = params.engine.bodies.get(&sel_pid) {
                    draw_body(ctx, body, params, pulse);

                    let pad = body.radius + 3.2 + (pulse * 0.4).max(0.0);
                    let corner = (pad * 0.40).max(2.0);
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

            // 5. Supernova particles.
            for p in &params.particles.particles {
                let color = params.theme.particle_color(p.life);
                ctx.print(
                    p.x,
                    p.y,
                    Span::styled(p.glyph.to_string(), Style::default().fg(color)),
                );
            }

            // 6. Smart non-overlapping labels (selected, alert bodies, top 5 ranked, collapsed parents).
            let mut placed: Vec<LabelRect> = Vec::new();
            // Reserve a small zone around the central core so labels don't cover it.
            placed.push(LabelRect {
                x1: -6.0,
                y1: -5.0,
                x2: 6.0,
                y2: 5.0,
            });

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
                        clean_name(&body.snapshot.name, max_label_chars),
                        body.child_count
                    )
                } else if is_hot {
                    format!(
                        "[!] {} ({:.0}%)",
                        clean_name(&body.snapshot.name, max_label_chars),
                        body.smoothed_cpu
                    )
                } else {
                    clean_name(&body.snapshot.name, max_label_chars)
                };

                let lw = text.chars().count() as f64 * units_per_col;
                let lh = units_per_row * 1.3;

                // Try placing label to the right first, then above, then left, then below.
                let offsets = [
                    (body.x + body.radius + 2.2, body.y),
                    (body.x - lw * 0.5, body.y + body.radius + 2.6),
                    (body.x - body.radius - 2.2 - lw, body.y),
                    (body.x - lw * 0.5, body.y - body.radius - 3.0),
                ];

                let mut chosen: Option<(f64, f64, LabelRect)> = None;
                for (ox, oy) in offsets {
                    let rect = LabelRect {
                        x1: ox - units_per_col * 0.5,
                        y1: oy - lh * 0.5,
                        x2: ox + lw + units_per_col * 0.5,
                        y2: oy + lh * 0.5,
                    };
                    let in_bounds = ox >= x_bounds[0] + units_per_col
                        && ox + lw <= x_bounds[1] - units_per_col
                        && oy >= y_bounds[0] + lh
                        && oy <= y_bounds[1] - lh;
                    if !in_bounds {
                        continue;
                    }
                    let collides = !is_sel && placed.iter().any(|p| p.overlaps(&rect));
                    if !collides {
                        chosen = Some((ox, oy, rect));
                        break;
                    }
                }

                let Some((lx, ly, rect)) = chosen else {
                    continue;
                };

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

fn draw_body(ctx: &mut Context<'_>, body: &PhysicsBody, params: &CanvasParams<'_>, pulse: f64) {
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
        let halo_r = body.radius + 2.6 + pulse * 1.1;
        draw_dotted_ring(
            ctx,
            body.x,
            body.y,
            halo_r.max(body.radius + 1.2),
            1.6,
            params.theme.cpu_alert,
        );
    } else if is_heavy {
        // Distinct double-ring aura for heavy RAM bodies.
        draw_dotted_ring(
            ctx,
            body.x,
            body.y,
            body.radius + 2.2,
            1.8,
            params.theme.mem_aura,
        );
    }

    // Smooth high-density outer circle for crisp round planets at any radius.
    draw_smooth_circle(ctx, body.x, body.y, body.radius, color);

    // Solid center pip so even tiny planets read clearly as round dots.
    if body.radius >= 3.2 {
        draw_filled_disc(ctx, body.x, body.y, (body.radius * 0.42).min(2.2), color);
    } else {
        ctx.draw(&Points {
            coords: &[(body.x, body.y)],
            color,
        });
    }
}

fn draw_smooth_circle(ctx: &mut Context<'_>, cx: f64, cy: f64, radius: f64, color: Color) {
    let circumference = TAU * radius;
    let steps = ((circumference * 1.4).ceil() as usize).clamp(16, 120);
    let mut coords = Vec::with_capacity(steps);
    for i in 0..steps {
        let angle = (i as f64 / steps as f64) * TAU;
        coords.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
    }
    ctx.draw(&Points {
        coords: &coords,
        color,
    });
}

fn draw_filled_disc(ctx: &mut Context<'_>, cx: f64, cy: f64, radius: f64, color: Color) {
    let mut coords = Vec::new();
    coords.push((cx, cy));
    let rings = (radius.ceil() as usize).clamp(1, 3);
    for r_idx in 1..=rings {
        let r = radius * (r_idx as f64 / rings as f64);
        let steps = ((TAU * r * 1.6).ceil() as usize).clamp(8, 24);
        for i in 0..steps {
            let angle = (i as f64 / steps as f64) * TAU;
            coords.push((cx + r * angle.cos(), cy + r * angle.sin()));
        }
    }
    ctx.draw(&Points {
        coords: &coords,
        color,
    });
}

fn draw_dotted_ring(
    ctx: &mut Context<'_>,
    cx: f64,
    cy: f64,
    radius: f64,
    dot_spacing: f64,
    color: Color,
) {
    let circumference = TAU * radius;
    let steps = ((circumference / dot_spacing).round() as usize).clamp(12, 160);
    let mut coords = Vec::with_capacity(steps);
    for i in 0..steps {
        let angle = (i as f64 / steps as f64) * TAU;
        coords.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
    }
    ctx.draw(&Points {
        coords: &coords,
        color,
    });
}

fn draw_dotted_tether(ctx: &mut Context<'_>, x1: f64, y1: f64, x2: f64, y2: f64, color: Color) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 4.0 {
        return;
    }
    let steps = ((dist / 3.4).round() as usize).clamp(2, 24);
    let mut coords = Vec::with_capacity(steps);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        coords.push((x1 + dx * t, y1 + dy * t));
    }
    ctx.draw(&Points {
        coords: &coords,
        color,
    });
}

fn clean_name(name: &str, max_chars: usize) -> String {
    let trimmed = name
        .replace(" Helper (Renderer)", "")
        .replace(" Helper (GPU)", "")
        .replace(" Helper (Plugin)", "")
        .replace(" Helper", "");
    let base = trimmed.split(" (").next().unwrap_or(&trimmed);
    if base.chars().count() <= max_chars {
        base.to_string()
    } else {
        let mut s: String = base.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}
