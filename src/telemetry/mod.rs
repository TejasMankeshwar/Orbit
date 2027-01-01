pub mod inspector;
pub mod poller;

use crate::cli::SortMode;

#[derive(Debug, Clone)]
pub struct ProcessSnapshot {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub name: String,
    pub cmd: String,
    pub user: String,
    /// Per-core CPU% (0.0 .. 100.0 * num_cores)
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    /// Percentage of total system RAM (0.0 .. 100.0)
    pub mem_pct: f32,
    pub io_bytes_per_sec: u64,
    pub status: String,
    pub uptime_secs: u64,
}

impl ProcessSnapshot {
    pub fn mem_mb(&self) -> f64 {
        self.mem_bytes as f64 / (1024.0 * 1024.0)
    }

    pub fn metric_score(&self, sort: SortMode) -> f64 {
        let cpu_norm = (self.cpu_pct as f64 / 100.0).clamp(0.0, 4.0);
        let mem_norm = (self.mem_pct as f64 / 25.0).clamp(0.0, 4.0);
        let io_norm = ((self.io_bytes_per_sec as f64) / (10.0 * 1024.0 * 1024.0)).clamp(0.0, 4.0);

        match sort {
            SortMode::Combined => 0.48 * cpu_norm + 0.42 * mem_norm + 0.10 * io_norm,
            SortMode::Mem => mem_norm + 0.001 * cpu_norm,
            SortMode::Cpu => cpu_norm + 0.001 * mem_norm,
            SortMode::Io => io_norm + 0.01 * cpu_norm + 0.001 * mem_norm,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    /// System-wide normalized CPU% (0.0 .. 100.0)
    pub total_cpu_pct: f32,
    pub used_mem_bytes: u64,
    pub total_mem_bytes: u64,
    pub num_cores: usize,
    pub processes: Vec<ProcessSnapshot>,
}

#[derive(Debug, Clone)]
pub struct PortEntry {
    pub proto: String,
    pub local_addr: String,
    pub remote_addr: String,
    pub state: String,
}

#[derive(Debug, Clone)]
pub struct InspectData {
    pub pid: u32,
    pub ports: Vec<PortEntry>,
    pub files: Vec<String>,
    pub permission_denied: bool,
    pub error: Option<String>,
}

impl InspectData {
    pub fn empty(pid: u32) -> Self {
        Self {
            pid,
            ports: Vec::new(),
            files: Vec::new(),
            permission_denied: false,
            error: None,
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let s = secs % 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins:02}m")
    } else if mins > 0 {
        format!("{mins}m {s:02}s")
    } else {
        format!("{s}s")
    }
}
