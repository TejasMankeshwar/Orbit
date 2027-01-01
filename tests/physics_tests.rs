use orbit_top::cli::SortMode;
use orbit_top::physics::body::{compute_omega, compute_radius, target_ring_radius};
use orbit_top::physics::engine::PhysicsEngine;
use orbit_top::physics::particles::ParticleSystem;
use orbit_top::telemetry::{ProcessSnapshot, SystemSnapshot};

fn make_proc(pid: u32, ppid: Option<u32>, name: &str, cpu: f32, mem_mb: f64) -> ProcessSnapshot {
    ProcessSnapshot {
        pid,
        ppid,
        name: name.to_string(),
        cmd: name.to_string(),
        user: "tester".to_string(),
        cpu_pct: cpu,
        mem_bytes: (mem_mb * 1024.0 * 1024.0) as u64,
        mem_pct: (mem_mb / 16384.0 * 100.0) as f32,
        io_bytes_per_sec: 0,
        status: "Running".to_string(),
        uptime_secs: 100,
    }
}

fn make_snapshot(procs: Vec<ProcessSnapshot>) -> SystemSnapshot {
    SystemSnapshot {
        total_cpu_pct: 25.0,
        used_mem_bytes: 4 * 1024 * 1024 * 1024,
        total_mem_bytes: 16 * 1024 * 1024 * 1024,
        num_cores: 8,
        processes: procs,
    }
}

#[test]
fn radius_scales_and_clamps_properly() {
    let tiny = compute_radius(0.1);
    let mid = compute_radius(512.0);
    let huge = compute_radius(64_000.0);

    assert!(tiny >= 1.5);
    assert!(mid > tiny);
    assert!(huge <= 11.0);
}

#[test]
fn omega_increases_with_cpu() {
    let idle = compute_omega(0.0);
    let busy = compute_omega(95.0);
    assert!(idle > 0.0);
    assert!(busy > idle * 4.0);
}

#[test]
fn ring_radius_is_monotonic() {
    let r0 = target_ring_radius(0.0);
    let r1 = target_ring_radius(0.25);
    let r2 = target_ring_radius(0.65);
    let r3 = target_ring_radius(1.0);

    assert!((r0 - 18.0).abs() < 1e-6);
    assert!((r1 - 42.0).abs() < 1e-6);
    assert!((r2 - 70.0).abs() < 1e-6);
    assert!((r3 - 92.0).abs() < 1e-6);
}

#[test]
fn deterministic_tie_breaking_by_pid() {
    let snap = make_snapshot(vec![
        make_proc(300, Some(1), "idle_c", 0.0, 20.0),
        make_proc(100, Some(1), "idle_a", 0.0, 20.0),
        make_proc(200, Some(1), "idle_b", 0.0, 20.0),
    ]);
    let mut engine = PhysicsEngine::new();
    engine.apply_snapshot(&snap, SortMode::Combined, 60, None);
    assert_eq!(engine.ordered_pids, vec![100, 200, 300]);
}

#[test]
fn pairwise_repulsion_separates_overlapping_bodies() {
    let snap = make_snapshot(vec![
        make_proc(10, Some(1), "a", 5.0, 2048.0),
        make_proc(20, Some(1), "b", 5.0, 2048.0),
    ]);
    let mut engine = PhysicsEngine::new();
    engine.apply_snapshot(&snap, SortMode::Mem, 60, None);

    // Place bodies directly on top of each other.
    engine.bodies.get_mut(&10).unwrap().x = 0.0;
    engine.bodies.get_mut(&10).unwrap().y = 0.0;
    engine.bodies.get_mut(&20).unwrap().x = 0.5;
    engine.bodies.get_mut(&20).unwrap().y = 0.0;

    for _ in 0..15 {
        engine.step(0.016, false, false);
    }

    let a = &engine.bodies[&10];
    let b = &engine.bodies[&20];
    let dist = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
    assert!(
        dist > 1.0,
        "expected repulsion to separate bodies, got {dist}"
    );
}

#[test]
fn collapse_hides_children_in_grouped_mode() {
    let snap = make_snapshot(vec![
        make_proc(10, None, "chrome", 10.0, 800.0),
        make_proc(11, Some(10), "tab1", 2.0, 200.0),
        make_proc(12, Some(10), "tab2", 2.0, 200.0),
    ]);
    let mut engine = PhysicsEngine::new();
    engine.apply_snapshot(&snap, SortMode::Mem, 60, None);

    assert_eq!(engine.bodies[&10].child_count, 2);
    assert_eq!(engine.visible_ordered_pids(true).len(), 3);

    assert_eq!(engine.toggle_collapse(10, true), Some(true));
    assert_eq!(engine.visible_ordered_pids(true), vec![10]);

    assert_eq!(engine.toggle_collapse(10, true), Some(false));
    assert_eq!(engine.visible_ordered_pids(true).len(), 3);
}

#[test]
fn supernova_particles_spawn_and_decay() {
    let mut ps = ParticleSystem::new();
    ps.spawn_supernova(10.0, -5.0);
    assert_eq!(ps.particles.len(), 20);

    // Advance past 450 ms burst lifetime.
    for _ in 0..40 {
        ps.step(0.02);
    }
    assert!(ps.is_empty());
}
