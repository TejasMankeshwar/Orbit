use std::path::PathBuf;

use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;

use crate::cli::{Cli, RuntimeConfig, SortMode, ThemeName};

#[derive(Debug, Default, Deserialize)]
pub struct FileConfig {
    pub sort: Option<SortMode>,
    pub group_children: Option<bool>,
    pub limit: Option<usize>,
    pub interval_ms: Option<u64>,
    pub fps: Option<u32>,
    pub cpu_alert: Option<f32>,
    pub mem_alert: Option<f32>,
    pub theme: Option<ThemeName>,
}

pub fn config_path() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return Some(PathBuf::from(xdg).join("orbit").join("config.toml"));
        }
    }
    let home = std::env::var("HOME").ok()?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("orbit")
            .join("config.toml"),
    )
}

pub fn load_file_config() -> (FileConfig, Option<String>) {
    let Some(path) = config_path() else {
        return (FileConfig::default(), None);
    };
    if !path.exists() {
        return (FileConfig::default(), None);
    }
    match std::fs::read_to_string(&path) {
        Ok(content) => match toml::from_str::<FileConfig>(&content) {
            Ok(cfg) => (cfg, None),
            Err(err) => (
                FileConfig::default(),
                Some(format!("Config parse warning ({}): {err}", path.display())),
            ),
        },
        Err(err) => (
            FileConfig::default(),
            Some(format!("Config read warning ({}): {err}", path.display())),
        ),
    }
}

pub fn build_runtime_config(cli: Cli, file_cfg: FileConfig) -> Result<RuntimeConfig> {
    let filter_regex = match &cli.filter {
        Some(pattern) if !pattern.is_empty() => {
            let re = Regex::new(pattern)
                .with_context(|| format!("Invalid filter regex: '{pattern}'"))?;
            Some(re)
        }
        _ => None,
    };

    let filter_pattern = cli.filter.filter(|s| !s.is_empty());

    Ok(RuntimeConfig {
        sort: cli.sort.or(file_cfg.sort).unwrap_or_default(),
        group_children: cli.group_children || file_cfg.group_children.unwrap_or(false),
        limit: RuntimeConfig::validate_limit(cli.limit.or(file_cfg.limit).unwrap_or(60)),
        filter_pattern,
        filter_regex,
        user: cli.user,
        mine: cli.mine,
        interval_ms: RuntimeConfig::validate_interval(
            cli.interval.or(file_cfg.interval_ms).unwrap_or(500),
        ),
        fps: RuntimeConfig::validate_fps(cli.fps.or(file_cfg.fps).unwrap_or(60)),
        cpu_alert: cli
            .cpu_alert
            .or(file_cfg.cpu_alert)
            .unwrap_or(80.0)
            .max(1.0),
        mem_alert: cli
            .mem_alert
            .or(file_cfg.mem_alert)
            .unwrap_or(15.0)
            .max(0.5),
        theme: cli.theme.or(file_cfg.theme).unwrap_or_default(),
        demo: cli.demo,
    })
}
