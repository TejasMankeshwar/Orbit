use std::io;

use anyhow::Result;
use clap::Parser;
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use orbit_top::app::{self, AppState};
use orbit_top::cli::Cli;
use orbit_top::config::{build_runtime_config, load_file_config};
use orbit_top::demo;
use orbit_top::telemetry::inspector::spawn_inspector;
use orbit_top::telemetry::poller::spawn_poller;
use orbit_top::telemetry::SystemSnapshot;

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen);
        let _ = crossterm::execute!(stdout, crossterm::cursor::Show);
    }
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen);
        let _ = crossterm::execute!(stdout, crossterm::cursor::Show);
        default_hook(info);
    }));
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let (file_cfg, cfg_warning) = load_file_config();
    let config = build_runtime_config(cli, file_cfg)?;

    let inspector = spawn_inspector(config.demo);

    let (initial_snapshot, demo_handle, live_handle) = if config.demo {
        let handle = demo::spawn_demo_poller(config.interval_ms);
        let initial = demo::initial_snapshot();
        (initial, Some(handle), None)
    } else {
        let handle = spawn_poller(config.interval_ms, config.user.clone(), config.mine);
        let placeholder = SystemSnapshot {
            total_cpu_pct: 0.0,
            used_mem_bytes: 0,
            total_mem_bytes: 1,
            num_cores: 1,
            processes: Vec::new(),
        };
        (placeholder, None, Some(handle))
    };

    install_panic_hook();
    let _guard = TerminalGuard::enter()?;

    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut app = AppState::new(config, initial_snapshot, cfg_warning);

    let rx = if let Some(ref d) = demo_handle {
        &d.rx
    } else {
        &live_handle.as_ref().unwrap().rx
    };

    app::run(
        &mut terminal,
        &mut app,
        rx,
        &inspector,
        demo_handle.as_ref(),
    )?;

    drop(demo_handle);
    drop(live_handle);
    Ok(())
}
