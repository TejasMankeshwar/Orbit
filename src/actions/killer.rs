#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalKind {
    Term,
    Kill,
}

impl SignalKind {
    pub fn name(self) -> &'static str {
        match self {
            SignalKind::Term => "SIGTERM",
            SignalKind::Kill => "SIGKILL",
        }
    }

    pub fn libc_signal(self) -> libc::c_int {
        match self {
            SignalKind::Term => libc::SIGTERM,
            SignalKind::Kill => libc::SIGKILL,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillOutcome {
    Sent { sig_name: &'static str, pid: u32 },
    ProtectedPid(u32),
    PermissionDenied(u32),
    AlreadyExited(u32),
    Failed(String),
}

pub fn send_signal(pid: u32, signal: SignalKind) -> KillOutcome {
    let self_pid = std::process::id();
    if pid <= 1 || pid == self_pid {
        return KillOutcome::ProtectedPid(pid);
    }

    // Safety: pid is verified > 1 and not self; libc::kill sends a standard POSIX signal.
    let rc = unsafe { libc::kill(pid as libc::pid_t, signal.libc_signal()) };
    if rc == 0 {
        return KillOutcome::Sent {
            sig_name: signal.name(),
            pid,
        };
    }

    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::EPERM) => KillOutcome::PermissionDenied(pid),
        Some(libc::ESRCH) => KillOutcome::AlreadyExited(pid),
        _ => KillOutcome::Failed(format!("Failed to signal PID {pid}: {err}")),
    }
}
