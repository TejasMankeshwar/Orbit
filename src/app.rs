use std::io;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use regex::Regex;

use crate::actions::killer::{send_signal, KillOutcome, SignalKind};
use crate::cli::{RuntimeConfig, SortMode};
use crate::demo::DemoPollerHandle;
use crate::physics::engine::PhysicsEngine;
use crate::physics::particles::ParticleSystem;
use crate::telemetry::inspector::InspectorHandle;
use crate::telemetry::{InspectData, SystemSnapshot};
use crate::ui::render_app;
use crate::ui::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Filter,
    KillConfirm,
    Help,
}

pub struct AppState {
    pub sort: SortMode,
    pub group_children: bool,
    pub limit: usize,
    pub filter_regex: Option<Regex>,
    pub filter_input: String,
    pub cpu_alert: f32,
    pub mem_alert: f32,
    pub fps: u32,
    pub demo: bool,
    pub theme: Theme,

    pub engine: PhysicsEngine,
    pub particles: ParticleSystem,
    pub last_system: SystemSnapshot,

    pub selected_pid: Option<u32>,
    pub paused: bool,
    pub zoom: f64,
    pub camera_follow: bool,

    pub inspector_open: bool,
    pub inspector_focused: bool,
    pub inspector_scroll: u16,
    pub inspect_data: Option<InspectData>,

    pub input_mode: InputMode,
    pub should_quit: bool,

    toast: Option<(String, bool, Instant)>,
}

impl AppState {
    pub fn new(
        config: RuntimeConfig,
        initial_snapshot: SystemSnapshot,
        warning: Option<String>,
    ) -> Self {
        let mut engine = PhysicsEngine::new();
        engine.apply_snapshot(
            &initial_snapshot,
            config.sort,
            config.limit,
            config.filter_regex.as_ref(),
        );
        let selected_pid = engine
            .visible_ordered_pids(config.group_children)
            .into_iter()
            .next();

        let toast = warning.map(|w| (w, true, Instant::now() + Duration::from_secs(4)));

        Self {
            sort: config.sort,
            group_children: config.group_children,
            limit: config.limit,
            filter_input: config.filter_pattern.unwrap_or_default(),
            filter_regex: config.filter_regex,
            cpu_alert: config.cpu_alert,
            mem_alert: config.mem_alert,
            fps: config.fps,
            demo: config.demo,
            theme: Theme::from_name(config.theme),
            engine,
            particles: ParticleSystem::new(),
            last_system: initial_snapshot,
            selected_pid,
            paused: false,
            zoom: 1.0,
            camera_follow: false,
            inspector_open: false,
            inspector_focused: false,
            inspector_scroll: 0,
            inspect_data: None,
            input_mode: InputMode::Normal,
            should_quit: false,
            toast,
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some((
            msg.into(),
            is_error,
            Instant::now() + Duration::from_secs(3),
        ));
    }

    pub fn active_toast(&self) -> Option<(&str, bool)> {
        if let Some((ref msg, is_error, expires)) = self.toast {
            if Instant::now() < expires {
                return Some((msg.as_str(), is_error));
            }
        }
        None
    }

    pub fn apply_snapshot(&mut self, snapshot: SystemSnapshot, inspector: &InspectorHandle) {
        let prev_pos = self
            .selected_pid
            .and_then(|pid| self.engine.bodies.get(&pid))
            .map(|b| (b.x, b.y));
        let prev_pid = self.selected_pid;

        self.engine
            .apply_snapshot(&snapshot, self.sort, self.limit, self.filter_regex.as_ref());
        self.last_system = snapshot;

        // Maintain stable selection across ticks; fallback to nearest body if PID exited.
        let visible = self.engine.visible_ordered_pids(self.group_children);
        if let Some(pid) = self.selected_pid {
            if !visible.contains(&pid) {
                self.selected_pid = if let Some((x, y)) = prev_pos {
                    self.engine.nearest_body(x, y, self.group_children)
                } else {
                    visible.first().copied()
                };
            }
        } else {
            self.selected_pid = visible.first().copied();
        }

        if self.inspector_open && self.selected_pid != prev_pid {
            self.inspector_scroll = 0;
            self.inspect_data = None;
            if let Some(pid) = self.selected_pid {
                inspector.request(pid);
            }
        }
    }

    pub fn cycle_hot(&mut self, forward: bool, inspector: &InspectorHandle) {
        let visible = self.engine.visible_ordered_pids(self.group_children);
        if visible.is_empty() {
            self.selected_pid = None;
            return;
        }
        let next_idx = match self
            .selected_pid
            .and_then(|pid| visible.iter().position(|&p| p == pid))
        {
            Some(idx) => {
                if forward {
                    (idx + 1) % visible.len()
                } else {
                    (idx + visible.len() - 1) % visible.len()
                }
            }
            None => 0,
        };
        self.select_pid(visible[next_idx], inspector);
    }

    pub fn select_pid(&mut self, pid: u32, inspector: &InspectorHandle) {
        if self.selected_pid != Some(pid) {
            self.selected_pid = Some(pid);
            self.inspector_scroll = 0;
            if self.inspector_open {
                self.inspect_data = None;
                inspector.request(pid);
            }
        }
    }

    pub fn handle_key(
        &mut self,
        key: KeyEvent,
        inspector: &InspectorHandle,
        demo_handle: Option<&DemoPollerHandle>,
    ) {
        if key.kind == KeyEventKind::Release {
            return;
        }

        // Ctrl+C always quits immediately.
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        match self.input_mode {
            InputMode::Filter => self.handle_filter_key(key, inspector),
            InputMode::KillConfirm => self.handle_kill_key(key, demo_handle, inspector),
            InputMode::Help => {
                if matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
                ) {
                    self.input_mode = InputMode::Normal;
                }
            }
            InputMode::Normal => self.handle_normal_key(key, inspector),
        }
    }

    fn handle_filter_key(&mut self, key: KeyEvent, inspector: &InspectorHandle) {
        match key.code {
            KeyCode::Esc => {
                self.filter_input.clear();
                self.filter_regex = None;
                self.input_mode = InputMode::Normal;
                let snap = self.last_system.clone();
                self.apply_snapshot(snap, inspector);
                self.set_toast("Filter cleared", false);
            }
            KeyCode::Enter => {
                let pattern = self.filter_input.trim().to_string();
                if pattern.is_empty() {
                    self.filter_regex = None;
                    self.input_mode = InputMode::Normal;
                    let snap = self.last_system.clone();
                    self.apply_snapshot(snap, inspector);
                } else {
                    match Regex::new(&format!("(?i){pattern}")) {
                        Ok(re) => {
                            self.filter_regex = Some(re);
                            self.input_mode = InputMode::Normal;
                            let snap = self.last_system.clone();
                            self.apply_snapshot(snap, inspector);
                            self.set_toast(format!("Filter: /{pattern}/"), false);
                        }
                        Err(err) => {
                            self.set_toast(format!("Invalid regex: {err}"), true);
                        }
                    }
                }
            }
            KeyCode::Backspace => {
                self.filter_input.pop();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filter_input.push(c);
            }
            _ => {}
        }
    }

    fn handle_kill_key(
        &mut self,
        key: KeyEvent,
        demo_handle: Option<&DemoPollerHandle>,
        inspector: &InspectorHandle,
    ) {
        match key.code {
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                self.input_mode = InputMode::Normal;
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.execute_kill(SignalKind::Term, demo_handle, inspector);
                self.input_mode = InputMode::Normal;
            }
            KeyCode::Char('K') => {
                self.execute_kill(SignalKind::Kill, demo_handle, inspector);
                self.input_mode = InputMode::Normal;
            }
            _ => {}
        }
    }

    fn execute_kill(
        &mut self,
        signal: SignalKind,
        demo_handle: Option<&DemoPollerHandle>,
        inspector: &InspectorHandle,
    ) {
        let Some(pid) = self.selected_pid else {
            return;
        };
        let proc_name = self
            .engine
            .bodies
            .get(&pid)
            .map(|b| b.snapshot.name.clone())
            .unwrap_or_else(|| "process".to_string());

        if let Some(demo) = demo_handle {
            if pid <= 1 {
                self.set_toast(format!("Refusing to kill protected PID {pid}"), true);
                return;
            }
            if demo.kill_pid(pid) {
                if let Some((x, y)) = self.engine.remove_body(pid) {
                    self.particles.spawn_supernova(x, y);
                    self.selected_pid = self.engine.nearest_body(x, y, self.group_children);
                }
                self.last_system.processes.retain(|p| p.pid != pid);
                if self.inspector_open {
                    self.inspect_data = None;
                    if let Some(new_pid) = self.selected_pid {
                        inspector.request(new_pid);
                    }
                }
                self.set_toast(
                    format!("Sent {} to PID {pid} ({proc_name})", signal.name()),
                    false,
                );
            } else {
                self.set_toast(format!("Process PID {pid} already exited"), false);
            }
            return;
        }

        match send_signal(pid, signal) {
            KillOutcome::Sent { sig_name, pid } => {
                if let Some((x, y)) = self.engine.remove_body(pid) {
                    self.particles.spawn_supernova(x, y);
                    self.selected_pid = self.engine.nearest_body(x, y, self.group_children);
                }
                if self.inspector_open {
                    self.inspect_data = None;
                    if let Some(new_pid) = self.selected_pid {
                        inspector.request(new_pid);
                    }
                }
                self.set_toast(format!("Sent {sig_name} to PID {pid} ({proc_name})"), false);
            }
            KillOutcome::ProtectedPid(pid) => {
                self.set_toast(format!("Refusing to kill protected PID {pid}"), true);
            }
            KillOutcome::PermissionDenied(_) => {
                self.set_toast("Permission denied (try sudo)", true);
            }
            KillOutcome::AlreadyExited(_) => {
                self.set_toast("Process already exited", false);
            }
            KillOutcome::Failed(msg) => {
                self.set_toast(msg, true);
            }
        }
    }

    fn handle_normal_key(&mut self, key: KeyEvent, inspector: &InspectorHandle) {
        // When Inspector Drawer is focused, Up/Down/j scroll lists and [ returns to canvas.
        if self.inspector_focused {
            match key.code {
                KeyCode::Up => {
                    self.inspector_scroll = self.inspector_scroll.saturating_sub(1);
                    return;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.inspector_scroll = self.inspector_scroll.saturating_add(1);
                    return;
                }
                KeyCode::Char('[') | KeyCode::Esc => {
                    self.inspector_focused = false;
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Char('q') => {
                self.should_quit = true;
            }
            KeyCode::Char('?') => {
                self.input_mode = InputMode::Help;
            }
            KeyCode::Char('p') | KeyCode::Char(' ') => {
                self.paused = !self.paused;
                self.set_toast(
                    if self.paused {
                        "Physics paused"
                    } else {
                        "Physics resumed"
                    },
                    false,
                );
            }
            KeyCode::Char('g') => {
                self.group_children = !self.group_children;
                self.set_toast(
                    if self.group_children {
                        "Child clustering ON"
                    } else {
                        "Child clustering OFF"
                    },
                    false,
                );
            }
            KeyCode::Char('o') => {
                self.sort = self.sort.next();
                self.engine.recompute_ranking(self.sort);
                self.set_toast(format!("Sort mode: {}", self.sort.label()), false);
            }
            KeyCode::Char('c') => {
                if let Some(pid) = self.selected_pid {
                    match self.engine.toggle_collapse(pid, self.group_children) {
                        Some(true) => self.set_toast("Moons collapsed", false),
                        Some(false) => self.set_toast("Moons expanded", false),
                        None => self.set_toast("No child moons on selected body", false),
                    }
                }
            }
            KeyCode::Char('/') => {
                self.input_mode = InputMode::Filter;
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.zoom = (self.zoom * 1.18).min(3.0);
                self.set_toast(format!("Zoom: {:.2}x", self.zoom), false);
            }
            KeyCode::Char('-') => {
                self.zoom = (self.zoom / 1.18).max(0.4);
                self.set_toast(format!("Zoom: {:.2}x", self.zoom), false);
            }
            KeyCode::Char('0') => {
                self.zoom = 1.0;
                self.set_toast("Zoom reset (1.00x)", false);
            }
            KeyCode::Char('f') => {
                self.camera_follow = !self.camera_follow;
                self.set_toast(
                    if self.camera_follow {
                        "Camera follow ON"
                    } else {
                        "Camera follow OFF"
                    },
                    false,
                );
            }
            KeyCode::Char('i') | KeyCode::Enter => {
                self.inspector_open = !self.inspector_open;
                if self.inspector_open {
                    self.inspector_scroll = 0;
                    self.inspect_data = None;
                    if let Some(pid) = self.selected_pid {
                        inspector.request(pid);
                    }
                } else {
                    self.inspector_focused = false;
                }
            }
            KeyCode::Char(']') => {
                if self.inspector_open {
                    self.inspector_focused = true;
                }
            }
            KeyCode::Char('[') => {
                self.inspector_focused = false;
            }
            KeyCode::Char('k') => {
                if self.selected_pid.is_some() {
                    self.input_mode = InputMode::KillConfirm;
                }
            }
            KeyCode::Tab => {
                self.cycle_hot(true, inspector);
            }
            KeyCode::BackTab => {
                self.cycle_hot(false, inspector);
            }
            // Directional cone targeting: Arrow keys + WASD (no Shift+HJKL).
            KeyCode::Up | KeyCode::Char('w') => self.move_target(0.0, 1.0, inspector),
            KeyCode::Down | KeyCode::Char('s') => self.move_target(0.0, -1.0, inspector),
            KeyCode::Left | KeyCode::Char('a') => self.move_target(-1.0, 0.0, inspector),
            KeyCode::Right | KeyCode::Char('d') => self.move_target(1.0, 0.0, inspector),
            _ => {}
        }
    }

    fn move_target(&mut self, dx: f64, dy: f64, inspector: &InspectorHandle) {
        if let Some(sel) = self.selected_pid {
            if let Some(next_pid) = self
                .engine
                .find_in_direction(sel, dx, dy, self.group_children)
            {
                self.select_pid(next_pid, inspector);
            }
        } else if let Some(first) = self
            .engine
            .visible_ordered_pids(self.group_children)
            .into_iter()
            .next()
        {
            self.select_pid(first, inspector);
        }
    }
}

pub fn run(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut AppState,
    telemetry_rx: &Receiver<SystemSnapshot>,
    inspector: &InspectorHandle,
    demo_handle: Option<&DemoPollerHandle>,
) -> Result<()> {
    let frame_duration = Duration::from_secs_f64(1.0 / app.fps.clamp(15, 60) as f64);
    let mut last_frame = Instant::now();

    while !app.should_quit {
        let frame_start = Instant::now();
        let dt = frame_start
            .duration_since(last_frame)
            .as_secs_f64()
            .clamp(0.001, 0.05);
        last_frame = frame_start;

        // Drain telemetry snapshots (keep the freshest).
        let mut latest_snap = None;
        while let Ok(snap) = telemetry_rx.try_recv() {
            latest_snap = Some(snap);
        }
        if let Some(snap) = latest_snap {
            app.apply_snapshot(snap, inspector);
        }

        // Drain inspector results (ignore stale PID responses).
        while let Ok(data) = inspector.res_rx.try_recv() {
            if app.inspector_open && Some(data.pid) == app.selected_pid {
                app.inspect_data = Some(data);
            }
        }

        // Handle input events without blocking past the frame budget.
        let poll_timeout = frame_duration.saturating_sub(frame_start.elapsed());
        if event::poll(poll_timeout)? {
            while {
                if let Event::Key(key) = event::read()? {
                    app.handle_key(key, inspector, demo_handle);
                }
                !app.should_quit && event::poll(Duration::ZERO)?
            } {}
        }

        if app.should_quit {
            break;
        }

        app.engine.step(dt, app.group_children, app.paused);
        app.particles.step(dt);

        terminal.draw(|frame| render_app(frame, app))?;

        let elapsed = frame_start.elapsed();
        if elapsed < frame_duration {
            std::thread::sleep(frame_duration - elapsed);
        }
    }

    Ok(())
}
