use clap::Parser;
use orbit_top::cli::{Cli, RuntimeConfig, SortMode, ThemeName};
use orbit_top::config::{build_runtime_config, FileConfig};
use orbit_top::demo;
use orbit_top::telemetry::inspector::parse_lsof_output;

#[test]
fn cli_parses_flags_and_demo_mode() {
    let cli = Cli::try_parse_from([
        "orbit",
        "--sort",
        "mem",
        "--group-children",
        "--limit",
        "40",
        "--fps",
        "30",
        "--theme",
        "cyber",
        "--demo",
    ])
    .expect("cli should parse");

    let cfg = build_runtime_config(cli, FileConfig::default()).expect("config should build");
    assert_eq!(cfg.sort, SortMode::Mem);
    assert!(cfg.group_children);
    assert_eq!(cfg.limit, 40);
    assert_eq!(cfg.fps, 30);
    assert_eq!(cfg.theme, ThemeName::Cyber);
    assert!(cfg.demo);
}

#[test]
fn cli_clamps_bounds() {
    assert_eq!(RuntimeConfig::validate_limit(0), 1);
    assert_eq!(RuntimeConfig::validate_limit(999), 150);
    assert_eq!(RuntimeConfig::validate_interval(10), 100);
    assert_eq!(RuntimeConfig::validate_fps(5), 15);
    assert_eq!(RuntimeConfig::validate_fps(144), 60);
}

#[test]
fn invalid_regex_returns_error() {
    let cli = Cli::try_parse_from(["orbit", "--filter", "[unclosed"]).unwrap();
    assert!(build_runtime_config(cli, FileConfig::default()).is_err());
}

#[test]
fn demo_snapshot_and_kill_work_safely() {
    let mut state = demo::DemoState::new();
    let snap = state.next_snapshot();
    assert!(snap
        .processes
        .iter()
        .any(|p| p.pid == 48212 && p.name == "python3"));
    assert!(snap
        .processes
        .iter()
        .any(|p| p.pid == 3100 && p.name == "Google Chrome"));

    assert!(!state.kill_pid(1));
    assert!(state.kill_pid(48212));
    let after = state.next_snapshot();
    assert!(!after.processes.iter().any(|p| p.pid == 48212));
}

#[test]
fn lsof_parser_extracts_ports_and_files() {
    let sample = "\
p48212
f3
tIPv4
n127.0.0.1:8000 (LISTEN)
f4
tIPv4
n10.0.0.2:51422->142.250.80.14:443 (ESTABLISHED)
f5
tREG
n/Users/tejas/ml/data.parquet
f6
tREG
n/System/Library/Frameworks/CoreFoundation
";
    let data = parse_lsof_output(48212, sample);
    assert_eq!(data.ports.len(), 2);
    assert_eq!(data.ports[0].state, "LISTEN");
    assert_eq!(data.ports[1].state, "ESTABLISHED");
    assert_eq!(data.files.len(), 2);
    // User paths prioritized over /System paths.
    assert!(data.files[0].starts_with("/Users/"));
}
