use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sysinfo::{ProcessesToUpdate, System, Users};

use crate::telemetry::{ProcessSnapshot, SystemSnapshot};

pub struct PollerHandle {
    pub rx: Receiver<SystemSnapshot>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl PollerHandle {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PollerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn spawn_poller(interval_ms: u64, user_filter: Option<String>, mine: bool) -> PollerHandle {
    let (tx, rx) = sync_channel::<SystemSnapshot>(1);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);

    let join = thread::Builder::new()
        .name("orbit-poller".to_string())
        .spawn(move || {
            run_poller_loop(tx, stop_clone, interval_ms, user_filter, mine);
        })
        .expect("failed to spawn telemetry poller thread");

    PollerHandle {
        rx,
        stop,
        join: Some(join),
    }
}

fn current_uid() -> u32 {
    // Safety: libc::getuid() is always safe and has no side effects.
    unsafe { libc::getuid() }
}

fn run_poller_loop(
    tx: SyncSender<SystemSnapshot>,
    stop: Arc<AtomicBool>,
    interval_ms: u64,
    user_filter: Option<String>,
    mine: bool,
) {
    let mut sys = System::new_all();
    let mut users = Users::new_with_refreshed_list();
    let my_uid = if mine { Some(current_uid()) } else { None };
    let interval = Duration::from_millis(interval_ms.max(100));

    // Warm up CPU diff measurements with a brief initial pause.
    let mut last_tick = Instant::now();
    thread::sleep(Duration::from_millis(120));

    while !stop.load(Ordering::Relaxed) {
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes(ProcessesToUpdate::All, true);

        let now = Instant::now();
        let dt_secs = now.duration_since(last_tick).as_secs_f64().max(0.05);
        last_tick = now;

        let total_mem = sys.total_memory().max(1);
        let used_mem = sys.used_memory();
        let num_cores = sys.cpus().len().max(1);
        let total_cpu_pct = sys.global_cpu_usage().clamp(0.0, 100.0);

        let mut processes = Vec::with_capacity(sys.processes().len());

        for (pid, proc_) in sys.processes() {
            let pid_u32 = pid.as_u32();

            let proc_user_name = proc_
                .user_id()
                .and_then(|uid| {
                    users
                        .get_user_by_id(uid)
                        .map(|u| u.name().to_string())
                        .or_else(|| {
                            users.refresh();
                            users.get_user_by_id(uid).map(|u| u.name().to_string())
                        })
                })
                .unwrap_or_else(|| "-".to_string());

            if let Some(target_uid) = my_uid {
                let uid_match = proc_
                    .user_id()
                    .map(|uid| uid.to_string() == target_uid.to_string())
                    .unwrap_or(false);
                if !uid_match {
                    continue;
                }
            }

            if let Some(ref wanted_user) = user_filter {
                if !proc_user_name.eq_ignore_ascii_case(wanted_user) {
                    continue;
                }
            }

            let mem_bytes = proc_.memory();
            let mem_pct = ((mem_bytes as f64 / total_mem as f64) * 100.0) as f32;
            let cpu_pct = proc_.cpu_usage().clamp(0.0, 100.0 * num_cores as f32);

            let disk = proc_.disk_usage();
            let io_bytes_per_sec = ((disk.read_bytes + disk.written_bytes) as f64 / dt_secs) as u64;

            let name = proc_.name().to_string_lossy().into_owned();
            let cmd = if proc_.cmd().is_empty() {
                name.clone()
            } else {
                proc_
                    .cmd()
                    .iter()
                    .map(|part| part.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ")
            };

            let status = format!("{:?}", proc_.status());

            processes.push(ProcessSnapshot {
                pid: pid_u32,
                ppid: proc_.parent().map(|p| p.as_u32()),
                name,
                cmd,
                user: proc_user_name,
                cpu_pct,
                mem_bytes,
                mem_pct,
                io_bytes_per_sec,
                status,
                uptime_secs: proc_.run_time(),
            });
        }

        let snapshot = SystemSnapshot {
            total_cpu_pct,
            used_mem_bytes: used_mem,
            total_mem_bytes: total_mem,
            num_cores,
            processes,
        };

        // Non-blocking send: drop if UI hasn't consumed the previous snapshot yet.
        let _ = tx.try_send(snapshot);

        // Sleep in small slices so shutdown is responsive.
        let elapsed = Instant::now().saturating_duration_since(now);
        let mut remaining = interval.saturating_sub(elapsed);
        while !remaining.is_zero() && !stop.load(Ordering::Relaxed) {
            let slice = remaining.min(Duration::from_millis(50));
            thread::sleep(slice);
            remaining = remaining.saturating_sub(slice);
        }
    }
}
