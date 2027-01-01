use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use regex::Regex;

use crate::cli::SortMode;
use crate::physics::body::{initial_angle_for_pid, target_ring_radius, PhysicsBody};
use crate::telemetry::SystemSnapshot;

const SPRING_K: f64 = 2.6;
const DAMPING: f64 = 0.86;
const MAX_SPEED: f64 = 90.0;
const REPULSION_K: f64 = 28.0;
const REPULSION_PADDING: f64 = 4.2;
const CORE_EXCLUSION_R: f64 = 16.0;
const LERP_DURATION_SECS: f64 = 0.30;

#[derive(Debug, Default)]
pub struct PhysicsEngine {
    pub bodies: HashMap<u32, PhysicsBody>,
    pub ordered_pids: Vec<u32>,
    pub collapsed_parents: HashSet<u32>,
    pub wake_accum: f64,
    pub pulse_phase: f64,
}

impl PhysicsEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply_snapshot(
        &mut self,
        snapshot: &SystemSnapshot,
        sort: SortMode,
        limit: usize,
        filter: Option<&Regex>,
    ) {
        let mut filtered: Vec<_> = snapshot
            .processes
            .iter()
            .filter(|p| match filter {
                Some(re) => re.is_match(&p.name) || re.is_match(&p.cmd),
                None => true,
            })
            .cloned()
            .collect();

        // Deterministic sort descending by active metric, tie-breaking by PID ascending.
        filtered.sort_by(|a, b| {
            let sa = a.metric_score(sort);
            let sb = b.metric_score(sort);
            sb.partial_cmp(&sa)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.pid.cmp(&b.pid))
        });

        filtered.truncate(limit.clamp(1, 150));

        let total = filtered.len().max(1);
        let active_pids: HashSet<u32> = filtered.iter().map(|p| p.pid).collect();
        self.bodies.retain(|pid, _| active_pids.contains(pid));
        self.ordered_pids.clear();

        for (rank, proc_snap) in filtered.into_iter().enumerate() {
            let normalized = if total <= 1 {
                0.0
            } else {
                rank as f64 / (total - 1) as f64
            };
            let target_r = target_ring_radius(normalized);
            let pid = proc_snap.pid;
            self.ordered_pids.push(pid);

            if let Some(body) = self.bodies.get_mut(&pid) {
                body.rank = rank;
                body.target_orbit_r = target_r;
                body.collapsed = self.collapsed_parents.contains(&pid);
                body.update_snapshot(proc_snap);
            } else {
                let theta = initial_angle_for_pid(pid);
                let mut body = PhysicsBody::new(proc_snap, theta, target_r, rank);
                body.collapsed = self.collapsed_parents.contains(&pid);
                self.bodies.insert(pid, body);
            }
        }

        // Recompute child counts & collapsed visibility.
        let mut child_counts: HashMap<u32, usize> = HashMap::new();
        for body in self.bodies.values() {
            if let Some(ppid) = body.ppid {
                if ppid != body.pid && self.bodies.contains_key(&ppid) {
                    *child_counts.entry(ppid).or_insert(0) += 1;
                }
            }
        }

        let parent_map: HashMap<u32, Option<u32>> =
            self.bodies.iter().map(|(&id, b)| (id, b.ppid)).collect();

        for body in self.bodies.values_mut() {
            body.child_count = child_counts.get(&body.pid).copied().unwrap_or(0);
            body.hidden_by_collapse =
                is_hidden_by_ancestor(body.pid, &parent_map, &self.collapsed_parents);
        }
    }

    pub fn recompute_ranking(&mut self, sort: SortMode) {
        let mut pids: Vec<(u32, f64)> = self
            .bodies
            .values()
            .map(|b| (b.pid, b.snapshot.metric_score(sort)))
            .collect();
        pids.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });

        let total = pids.len().max(1);
        self.ordered_pids.clear();
        for (rank, (pid, _)) in pids.into_iter().enumerate() {
            let normalized = if total <= 1 {
                0.0
            } else {
                rank as f64 / (total - 1) as f64
            };
            self.ordered_pids.push(pid);
            if let Some(body) = self.bodies.get_mut(&pid) {
                body.rank = rank;
                body.target_orbit_r = target_ring_radius(normalized);
            }
        }
    }

    pub fn toggle_collapse(&mut self, pid: u32, group_children: bool) -> Option<bool> {
        let child_count = self.bodies.get(&pid)?.child_count;
        if child_count == 0 {
            return None;
        }
        let now_collapsed = if self.collapsed_parents.contains(&pid) {
            self.collapsed_parents.remove(&pid);
            false
        } else {
            self.collapsed_parents.insert(pid);
            true
        };
        if let Some(b) = self.bodies.get_mut(&pid) {
            b.collapsed = now_collapsed;
        }
        if group_children {
            let parent_map: HashMap<u32, Option<u32>> =
                self.bodies.iter().map(|(&id, b)| (id, b.ppid)).collect();
            for body in self.bodies.values_mut() {
                body.hidden_by_collapse =
                    is_hidden_by_ancestor(body.pid, &parent_map, &self.collapsed_parents);
            }
        }
        Some(now_collapsed)
    }

    pub fn remove_body(&mut self, pid: u32) -> Option<(f64, f64)> {
        let pos = self.bodies.remove(&pid).map(|b| (b.x, b.y));
        self.ordered_pids.retain(|&p| p != pid);
        self.collapsed_parents.remove(&pid);
        pos
    }

    pub fn step(&mut self, dt: f64, group_children: bool, paused: bool) {
        let dt = dt.clamp(0.001, 0.05);
        self.pulse_phase = (self.pulse_phase + dt * 5.2) % TAU;

        if paused {
            return;
        }

        let lerp_alpha = (dt / LERP_DURATION_SECS).clamp(0.0, 1.0);

        // Snapshot positions & parent radii for clustering and repulsion.
        let mut parent_info: HashMap<u32, (f64, f64, f64)> =
            HashMap::with_capacity(self.bodies.len());
        let mut sibling_index: HashMap<u32, (usize, usize)> = HashMap::new();

        if group_children {
            let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
            for pid in &self.ordered_pids {
                if let Some(b) = self.bodies.get(pid) {
                    parent_info.insert(b.pid, (b.x, b.y, b.radius));
                    if let Some(ppid) = b.ppid {
                        if ppid != b.pid && self.bodies.contains_key(&ppid) {
                            children_by_parent.entry(ppid).or_default().push(b.pid);
                        }
                    }
                }
            }
            for kids in children_by_parent.values() {
                let count = kids.len().max(1);
                for (idx, &kid_pid) in kids.iter().enumerate() {
                    sibling_index.insert(kid_pid, (idx, count));
                }
            }
        }

        // Collect visible body positions for pairwise repulsion.
        let visible_pids: Vec<u32> = self
            .ordered_pids
            .iter()
            .copied()
            .filter(|pid| {
                self.bodies
                    .get(pid)
                    .map(|b| !(group_children && b.hidden_by_collapse))
                    .unwrap_or(false)
            })
            .collect();

        let snap_pos: Vec<(u32, f64, f64, f64)> = visible_pids
            .iter()
            .filter_map(|&pid| self.bodies.get(&pid).map(|b| (pid, b.x, b.y, b.radius)))
            .collect();

        // Compute pairwise repulsion forces.
        let mut repulsion: HashMap<u32, (f64, f64)> = HashMap::with_capacity(snap_pos.len());
        for i in 0..snap_pos.len() {
            let (pid_i, xi, yi, ri) = snap_pos[i];
            for &(pid_j, xj, yj, rj) in &snap_pos[i + 1..] {
                let dx = xi - xj;
                let dy = yi - yj;
                let dist_sq = dx * dx + dy * dy;
                let min_dist = ri + rj + REPULSION_PADDING;
                if dist_sq < min_dist * min_dist {
                    let dist = dist_sq.sqrt().max(0.1);
                    let overlap = min_dist - dist;
                    let force = overlap * REPULSION_K;
                    let fx = (dx / dist) * force;
                    let fy = (dy / dist) * force;
                    let ei = repulsion.entry(pid_i).or_insert((0.0, 0.0));
                    ei.0 += fx;
                    ei.1 += fy;
                    let ej = repulsion.entry(pid_j).or_insert((0.0, 0.0));
                    ej.0 -= fx;
                    ej.1 -= fy;
                }
            }
        }

        self.wake_accum += dt;
        let record_wake = self.wake_accum >= 0.06;
        if record_wake {
            self.wake_accum = 0.0;
        }

        for pid in &visible_pids {
            let Some(body) = self.bodies.get_mut(pid) else {
                continue;
            };

            // Smooth metric & radius interpolation.
            body.radius += (body.target_radius - body.radius) * lerp_alpha;
            body.smoothed_cpu += (body.snapshot.cpu_pct - body.smoothed_cpu) * (lerp_alpha as f32);
            body.smoothed_mem_pct +=
                (body.snapshot.mem_pct - body.smoothed_mem_pct) * (lerp_alpha as f32);

            let omega = crate::physics::body::compute_omega(body.smoothed_cpu as f64);
            body.theta = (body.theta + omega * dt) % TAU;

            // Compute target position (around parent if clustered, else on orbital ring).
            let (tx, ty) = if group_children {
                if let (Some(ppid), Some(&(idx, count))) = (body.ppid, sibling_index.get(pid)) {
                    if let Some(&(px, py, pr)) = parent_info.get(&ppid) {
                        let moon_r = pr + 7.5 + body.radius;
                        let angle = body.theta * 0.45 + (idx as f64 / count as f64) * TAU;
                        (px + moon_r * angle.cos(), py + moon_r * angle.sin())
                    } else {
                        (
                            body.target_orbit_r * body.theta.cos(),
                            body.target_orbit_r * body.theta.sin(),
                        )
                    }
                } else {
                    (
                        body.target_orbit_r * body.theta.cos(),
                        body.target_orbit_r * body.theta.sin(),
                    )
                }
            } else {
                (
                    body.target_orbit_r * body.theta.cos(),
                    body.target_orbit_r * body.theta.sin(),
                )
            };

            let (rx, ry) = repulsion.get(pid).copied().unwrap_or((0.0, 0.0));
            // Keep planets clear of the central gravity core.
            let core_dist = (body.x * body.x + body.y * body.y).sqrt();
            let core_min = CORE_EXCLUSION_R + body.radius;
            let (cx, cy) = if core_dist < core_min {
                let inv = if core_dist > 1e-4 {
                    1.0 / core_dist
                } else {
                    1.0
                };
                let push = (core_min - core_dist) * 32.0;
                (body.x * inv * push, body.y * inv * push)
            } else {
                (0.0, 0.0)
            };

            let fx = SPRING_K * (tx - body.x) + rx + cx;
            let fy = SPRING_K * (ty - body.y) + ry + cy;

            body.vx = (body.vx + fx * dt) * DAMPING;
            body.vy = (body.vy + fy * dt) * DAMPING;

            let speed = (body.vx * body.vx + body.vy * body.vy).sqrt();
            if speed > MAX_SPEED {
                let scale = MAX_SPEED / speed;
                body.vx *= scale;
                body.vy *= scale;
            }

            body.x += body.vx * dt;
            body.y += body.vy * dt;

            if record_wake {
                body.record_wake();
            }
        }
    }

    pub fn visible_ordered_pids(&self, group_children: bool) -> Vec<u32> {
        self.ordered_pids
            .iter()
            .copied()
            .filter(|pid| {
                self.bodies
                    .get(pid)
                    .map(|b| !(group_children && b.hidden_by_collapse))
                    .unwrap_or(false)
            })
            .collect()
    }

    /// Directional cone targeting: dot_product > 0.35, minimizing distance / dot^1.5.
    pub fn find_in_direction(
        &self,
        selected_pid: u32,
        dir_x: f64,
        dir_y: f64,
        group_children: bool,
    ) -> Option<u32> {
        let origin = self.bodies.get(&selected_pid)?;
        let dir_len = (dir_x * dir_x + dir_y * dir_y).sqrt();
        if dir_len <= f64::EPSILON {
            return None;
        }
        let ux = dir_x / dir_len;
        let uy = dir_y / dir_len;

        let mut best: Option<(u32, f64)> = None;
        for pid in self.visible_ordered_pids(group_children) {
            if pid == selected_pid {
                continue;
            }
            let Some(cand) = self.bodies.get(&pid) else {
                continue;
            };
            let dx = cand.x - origin.x;
            let dy = cand.y - origin.y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 1e-4 {
                continue;
            }
            let dot = ux * (dx / dist) + uy * (dy / dist);
            if dot > 0.35 {
                let score = dist / dot.powf(1.5);
                if best.map(|(_, s)| score < s).unwrap_or(true) {
                    best = Some((pid, score));
                }
            }
        }
        best.map(|(pid, _)| pid)
    }

    /// Find the closest visible body to a given world coordinate (fallback when selected PID exits).
    pub fn nearest_body(&self, x: f64, y: f64, group_children: bool) -> Option<u32> {
        self.visible_ordered_pids(group_children)
            .into_iter()
            .min_by(|a, b| {
                let ba = &self.bodies[a];
                let bb = &self.bodies[b];
                let da = (ba.x - x).powi(2) + (ba.y - y).powi(2);
                let db = (bb.x - x).powi(2) + (bb.y - y).powi(2);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
    }
}

fn is_hidden_by_ancestor(
    pid: u32,
    parent_map: &HashMap<u32, Option<u32>>,
    collapsed: &HashSet<u32>,
) -> bool {
    let mut visited = HashSet::new();
    let mut current = parent_map.get(&pid).copied().flatten();
    while let Some(ppid) = current {
        if !visited.insert(ppid) {
            break;
        }
        if !parent_map.contains_key(&ppid) {
            break;
        }
        if collapsed.contains(&ppid) {
            return true;
        }
        current = parent_map.get(&ppid).copied().flatten();
    }
    false
}
