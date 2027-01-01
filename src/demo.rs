use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::telemetry::{InspectData, PortEntry, ProcessSnapshot, SystemSnapshot};

pub struct DemoState {
    killed_pids: HashSet<u32>,
    tick: u64,
}

impl DemoState {
    pub fn new() -> Self {
        Self {
            killed_pids: HashSet::new(),
            tick: 0,
        }
    }

    pub fn kill_pid(&mut self, pid: u32) -> bool {
        if pid <= 1 {
            return false;
        }
        self.killed_pids.insert(pid)
    }

    pub fn next_snapshot(&mut self) -> SystemSnapshot {
        self.tick = self.tick.wrapping_add(1);
        let t = self.tick as f64 * 0.35;

        let total_mem: u64 = 16 * 1024 * 1024 * 1024;
        let mut procs = build_demo_processes(t);
        procs.retain(|p| !self.killed_pids.contains(&p.pid));

        let used_mem: u64 = procs.iter().map(|p| p.mem_bytes).sum();
        let sum_cpu: f32 = procs.iter().map(|p| p.cpu_pct).sum();
        let num_cores = 8usize;
        let total_cpu_pct = (sum_cpu / num_cores as f32).clamp(0.0, 100.0);

        SystemSnapshot {
            total_cpu_pct,
            used_mem_bytes: used_mem.min(total_mem),
            total_mem_bytes: total_mem,
            num_cores,
            processes: procs,
        }
    }
}

impl Default for DemoState {
    fn default() -> Self {
        Self::new()
    }
}

pub struct DemoPollerHandle {
    pub rx: Receiver<SystemSnapshot>,
    pub state: Arc<Mutex<DemoState>>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl DemoPollerHandle {
    pub fn kill_pid(&self, pid: u32) -> bool {
        self.state
            .lock()
            .map(|mut s| s.kill_pid(pid))
            .unwrap_or(false)
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for DemoPollerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn spawn_demo_poller(interval_ms: u64) -> DemoPollerHandle {
    let (tx, rx) = sync_channel::<SystemSnapshot>(1);
    let state = Arc::new(Mutex::new(DemoState::new()));
    let state_clone = Arc::clone(&state);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);

    let join = thread::Builder::new()
        .name("orbit-demo".to_string())
        .spawn(move || {
            run_demo_loop(tx, state_clone, stop_clone, interval_ms);
        })
        .expect("failed to spawn demo telemetry thread");

    DemoPollerHandle {
        rx,
        state,
        stop,
        join: Some(join),
    }
}

fn run_demo_loop(
    tx: SyncSender<SystemSnapshot>,
    state: Arc<Mutex<DemoState>>,
    stop: Arc<AtomicBool>,
    interval_ms: u64,
) {
    let interval = Duration::from_millis(interval_ms.max(100));
    while !stop.load(Ordering::Relaxed) {
        if let Ok(mut st) = state.lock() {
            let snap = st.next_snapshot();
            let _ = tx.try_send(snap);
        }
        let mut remaining = interval;
        while !remaining.is_zero() && !stop.load(Ordering::Relaxed) {
            let slice = remaining.min(Duration::from_millis(50));
            thread::sleep(slice);
            remaining = remaining.saturating_sub(slice);
        }
    }
}

pub fn initial_snapshot() -> SystemSnapshot {
    let mut state = DemoState::new();
    state.next_snapshot()
}

fn mb(m: f64) -> u64 {
    (m * 1024.0 * 1024.0) as u64
}

fn build_demo_processes(t: f64) -> Vec<ProcessSnapshot> {
    let total_mem = 16.0 * 1024.0;
    let make = |pid: u32,
                ppid: Option<u32>,
                name: &str,
                cmd: &str,
                user: &str,
                cpu_pct: f32,
                mem_mb: f64,
                io_bytes_per_sec: u64,
                status: &str,
                uptime_secs: u64| ProcessSnapshot {
        pid,
        ppid,
        name: name.to_string(),
        cmd: cmd.to_string(),
        user: user.to_string(),
        cpu_pct: cpu_pct.max(0.0),
        mem_bytes: mb(mem_mb),
        mem_pct: ((mem_mb / total_mem) * 100.0) as f32,
        io_bytes_per_sec,
        status: status.to_string(),
        uptime_secs,
    };

    let mut list = Vec::with_capacity(60);

    // Runaway ML training worker (crimson halo + fast orbit)
    let py_cpu = 96.2 + (t * 1.4).sin() as f32 * 4.2;
    let py_ram = 3280.0 + (t * 0.6).sin() * 90.0;
    list.push(make(
        48212,
        Some(48100),
        "python3",
        "python3 train.py --epochs 50 --bs 64",
        "tejas",
        py_cpu,
        py_ram,
        14_200_000,
        "Running",
        862,
    ));

    // Heavy LLM server
    list.push(make(
        10442,
        Some(1),
        "ollama",
        "ollama serve --host 127.0.0.1:11434",
        "tejas",
        12.4 + (t * 0.9).cos() as f32 * 3.5,
        5530.0,
        3_100_000,
        "Sleeping",
        4120,
    ));

    // FastAPI server
    list.push(make(
        22810,
        Some(48100),
        "uvicorn",
        "uvicorn api:app --reload --port 8000",
        "tejas",
        18.6 + (t * 1.1).sin() as f32 * 4.0,
        340.0,
        850_000,
        "Running",
        1290,
    ));

    // Google Chrome parent + 12 renderer moons (~4.1 GB combined)
    list.push(make(
        3100,
        Some(1),
        "Google Chrome",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "tejas",
        14.2 + (t * 0.7).sin() as f32 * 2.5,
        890.0,
        1_250_000,
        "Running",
        9340,
    ));
    for i in 1..=12u32 {
        let tab_cpu =
            1.2 + ((t + i as f64 * 0.7).sin().abs() as f32) * if i % 4 == 0 { 16.0 } else { 3.5 };
        let tab_ram = 180.0 + (i as f64 * 17.0);
        list.push(make(
            3100 + i * 7,
            Some(3100),
            "Chrome Helper",
            &format!("Google Chrome Helper (Renderer) --tab={i}"),
            "tejas",
            tab_cpu,
            tab_ram,
            120_000,
            "Sleeping",
            9300 - i as u64 * 180,
        ));
    }

    // Code Helper parent + 6 child workers
    list.push(make(
        7200,
        Some(1),
        "Code Helper",
        "Visual Studio Code --type=extensionHost",
        "tejas",
        9.4 + (t * 0.5).cos() as f32 * 2.0,
        740.0,
        420_000,
        "Running",
        5420,
    ));
    for i in 1..=6u32 {
        list.push(make(
            7200 + i * 11,
            Some(7200),
            "rust-analyzer",
            &format!("Code Helper (Worker {i})"),
            "tejas",
            1.5 + (i as f32) * 0.8 + (t * 0.8 + i as f64).sin().abs() as f32 * 2.0,
            120.0 + i as f64 * 38.0,
            60_000,
            "Sleeping",
            5400 - i as u64 * 90,
        ));
    }

    // Core shell / infra / daemons
    let daemons: &[(&str, &str, &str, f32, f64, u64)] = &[
        (
            "Docker",
            "com.docker.backend --autostart",
            "tejas",
            6.2,
            620.0,
            900_000,
        ),
        (
            "postgres",
            "postgres -D /usr/local/var/postgres",
            "postgres",
            2.8,
            280.0,
            310_000,
        ),
        (
            "redis-server",
            "redis-server 127.0.0.1:6379",
            "tejas",
            1.1,
            48.0,
            45_000,
        ),
        ("zsh", "-zsh", "tejas", 0.4, 18.0, 2_000),
        ("tmux", "tmux new-session -s dev", "tejas", 0.2, 24.0, 1_000),
        (
            "WindowServer",
            "/System/Library/PrivateFrameworks/SkyLight.framework/WindowServer",
            "root",
            11.4,
            410.0,
            0,
        ),
        (
            "Finder",
            "/System/Library/CoreServices/Finder.app",
            "tejas",
            0.8,
            132.0,
            12_000,
        ),
        ("Spotlight", "mds_stores", "root", 3.6, 195.0, 640_000),
        ("cargo", "cargo watch -x test", "tejas", 0.7, 94.0, 88_000),
        (
            "node",
            "node vite dev --port 5173",
            "tejas",
            2.4,
            210.0,
            52_000,
        ),
        ("nginx", "nginx: master process", "root", 0.3, 36.0, 18_000),
        ("sshd", "sshd: /usr/sbin/sshd -D", "root", 0.1, 14.0, 0),
        ("cron", "/usr/sbin/cron", "root", 0.0, 6.0, 0),
        ("cfprefsd", "cfprefsd agent", "tejas", 0.1, 16.0, 0),
        ("launchd", "/sbin/launchd", "root", 0.3, 32.0, 0),
        ("coreaudiod", "/usr/sbin/coreaudiod", "root", 1.8, 44.0, 0),
        (
            "mDNSResponder",
            "/usr/sbin/mDNSResponder",
            "root",
            0.2,
            22.0,
            0,
        ),
        ("syslogd", "/usr/sbin/syslogd", "root", 0.1, 12.0, 0),
        ("trustd", "trustd --agent", "tejas", 0.2, 28.0, 0),
        ("distnoted", "distnoted agent", "tejas", 0.0, 9.0, 0),
        (
            "git-daemon",
            "git daemon --reuseaddr",
            "tejas",
            0.1,
            19.0,
            4_000,
        ),
        (
            "watchman",
            "watchman --foreground",
            "tejas",
            0.5,
            64.0,
            22_000,
        ),
        ("esbuild", "esbuild --service", "tejas", 0.9, 78.0, 15_000),
        ("nvim", "nvim src/main.rs", "tejas", 0.6, 52.0, 9_000),
        ("htop-old", "htop", "tejas", 1.4, 26.0, 0),
        (
            "jupyter",
            "jupyter-lab --no-browser",
            "tejas",
            0.8,
            165.0,
            14_000,
        ),
        ("minio", "minio server /data", "tejas", 0.4, 142.0, 280_000),
        ("grafana", "grafana-server", "tejas", 0.7, 118.0, 32_000),
        (
            "prometheus",
            "prometheus --config.file=prom.yml",
            "tejas",
            1.2,
            156.0,
            190_000,
        ),
        (
            "caddy",
            "caddy run --config Caddyfile",
            "tejas",
            0.5,
            48.0,
            24_000,
        ),
        (
            "tailscaled",
            "tailscaled --state=mem:",
            "root",
            0.4,
            58.0,
            16_000,
        ),
        (
            "syncthing",
            "syncthing serve --no-browser",
            "tejas",
            0.6,
            84.0,
            41_000,
        ),
        ("rg", "rg --files .", "tejas", 0.2, 15.0, 35_000),
        ("fswatch", "fswatch -o src/", "tejas", 0.1, 11.0, 0),
        ("gpg-agent", "gpg-agent --daemon", "tejas", 0.0, 8.0, 0),
    ];

    for (idx, &(name, cmd, user, cpu, ram, io)) in daemons.iter().enumerate() {
        let pid = if name == "launchd" {
            1
        } else if name == "zsh" {
            48100
        } else {
            900 + idx as u32 * 13
        };
        let ppid = if pid == 1 {
            None
        } else if name == "cargo" || name == "nvim" {
            Some(48100)
        } else {
            Some(1)
        };
        let jitter = ((t * 0.4 + idx as f64).sin() as f32) * 0.3;
        list.push(make(
            pid,
            ppid,
            name,
            cmd,
            user,
            (cpu + jitter).max(0.0),
            ram,
            io,
            if cpu > 4.0 { "Running" } else { "Sleeping" },
            600 + idx as u64 * 240,
        ));
    }

    list
}

pub fn mock_inspect(pid: u32) -> InspectData {
    match pid {
        48212 => InspectData {
            pid,
            ports: vec![
                PortEntry {
                    proto: "TCP".to_string(),
                    local_addr: "127.0.0.1:8000".to_string(),
                    remote_addr: "*".to_string(),
                    state: "LISTEN".to_string(),
                },
                PortEntry {
                    proto: "TCP".to_string(),
                    local_addr: "10.0.1.42:51422".to_string(),
                    remote_addr: "142.250.80.14:443".to_string(),
                    state: "ESTABLISHED".to_string(),
                },
            ],
            files: vec![
                "/Users/tejas/ml/data.parquet".to_string(),
                "/Users/tejas/ml/train.log".to_string(),
                "/Users/tejas/ml/checkpoints/epoch_12.pt".to_string(),
                "/Users/tejas/ml/configs/model.yaml".to_string(),
                "/tmp/torch_cache_48212.bin".to_string(),
            ],
            permission_denied: false,
            error: None,
        },
        10442 => InspectData {
            pid,
            ports: vec![PortEntry {
                proto: "TCP".to_string(),
                local_addr: "127.0.0.1:11434".to_string(),
                remote_addr: "*".to_string(),
                state: "LISTEN".to_string(),
            }],
            files: vec![
                "/Users/tejas/.ollama/models/blobs/sha256-q4_k_m".to_string(),
                "/Users/tejas/.ollama/logs/server.log".to_string(),
            ],
            permission_denied: false,
            error: None,
        },
        22810 => InspectData {
            pid,
            ports: vec![PortEntry {
                proto: "TCP".to_string(),
                local_addr: "0.0.0.0:8000".to_string(),
                remote_addr: "*".to_string(),
                state: "LISTEN".to_string(),
            }],
            files: vec![
                "/Users/tejas/api/main.py".to_string(),
                "/Users/tejas/api/access.log".to_string(),
            ],
            permission_denied: false,
            error: None,
        },
        1 => InspectData {
            pid,
            ports: Vec::new(),
            files: Vec::new(),
            permission_denied: true,
            error: None,
        },
        _ => InspectData {
            pid,
            ports: vec![PortEntry {
                proto: "TCP".to_string(),
                local_addr: format!("127.0.0.1:{}", 3000 + (pid % 5000)),
                remote_addr: "*".to_string(),
                state: "LISTEN".to_string(),
            }],
            files: vec![
                format!("/Users/tejas/.cache/orbit/proc_{pid}.lock"),
                format!("/var/log/proc_{pid}.log"),
            ],
            permission_denied: false,
            error: None,
        },
    }
}
