//! Local `hc attach` PTY process spawning, binary resolution, and hostname lookup.

#[cfg(not(target_arch = "wasm32"))]
use std::io::Read;

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct LocalPtyHandles {
    pub(super) master: Box<dyn portable_pty::MasterPty + Send>,
    pub(super) writer: Box<dyn std::io::Write + Send>,
    pub(super) child: Box<dyn portable_pty::Child + Send + Sync>,
    pub(super) rx: std::sync::mpsc::Receiver<crate::tty::model::PtyEvent>,
    pub(super) stop_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) reader_thread: std::thread::JoinHandle<()>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn open_local_pty(
    target_address: &str,
    is_interactive: bool,
    cols: u16,
    rows: u16,
    socket_path: Option<&str>,
) -> Result<LocalPtyHandles, String> {
    let Some(hc_bin) = crate::tty::resolve_hc_binary() else {
        return Err("hc binary not found; using HTTP capture fallback".to_owned());
    };
    let pty_system = portable_pty::native_pty_system();
    let pair = pty_system
        .openpty(portable_pty::PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|err| format!("openpty failed: {err}"))?;

    let cmd = build_local_hc_attach_command(hc_bin, target_address, is_interactive, socket_path);
    let mut child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|err| format!("spawn hc attach: {err}"))?;
    drop(pair.slave);

    let (reader, writer) = clone_pty_io(&*pair.master, &mut *child)?;
    let (tx, rx) = std::sync::mpsc::sync_channel::<crate::tty::model::PtyEvent>(
        crate::tty::model::PTY_EVENT_CHANNEL_CAPACITY,
    );
    let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let thread_stop = std::sync::Arc::clone(&stop_flag);
    let reader_thread = std::thread::spawn(move || {
        run_pty_reader(reader, tx, thread_stop);
    });

    Ok(LocalPtyHandles {
        master: pair.master,
        writer,
        child,
        rx,
        stop_flag,
        reader_thread,
    })
}

#[cfg(not(target_arch = "wasm32"))]
type PtyIoPair = (
    Box<dyn std::io::Read + Send>,
    Box<dyn std::io::Write + Send>,
);

#[cfg(not(target_arch = "wasm32"))]
fn clone_pty_io(
    master: &(dyn portable_pty::MasterPty + Send),
    child: &mut (dyn portable_pty::Child + Send + Sync),
) -> Result<PtyIoPair, String> {
    let reader = match master.try_clone_reader() {
        Ok(r) => r,
        Err(err) => {
            cleanup_child(child);
            return Err(format!("clone pty reader: {err}"));
        }
    };
    let writer = match master.take_writer() {
        Ok(w) => w,
        Err(err) => {
            cleanup_child(child);
            return Err(format!("take pty writer: {err}"));
        }
    };
    Ok((reader, writer))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cleanup_child(child: &mut (dyn portable_pty::Child + Send + Sync)) {
    // Only terminates our local `hc attach` client process, leaving the remote hc terminal intact.
    let _killed = child.kill().is_ok();
    let _waited = child.wait().is_ok();
}

#[cfg(not(target_arch = "wasm32"))]
fn run_pty_reader(
    mut reader: Box<dyn std::io::Read + Send>,
    tx: std::sync::mpsc::SyncSender<crate::tty::model::PtyEvent>,
    thread_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let mut buf = vec![0u8; crate::tty::model::PTY_READ_BUF_BYTES];
    loop {
        if thread_stop.load(std::sync::atomic::Ordering::Relaxed) {
            let _sent = tx
                .try_send(crate::tty::model::PtyEvent::Closed(None))
                .is_ok();
            break;
        }
        match reader.read(&mut buf) {
            Ok(0) => {
                let _sent = tx
                    .try_send(crate::tty::model::PtyEvent::Closed(None))
                    .is_ok();
                break;
            }
            Ok(n) => {
                if let Some(slice) = buf.get(..n)
                    && tx
                        .send(crate::tty::model::PtyEvent::Data(slice.to_vec()))
                        .is_err()
                {
                    break;
                }
            }
            Err(err) => {
                let _sent = tx
                    .try_send(crate::tty::model::PtyEvent::Closed(Some(err.to_string())))
                    .is_ok();
                break;
            }
        }
    }
}

/// Build the `portable-pty` [`portable_pty::CommandBuilder`] for local `hc attach`, injecting
/// `HERDR_SOCKET=<socket_path>` when the selected per-user `hc` connection specifies a local socket.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub(crate) fn build_local_hc_attach_command(
    hc_bin: std::path::PathBuf,
    target_address: &str,
    is_interactive: bool,
    socket_path: Option<&str>,
) -> portable_pty::CommandBuilder {
    let mut cmd = portable_pty::CommandBuilder::new(hc_bin);
    cmd.arg("attach");
    if !is_interactive {
        cmd.arg("--observe");
    }
    cmd.arg("--history");
    cmd.arg(crate::tty::model::HC_HISTORY_LINES);
    cmd.arg(target_address);
    cmd.env("TERM", "xterm-256color");
    if let Some(sock) = socket_path.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.env("HERDR_SOCKET", sock);
    }
    cmd
}

/// Resolve the local `hc` executable from captured `PATH`, `~/.local/bin/hc`, or NixOS system profile.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn resolve_hc_binary() -> Option<std::path::PathBuf> {
    None
}

/// Resolve the local `hc` executable from captured `PATH`, `~/.local/bin/hc`, or NixOS system profile.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn resolve_hc_binary() -> Option<std::path::PathBuf> {
    if let Some(path_var) = crate::boot::current_env().and_then(|env| env.path_var.as_deref()) {
        for dir in std::env::split_paths(path_var) {
            let candidate = dir.join("hc");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(home) = crate::boot::current_env().and_then(|env| env.home.as_deref()) {
        let candidate = std::path::PathBuf::from(home).join(".local/bin/hc");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let system_hc = std::path::PathBuf::from("/run/current-system/sw/bin/hc");
    if system_hc.is_file() {
        return Some(system_hc);
    }
    None
}

#[cfg(target_arch = "wasm32")]
pub(super) fn read_local_hostname() -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_local_hostname() -> Option<String> {
    if let Ok(raw) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    crate::boot::current_env()
        .and_then(|env| env.hostname.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}
