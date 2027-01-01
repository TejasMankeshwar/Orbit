use orbit_top::cli::SortMode;
use orbit_top::physics::engine::PhysicsEngine;
use orbit_top::telemetry::{ProcessSnapshot, SystemSnapshot};

fn make_proc(pid: u32, name: &str, cpu: f32) -> ProcessSnapshot {
    ProcessSnapshot {
        pid,
        ppid: Some(1),
        name: name.to_string(),
        cmd: name.to_string(),
        user: "tester".to_string(),
        cpu_pct: cpu,
        mem_bytes: 128 * 1024 * 1024,
        mem_pct: 1.0,
        io_bytes_per_sec: 0,
        status: "Running".to_string(),
        uptime_secs: 60,
    }
}

fn setup_engine() -> PhysicsEngine {
    let snap = SystemSnapshot {
        total_cpu_pct: 30.0,
        used_mem_bytes: 2 * 1024 * 1024 * 1024,
        total_mem_bytes: 16 * 1024 * 1024 * 1024,
        num_cores: 8,
        processes: vec![
            make_proc(1, "center", 50.0),
            make_proc(2, "right", 40.0),
            make_proc(3, "left", 30.0),
            make_proc(4, "up", 20.0),
            make_proc(5, "down", 10.0),
        ],
    };
    let mut engine = PhysicsEngine::new();
    engine.apply_snapshot(&snap, SortMode::Cpu, 60, None);

    let set_pos = |e: &mut PhysicsEngine, pid: u32, x: f64, y: f64| {
        let b = e.bodies.get_mut(&pid).unwrap();
        b.x = x;
        b.y = y;
    };
    set_pos(&mut engine, 1, 0.0, 0.0);
    set_pos(&mut engine, 2, 25.0, 0.0);
    set_pos(&mut engine, 3, -25.0, 0.0);
    set_pos(&mut engine, 4, 0.0, 25.0);
    set_pos(&mut engine, 5, 0.0, -25.0);
    engine
}

#[test]
fn directional_cone_targets_cardinal_neighbors() {
    let engine = setup_engine();
    assert_eq!(engine.find_in_direction(1, 1.0, 0.0, false), Some(2));
    assert_eq!(engine.find_in_direction(1, -1.0, 0.0, false), Some(3));
    assert_eq!(engine.find_in_direction(1, 0.0, 1.0, false), Some(4));
    assert_eq!(engine.find_in_direction(1, 0.0, -1.0, false), Some(5));
}

#[test]
fn directional_cone_returns_none_when_empty() {
    let engine = setup_engine();
    // From rightmost body, there is nothing further right.
    assert_eq!(engine.find_in_direction(2, 1.0, 0.0, false), None);
}

#[test]
fn nearest_body_finds_closest_fallback() {
    let engine = setup_engine();
    assert_eq!(engine.nearest_body(22.0, 2.0, false), Some(2));
    assert_eq!(engine.nearest_body(-2.0, -20.0, false), Some(5));
}
