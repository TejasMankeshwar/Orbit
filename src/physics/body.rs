use std::collections::VecDeque;

use crate::telemetry::ProcessSnapshot;

pub const MAX_WAKE_POINTS: usize = 5;
pub const MAX_HISTORY_SAMPLES: usize = 30;

#[derive(Debug, Clone)]
pub struct PhysicsBody {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub theta: f64,
    pub target_orbit_r: f64,
    pub radius: f64,
    pub target_radius: f64,
    pub smoothed_cpu: f32,
    pub smoothed_mem_pct: f32,
    pub wake: VecDeque<(f64, f64)>,
    pub cpu_history: VecDeque<u64>,
    pub mem_history: VecDeque<u64>,
    pub collapsed: bool,
    pub hidden_by_collapse: bool,
    pub child_count: usize,
    pub rank: usize,
    pub snapshot: ProcessSnapshot,
}

impl PhysicsBody {
    pub fn new(snapshot: ProcessSnapshot, theta: f64, target_orbit_r: f64, rank: usize) -> Self {
        let target_radius = compute_radius(snapshot.mem_mb());
        let x = target_orbit_r * theta.cos();
        let y = target_orbit_r * theta.sin();

        let mut cpu_history = VecDeque::with_capacity(MAX_HISTORY_SAMPLES);
        cpu_history.push_back(snapshot.cpu_pct.round().clamp(0.0, 100.0) as u64);

        let mut mem_history = VecDeque::with_capacity(MAX_HISTORY_SAMPLES);
        mem_history.push_back((snapshot.mem_pct * 10.0).round().clamp(0.0, 1000.0) as u64);

        Self {
            pid: snapshot.pid,
            ppid: snapshot.ppid,
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            theta,
            target_orbit_r,
            radius: target_radius,
            target_radius,
            smoothed_cpu: snapshot.cpu_pct,
            smoothed_mem_pct: snapshot.mem_pct,
            wake: VecDeque::with_capacity(MAX_WAKE_POINTS),
            cpu_history,
            mem_history,
            collapsed: false,
            hidden_by_collapse: false,
            child_count: 0,
            rank,
            snapshot,
        }
    }

    pub fn update_snapshot(&mut self, snapshot: ProcessSnapshot) {
        self.ppid = snapshot.ppid;
        self.target_radius = compute_radius(snapshot.mem_mb());

        if self.cpu_history.len() >= MAX_HISTORY_SAMPLES {
            self.cpu_history.pop_front();
        }
        self.cpu_history
            .push_back(snapshot.cpu_pct.round().clamp(0.0, 100.0) as u64);

        if self.mem_history.len() >= MAX_HISTORY_SAMPLES {
            self.mem_history.pop_front();
        }
        self.mem_history
            .push_back((snapshot.mem_pct * 10.0).round().clamp(0.0, 1000.0) as u64);

        self.snapshot = snapshot;
    }

    pub fn record_wake(&mut self) {
        if self.wake.len() >= MAX_WAKE_POINTS {
            self.wake.pop_front();
        }
        self.wake.push_back((self.x, self.y));
    }

    pub fn is_hot(&self, cpu_alert: f32) -> bool {
        self.smoothed_cpu >= cpu_alert
    }

    pub fn is_heavy(&self, mem_alert: f32) -> bool {
        self.smoothed_mem_pct >= mem_alert
    }
}

/// Planet radius scaled logarithmically from RSS in MB so bodies stay crisp and distinct.
pub fn compute_radius(rss_mb: f64) -> f64 {
    (1.2 + 1.05 * (1.0 + rss_mb.max(0.0) / 24.0).log2()).clamp(1.4, 8.2)
}

/// Angular velocity in radians/sec scaled by sqrt(CPU%).
pub fn compute_omega(cpu_pct: f64) -> f64 {
    0.08 + 0.045 * cpu_pct.max(0.0).sqrt()
}

/// Map normalized rank (0.0 = highest impact, 1.0 = lowest impact) to orbital ring radius.
pub fn target_ring_radius(normalized_rank: f64) -> f64 {
    let t = normalized_rank.clamp(0.0, 1.0);
    if t < 0.25 {
        // Inner ring: 28..48 (clear halo around the central core)
        28.0 + (t / 0.25) * 20.0
    } else if t < 0.65 {
        // Mid ring: 48..74
        48.0 + ((t - 0.25) / 0.40) * 26.0
    } else {
        // Outer belt: 74..94
        74.0 + ((t - 0.65) / 0.35) * 20.0
    }
}

/// Deterministic pseudo-random starting angle derived from PID so layout is stable.
pub fn initial_angle_for_pid(pid: u32) -> f64 {
    let mut x = pid.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    let frac = (x as f64) / (u32::MAX as f64);
    frac * std::f64::consts::TAU
}
