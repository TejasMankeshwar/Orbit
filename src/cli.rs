use clap::{Parser, ValueEnum};
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortMode {
    #[default]
    Combined,
    Mem,
    Cpu,
    Io,
}

impl SortMode {
    pub fn next(self) -> Self {
        match self {
            SortMode::Combined => SortMode::Mem,
            SortMode::Mem => SortMode::Cpu,
            SortMode::Cpu => SortMode::Io,
            SortMode::Io => SortMode::Combined,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortMode::Combined => "combined",
            SortMode::Mem => "mem",
            SortMode::Cpu => "cpu",
            SortMode::Io => "io",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeName {
    #[default]
    Solar,
    Cyber,
    Nord,
    Mono,
}

impl ThemeName {
    pub fn label(self) -> &'static str {
        match self {
            ThemeName::Solar => "solar",
            ThemeName::Cyber => "cyber",
            ThemeName::Nord => "nord",
            ThemeName::Mono => "mono",
        }
    }
}

#[derive(Debug, Clone, Parser)]
#[command(
    name = "orbit",
    version,
    about = "Visual runaway-process hunting in a 60 FPS Braille gravity field."
)]
pub struct Cli {
    /// Primary gravity/ranking metric
    #[arg(short, long, value_enum)]
    pub sort: Option<SortMode>,

    /// Cluster child processes as orbiting moons around their parent process
    #[arg(short, long)]
    pub group_children: bool,

    /// Max number of bodies rendered (default: 60, max: 150)
    #[arg(short, long, value_parser = clap::value_parser!(usize))]
    pub limit: Option<usize>,

    /// Filter processes by name or command line regex
    #[arg(short, long)]
    pub filter: Option<String>,

    /// Show only processes owned by a specific username
    #[arg(short, long)]
    pub user: Option<String>,

    /// Shortcut to show only processes owned by current UID
    #[arg(long)]
    pub mine: bool,

    /// Telemetry polling interval in ms (default: 500, min: 100)
    #[arg(short, long)]
    pub interval: Option<u64>,

    /// Target render FPS (default: 60, range: 15..=60)
    #[arg(long)]
    pub fps: Option<u32>,

    /// CPU% threshold for runaway crimson glow (default: 80.0)
    #[arg(long)]
    pub cpu_alert: Option<f32>,

    /// RAM% threshold for heavy-planet aura (default: 15.0)
    #[arg(long)]
    pub mem_alert: Option<f32>,

    /// Color palette
    #[arg(long, value_enum)]
    pub theme: Option<ThemeName>,

    /// Run with deterministic synthetic processes for safe testing and demos
    #[arg(long)]
    pub demo: bool,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub sort: SortMode,
    pub group_children: bool,
    pub limit: usize,
    pub filter_pattern: Option<String>,
    pub filter_regex: Option<Regex>,
    pub user: Option<String>,
    pub mine: bool,
    pub interval_ms: u64,
    pub fps: u32,
    pub cpu_alert: f32,
    pub mem_alert: f32,
    pub theme: ThemeName,
    pub demo: bool,
}

impl RuntimeConfig {
    pub fn validate_limit(limit: usize) -> usize {
        limit.clamp(1, 150)
    }

    pub fn validate_interval(interval_ms: u64) -> u64 {
        interval_ms.max(100)
    }

    pub fn validate_fps(fps: u32) -> u32 {
        fps.clamp(15, 60)
    }
}
