use std::collections::HashSet;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::demo;
use crate::telemetry::{InspectData, PortEntry};

const INSPECT_TIMEOUT: Duration = Duration::from_millis(500);

pub struct InspectorHandle {
    pub req_tx: Sender<u32>,
    pub res_rx: Receiver<InspectData>,
    join: Option<JoinHandle<()>>,
}

impl InspectorHandle {
    pub fn request(&self, pid: u32) {
        let _ = self.req_tx.send(pid);
    }
}

impl Drop for InspectorHandle {
    fn drop(&mut self) {
        // Dropping req_tx happens after drop() body; spawn worker exits on disconnect.
        let _ = self.join.take();
    }
}

pub fn spawn_inspector(demo_mode: bool) -> InspectorHandle {
    let (req_tx, req_rx) = mpsc::channel::<u32>();
    let (res_tx, res_rx) = mpsc::channel::<InspectData>();

    let join = thread::Builder::new()
        .name("orbit-inspector".to_string())
        .spawn(move || {
            while let Ok(mut pid) = req_rx.recv() {
                // Coalesce bursty navigation requests so we only inspect the latest PID.
                while let Ok(newer_pid) = req_rx.try_recv() {
                    pid = newer_pid;
                }
                let data = if demo_mode {
                    demo::mock_inspect(pid)
                } else {
                    inspect_pid(pid)
                };
                if res_tx.send(data).is_err() {
                    break;
                }
            }
        })
        .expect("failed to spawn inspector worker thread");

    InspectorHandle {
        req_tx,
        res_rx,
        join: Some(join),
    }
}

#[cfg(target_os = "linux")]
pub fn inspect_pid(pid: u32) -> InspectData {
    match inspect_linux_proc(pid) {
        Ok(data) if !data.ports.is_empty() || !data.files.is_empty() => data,
        Ok(mut data) => {
            // Fall back to lsof if /proc yielded nothing (e.g. partial visibility).
            let lsof_data = inspect_with_lsof(pid);
            if !lsof_data.ports.is_empty()
                || !lsof_data.files.is_empty()
                || lsof_data.permission_denied
            {
                return lsof_data;
            }
            if data.error.is_none() {
                data.error = lsof_data.error;
            }
            data
        }
        Err(perm_denied) => {
            let mut data = InspectData::empty(pid);
            data.permission_denied = perm_denied;
            data
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn inspect_pid(pid: u32) -> InspectData {
    inspect_with_lsof(pid)
}

#[cfg(target_os = "linux")]
fn inspect_linux_proc(pid: u32) -> Result<InspectData, bool> {
    use std::fs;
    use std::os::unix::fs::MetadataExt;

    let fd_dir = format!("/proc/{pid}/fd");
    let entries = match fs::read_dir(&fd_dir) {
        Ok(e) => e,
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(true);
        }
        Err(_) => return Err(false),
    };

    let mut socket_inodes: HashSet<String> = HashSet::new();
    let mut file_set: HashSet<String> = HashSet::new();
    let mut files = Vec::new();

    for entry in entries.flatten() {
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        let s = target.to_string_lossy().into_owned();
        if let Some(rest) = s.strip_prefix("socket:[") {
            if let Some(inode) = rest.strip_suffix(']') {
                socket_inodes.insert(inode.to_string());
            }
        } else if s.starts_with('/') && !s.starts_with("/dev/null") && file_set.insert(s.clone()) {
            files.push(s);
        }
    }

    let mut ports = Vec::new();
    for (proto, path) in [
        ("TCP", "/proc/net/tcp"),
        ("TCP6", "/proc/net/tcp6"),
        ("UDP", "/proc/net/udp"),
        ("UDP6", "/proc/net/udp6"),
    ] {
        if let Ok(content) = fs::read_to_string(path) {
            for line in content.lines().skip(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() < 10 {
                    continue;
                }
                if socket_inodes.contains(cols[9]) {
                    let local_addr = format_proc_addr(cols[1]);
                    let remote_addr = format_proc_addr(cols[2]);
                    let state = tcp_state_name(cols[3], proto.starts_with("TCP"));
                    ports.push(PortEntry {
                        proto: proto.to_string(),
                        local_addr,
                        remote_addr,
                        state,
                    });
                }
            }
        }
    }

    let _ = std::fs::metadata(&fd_dir).map(|m| m.uid());
    prioritize_files(&mut files);
    files.truncate(60);

    Ok(InspectData {
        pid,
        ports,
        files,
        permission_denied: false,
        error: None,
    })
}

#[cfg(target_os = "linux")]
fn format_proc_addr(hex_addr: &str) -> String {
    let Some((ip_hex, port_hex)) = hex_addr.split_once(':') else {
        return hex_addr.to_string();
    };
    let port = u16::from_str_radix(port_hex, 16).unwrap_or(0);
    if ip_hex.len() == 8 {
        if let Ok(ip) = u32::from_str_radix(ip_hex, 16) {
            let bytes = ip.to_le_bytes();
            return format!("{}.{}.{}.{}:{port}", bytes[0], bytes[1], bytes[2], bytes[3]);
        }
    }
    format!(":{port}")
}

#[cfg(target_os = "linux")]
fn tcp_state_name(hex_state: &str, is_tcp: bool) -> String {
    if !is_tcp {
        return "OPEN".to_string();
    }
    match hex_state {
        "01" => "ESTABLISHED",
        "02" => "SYN_SENT",
        "03" => "SYN_RECV",
        "04" => "FIN_WAIT1",
        "05" => "FIN_WAIT2",
        "06" => "TIME_WAIT",
        "07" => "CLOSE",
        "08" => "CLOSE_WAIT",
        "0A" => "LISTEN",
        _ => "UNKNOWN",
    }
    .to_string()
}

fn inspect_with_lsof(pid: u32) -> InspectData {
    let mut child = match Command::new("lsof")
        .args(["-nP", "-a", "-p", &pid.to_string(), "-F", "pftn"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(err) => {
            let mut data = InspectData::empty(pid);
            data.error = Some(format!("lsof unavailable: {err}"));
            return data;
        }
    };

    let start = Instant::now();
    let timed_out = loop {
        match child.try_wait() {
            Ok(Some(_)) => break false,
            Ok(None) => {
                if start.elapsed() >= INSPECT_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    break true;
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => break false,
        }
    };

    if timed_out {
        let mut data = InspectData::empty(pid);
        data.error = Some("Inspection timed out (>500 ms)".to_string());
        return data;
    }

    let mut stdout = String::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read_to_string(&mut stdout);
    }
    let mut stderr = String::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.read_to_string(&mut stderr);
    }

    if stdout.trim().is_empty() {
        let mut data = InspectData::empty(pid);
        let lower_err = stderr.to_ascii_lowercase();
        if lower_err.contains("permission denied")
            || lower_err.contains("operation not permitted")
            || (pid < 100 && cfg!(target_os = "macos"))
            || !stderr.trim().is_empty()
        {
            data.permission_denied = true;
        }
        return data;
    }

    parse_lsof_output(pid, &stdout)
}

pub fn parse_lsof_output(pid: u32, stdout: &str) -> InspectData {
    let mut ports = Vec::new();
    let mut seen_ports: HashSet<String> = HashSet::new();
    let mut files = Vec::new();
    let mut seen_files: HashSet<String> = HashSet::new();

    let mut current_type = String::new();

    for line in stdout.lines() {
        let mut chars = line.chars();
        let Some(first) = chars.next() else {
            continue;
        };
        let tag = &line[..first.len_utf8()];
        let val = &line[first.len_utf8()..];
        match tag {
            "f" => {
                current_type.clear();
            }
            "t" => {
                current_type = val.to_string();
            }
            "n" => {
                let name = val.trim();
                if name.is_empty() {
                    continue;
                }
                match current_type.as_str() {
                    "IPv4" | "IPv6" => {
                        let proto = if current_type == "IPv6" {
                            "TCP6".to_string()
                        } else {
                            "TCP".to_string()
                        };
                        let (addrs, state) = split_lsof_state(name);
                        let (local_addr, remote_addr) = if let Some((l, r)) = addrs.split_once("->")
                        {
                            (l.trim().to_string(), r.trim().to_string())
                        } else {
                            (addrs.trim().to_string(), "*".to_string())
                        };
                        let key = format!("{proto}|{local_addr}|{remote_addr}|{state}");
                        if seen_ports.insert(key) {
                            ports.push(PortEntry {
                                proto,
                                local_addr,
                                remote_addr,
                                state,
                            });
                        }
                    }
                    "REG" | "DIR" | "FIFO" | "unix" if seen_files.insert(name.to_string()) => {
                        files.push(name.to_string());
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    prioritize_files(&mut files);
    files.truncate(60);
    ports.truncate(40);

    InspectData {
        pid,
        ports,
        files,
        permission_denied: false,
        error: None,
    }
}

fn split_lsof_state(name: &str) -> (&str, String) {
    if let Some(idx) = name.rfind(" (") {
        if name.ends_with(')') {
            let state = name[idx + 2..name.len() - 1].to_string();
            return (&name[..idx], state);
        }
    }
    (name, "OPEN".to_string())
}

fn prioritize_files(files: &mut [String]) {
    files.sort_by(|a, b| {
        let rank = |p: &str| -> u8 {
            if p.starts_with("/Users/") || p.starts_with("/home/") {
                0
            } else if p.starts_with("/tmp/") || p.starts_with("/var/") {
                1
            } else if p.starts_with("/System/") || p.starts_with("/usr/lib") {
                3
            } else {
                2
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
}
