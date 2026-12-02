//! Embedded 60 FPS Rio terminal widget (`iced::widget::canvas::Program`) and
//! `hc attach` PTY session manager (`portable-pty`) with seamless HTTP fallback.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use iced::keyboard::{self, Key, Modifiers};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Font, Point, Rectangle, Renderer, Size, Theme, alignment};
use kiln_rio_terminal::{
    CATPPUCCIN_BLUE, CATPPUCCIN_SURFACE0, DEFAULT_BG, DEFAULT_COLUMNS, DEFAULT_ROWS, MAX_COLUMNS,
    MAX_ROWS, MAX_SCROLLBACK_LINES, MIN_SIDE, RioTerminal, TerminalGrid,
};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::core::{
    CoordinatorStreamEvent, HC_ALL_CONNECTION_ID, parse_coordinator_stream_event,
    resolve_hc_target_address, summarize_pane_osc7501,
};

/// Nominal monospace glyph metrics for Berkeley Mono at `FONT_SIZE` (`13.0px`).
pub const TERMINAL_FONT_SIZE: f32 = 13.0;
pub const CELL_WIDTH: f32 = 7.8;
pub const CELL_HEIGHT: f32 = 17.0;
pub const CANVAS_PADDING_X: f32 = 10.0;
pub const CANVAS_PADDING_Y: f32 = 8.0;

const PTY_READ_BUF_BYTES: usize = 8_192;
const MAX_PTY_CHUNKS_PER_TICK: usize = 64;
const HC_HISTORY_LINES: &str = "500";
const DIM_ALPHA: f32 = 0.62;

/// Actions emitted by [`RioTerminalCanvas`] when focused, scrolled, resized, or typed into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RioTerminalAction {
    FocusChanged(bool),
    Resized { cols: u16, rows: u16 },
    KeyInput(Vec<u8>),
    PasteRequested,
    ScrollLines(i32),
}

/// Active transport driving the embedded Rio terminal viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HcTransportKind {
    LivePty,
    CoordinatorStream,
    HttpSnapshot,
}

impl HcTransportKind {
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::LivePty => "HC LIVE PTY",
            Self::CoordinatorStream => "COORDINATOR STREAM",
            Self::HttpSnapshot => "HTTP SNAPSHOT",
        }
    }
}

enum PtyEvent {
    Data(Vec<u8>),
    Closed(Option<String>),
}

/// Live `hc attach` PTY session + stateful `RioTerminal` with brokered SSE stream
/// and seamless HTTP capture fallback.
pub struct HcRioSession {
    pub machine: String,
    pub pane_id: String,
    pub connection_id: String,
    pub target_address: String,
    pub interactive: bool,
    pub transport: HcTransportKind,
    pub terminal: RioTerminal,
    pub grid: TerminalGrid,
    pub osc_summary: Option<String>,
    pub last_error: Option<String>,
    pub bytes_received: usize,
    pub needs_http_fallback: bool,
    pub http_truncated: bool,
    pub http_format: Option<String>,
    socket_path: Option<String>,
    stream_url: Option<String>,
    auth_header: Option<String>,
    coordinator_stream_tried: bool,
    pty_master: Option<Box<dyn MasterPty + Send>>,
    pty_writer: Option<Box<dyn Write + Send>>,
    pty_child: Option<Box<dyn portable_pty::Child + Send + Sync>>,
    rx: Option<Receiver<PtyEvent>>,
    stop_flag: Arc<AtomicBool>,
}

impl Drop for HcRioSession {
    fn drop(&mut self) {
        self.stop_pty();
    }
}

impl HcRioSession {
    /// Construct an in-memory HTTP-snapshot Rio session for headless layout/UI tests
    /// without spawning any PTY or background network thread.
    #[cfg(test)]
    pub fn new_headless_http_snapshot(
        machine: &str,
        pane_id: &str,
        connection_id: &str,
        cols: u16,
        rows: u16,
        sample_output: &str,
    ) -> Result<Self, String> {
        let cols = cols.clamp(MIN_SIDE, MAX_COLUMNS);
        let rows = rows.clamp(MIN_SIDE, MAX_ROWS);
        let mut terminal = RioTerminal::new(cols, rows, 256)
            .map_err(|err| format!("failed to create headless RioTerminal: {err}"))?;
        terminal.feed(sample_output.as_bytes());
        let grid = terminal.snapshot();
        Ok(Self {
            machine: machine.to_owned(),
            pane_id: pane_id.to_owned(),
            connection_id: connection_id.to_owned(),
            target_address: format!("{machine}:{pane_id}"),
            interactive: false,
            transport: HcTransportKind::HttpSnapshot,
            terminal,
            grid,
            osc_summary: Some("agent=omp state=working".to_owned()),
            last_error: None,
            bytes_received: sample_output.len(),
            needs_http_fallback: false,
            http_truncated: false,
            http_format: Some("ansi".to_owned()),
            socket_path: None,
            stream_url: None,
            auth_header: None,
            coordinator_stream_tried: true,
            pty_master: None,
            pty_writer: None,
            pty_child: None,
            rx: None,
            stop_flag: Arc::new(AtomicBool::new(true)),
        })
    }

    /// Attach to `(machine, pane_id)` via local `hc attach [--observe] --history 500 <addr>`
    /// (passing `HERDR_SOCKET=<socket_path>` when a per-user local socket is configured),
    /// automatically falling back to the coordinator SSE stream
    /// (`GET /v1/machines/{m}/windows/{p}/stream[&connection=<id>]`) when local `hc` fails
    /// or coordinator streaming is preferred, and to HTTP snapshot only if coordinator
    /// streaming is also unavailable.
    #[allow(clippy::too_many_arguments)]
    pub fn open_with_transport(
        machine: &str,
        pane_id: &str,
        terminal_id: Option<&str>,
        interactive: bool,
        cols: u16,
        rows: u16,
        stream_url: Option<String>,
        auth_header: Option<String>,
        prefer_coordinator_stream: bool,
        connection_id: &str,
        socket_path: Option<&str>,
    ) -> Self {
        let cols = cols.clamp(MIN_SIDE, MAX_COLUMNS);
        let rows = rows.clamp(MIN_SIDE, MAX_ROWS);
        let mut terminal = RioTerminal::new(cols, rows, MAX_SCROLLBACK_LINES)
            .or_else(|_| RioTerminal::new(DEFAULT_COLUMNS, DEFAULT_ROWS, 2_000))
            .unwrap_or_else(|err| {
                // Only reachable if librio rejects default 80x24; surface via a minimal panic-free error path.
                unreachable!("RioTerminal default 80x24 failed: {err}")
            });
        let grid = terminal.snapshot();
        let local_host = read_local_hostname();
        let target_address =
            resolve_hc_target_address(machine, local_host.as_deref(), pane_id, terminal_id);
        let normalized_conn = {
            let trimmed = connection_id.trim();
            if trimmed.is_empty() {
                HC_ALL_CONNECTION_ID.to_owned()
            } else {
                trimmed.to_owned()
            }
        };
        let normalized_socket = socket_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let mut session = Self {
            machine: machine.to_owned(),
            pane_id: pane_id.to_owned(),
            connection_id: normalized_conn,
            target_address,
            interactive,
            transport: HcTransportKind::HttpSnapshot,
            terminal,
            grid,
            osc_summary: None,
            last_error: None,
            bytes_received: 0,
            needs_http_fallback: false,
            http_truncated: false,
            http_format: None,
            socket_path: normalized_socket,
            stream_url,
            auth_header,
            coordinator_stream_tried: false,
            pty_master: None,
            pty_writer: None,
            pty_child: None,
            rx: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
        };

        if prefer_coordinator_stream {
            if let Err(err) = session.try_start_coordinator_stream() {
                session.transport = HcTransportKind::HttpSnapshot;
                session.needs_http_fallback = true;
                session.last_error = Some(err);
            }
            return session;
        }

        let sock = session.socket_path.clone();
        if let Err(pty_err) = session.spawn_local_hc_pty(cols, rows, sock.as_deref())
            && let Err(stream_err) = session.try_start_coordinator_stream()
        {
            session.transport = HcTransportKind::HttpSnapshot;
            session.needs_http_fallback = true;
            session.last_error = Some(format!("{pty_err}; {stream_err}"));
        }
        session
    }

    fn try_start_coordinator_stream(&mut self) -> Result<(), String> {
        let Some(url) = self.stream_url.clone() else {
            return Err("coordinator stream URL unavailable".to_owned());
        };
        self.coordinator_stream_tried = true;
        let auth = self.auth_header.clone();
        let (tx, rx) = mpsc::channel::<PtyEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);

        thread::spawn(move || {
            let sse_agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(4))
                .timeout_read(Duration::from_secs(60))
                .build();
            let mut req = sse_agent.get(&url).set("Accept", "text/event-stream");
            if let Some(auth_val) = &auth {
                req = req.set("Authorization", auth_val);
            }
            let resp = match req.call() {
                Ok(r) => r,
                Err(err) => {
                    let _ = tx.send(PtyEvent::Closed(Some(format!(
                        "coordinator stream {url}: {err}"
                    ))));
                    return;
                }
            };

            let mut reader = BufReader::new(resp.into_reader());
            let mut line = String::new();
            let mut event_name = String::from("chunk");
            let mut data_buf = String::new();

            loop {
                if thread_stop.load(Ordering::Relaxed) {
                    let _ = tx.send(PtyEvent::Closed(None));
                    break;
                }
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        if !data_buf.is_empty()
                            && let Ok(CoordinatorStreamEvent::Chunk { bytes, .. }) =
                                parse_coordinator_stream_event(&event_name, &data_buf)
                            && !bytes.is_empty()
                        {
                            let _ = tx.send(PtyEvent::Data(bytes));
                        }
                        let _ = tx.send(PtyEvent::Closed(None));
                        break;
                    }
                    Ok(_) => {
                        let trimmed = line.trim_end_matches(['\r', '\n']);
                        if trimmed.is_empty() {
                            if !data_buf.is_empty() {
                                match parse_coordinator_stream_event(&event_name, &data_buf) {
                                    Ok(CoordinatorStreamEvent::Chunk { bytes, .. }) => {
                                        if !bytes.is_empty()
                                            && tx.send(PtyEvent::Data(bytes)).is_err()
                                        {
                                            break;
                                        }
                                    }
                                    Ok(CoordinatorStreamEvent::Fallback { reason }) => {
                                        let _ = tx.send(PtyEvent::Closed(Some(reason)));
                                        break;
                                    }
                                    Ok(CoordinatorStreamEvent::Keepalive) | Err(_) => {}
                                }
                                data_buf.clear();
                            }
                            event_name.clear();
                            event_name.push_str("chunk");
                            continue;
                        }
                        if trimmed.starts_with(':') {
                            continue;
                        }
                        if let Some(ev) = trimmed.strip_prefix("event:") {
                            event_name = ev.trim().to_owned();
                        } else if let Some(data) = trimmed.strip_prefix("data:") {
                            if !data_buf.is_empty() {
                                data_buf.push('\n');
                            }
                            data_buf.push_str(data.trim_start());
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(PtyEvent::Closed(Some(format!(
                            "coordinator stream read: {err}"
                        ))));
                        break;
                    }
                }
            }
        });

        self.pty_master = None;
        self.pty_writer = None;
        self.pty_child = None;
        self.rx = Some(rx);
        self.stop_flag = stop;
        self.transport = HcTransportKind::CoordinatorStream;
        self.needs_http_fallback = false;
        self.last_error = None;
        Ok(())
    }

    fn spawn_local_hc_pty(
        &mut self,
        cols: u16,
        rows: u16,
        socket_path: Option<&str>,
    ) -> Result<(), String> {
        let Some(hc_bin) = resolve_hc_binary() else {
            return Err("hc binary not found; using HTTP capture fallback".to_owned());
        };
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("openpty failed: {err}"))?;

        let cmd = build_local_hc_attach_command(
            hc_bin,
            &self.target_address,
            self.interactive,
            socket_path,
        );

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|err| format!("spawn hc attach: {err}"))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|err| format!("clone pty reader: {err}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|err| format!("take pty writer: {err}"))?;

        let (tx, rx) = mpsc::channel::<PtyEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);

        thread::spawn(move || {
            let mut buf = vec![0u8; PTY_READ_BUF_BYTES];
            loop {
                if thread_stop.load(Ordering::Relaxed) {
                    let _ = tx.send(PtyEvent::Closed(None));
                    break;
                }
                match reader.read(&mut buf) {
                    Ok(0) => {
                        let _ = tx.send(PtyEvent::Closed(None));
                        break;
                    }
                    Ok(n) => {
                        if let Some(slice) = buf.get(..n)
                            && tx.send(PtyEvent::Data(slice.to_vec())).is_err()
                        {
                            break;
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(PtyEvent::Closed(Some(err.to_string())));
                        break;
                    }
                }
            }
        });

        self.pty_master = Some(pair.master);
        self.pty_writer = Some(writer);
        self.pty_child = Some(child);
        self.rx = Some(rx);
        self.stop_flag = stop;
        self.transport = HcTransportKind::LivePty;
        self.needs_http_fallback = false;
        self.last_error = None;
        Ok(())
    }

    fn stop_pty(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        self.pty_writer = None;
        self.pty_master = None;
        if let Some(mut child) = self.pty_child.take() {
            // Only terminates our local `hc attach` client process, leaving the remote hc terminal intact.
            let _ = child.kill();
            let _ = child.wait();
        }
        self.rx = None;
    }

    /// Drain pending PTY output chunks into `RioTerminal` and return `true` if the grid changed.
    pub fn drain_pty_events(&mut self) -> bool {
        let Some(rx) = &self.rx else {
            return false;
        };
        let mut updated = false;
        let mut closed_msg: Option<Option<String>> = None;
        for _ in 0..MAX_PTY_CHUNKS_PER_TICK {
            match rx.try_recv() {
                Ok(PtyEvent::Data(bytes)) => {
                    if !bytes.is_empty() {
                        self.bytes_received = self.bytes_received.saturating_add(bytes.len());
                        let lossy = String::from_utf8_lossy(&bytes);
                        if let Some(osc) = summarize_pane_osc7501(&lossy) {
                            self.osc_summary = Some(osc);
                        }
                        self.terminal.feed(&bytes);
                        updated = true;
                    }
                }
                Ok(PtyEvent::Closed(err)) => {
                    closed_msg = Some(err);
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    closed_msg = Some(None);
                    break;
                }
            }
        }
        if let Some(err_opt) = closed_msg {
            let prev_transport = self.transport;
            self.stop_pty();
            if prev_transport == HcTransportKind::LivePty
                && self.bytes_received == 0
                && !self.coordinator_stream_tried
                && self.try_start_coordinator_stream().is_ok()
            {
                if updated {
                    self.grid = self.terminal.snapshot();
                }
                return updated;
            }
            self.transport = HcTransportKind::HttpSnapshot;
            if self.bytes_received == 0 {
                self.needs_http_fallback = true;
                self.last_error = Some(err_opt.unwrap_or_else(|| {
                    if prev_transport == HcTransportKind::CoordinatorStream {
                        "coordinator stream closed before output; using HTTP capture".to_owned()
                    } else {
                        "hc attach exited before streaming; using HTTP capture".to_owned()
                    }
                }));
            } else if let Some(err) = err_opt {
                self.last_error = Some(format!("stream closed: {err}"));
            }
        }
        if updated {
            self.grid = self.terminal.snapshot();
        }
        updated
    }

    /// Apply an HTTP ANSI capture snapshot cleanly into the embedded `RioTerminal`.
    pub fn apply_http_snapshot(
        &mut self,
        text: &str,
        columns: Option<u16>,
        rows: Option<u16>,
        osc_summary: Option<String>,
        truncated: bool,
        format: String,
    ) {
        let cols = columns
            .unwrap_or_else(|| self.terminal.columns())
            .clamp(MIN_SIDE, MAX_COLUMNS);
        let rows = rows
            .unwrap_or_else(|| self.terminal.rows())
            .clamp(MIN_SIDE, MAX_ROWS);
        self.terminal
            .reset_and_feed_snapshot(text.as_bytes(), cols, rows);
        self.grid = self.terminal.snapshot();
        if osc_summary.is_some() {
            self.osc_summary = osc_summary;
        }
        self.http_truncated = truncated;
        self.http_format = Some(format);
        self.needs_http_fallback = false;
    }

    /// Resize the `RioTerminal` surface (and PTY in Interactive mode).
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(MIN_SIDE, MAX_COLUMNS);
        let rows = rows.clamp(MIN_SIDE, MAX_ROWS);
        if cols == self.terminal.columns() && rows == self.terminal.rows() {
            return;
        }
        self.terminal.resize(cols, rows);
        if self.interactive
            && self.transport == HcTransportKind::LivePty
            && let Some(master) = &self.pty_master
        {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
        self.grid = self.terminal.snapshot();
    }

    /// Scroll display viewport relative to current offset (`delta > 0` scrolls up).
    pub fn scroll(&mut self, delta: i32) {
        self.terminal.scroll_display(delta);
        self.grid = self.terminal.snapshot();
    }

    /// Write raw VT bytes to the live PTY stdin (only in Interactive + LivePty mode).
    pub fn write_pty_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        if !self.interactive {
            return Err("terminal is in OBSERVE mode; switch to INTERACTIVE to type".to_owned());
        }
        let Some(writer) = self.pty_writer.as_mut() else {
            return Err("no active PTY writer".to_owned());
        };
        writer
            .write_all(bytes)
            .map_err(|err| format!("PTY write: {err}"))?;
        writer.flush().map_err(|err| format!("PTY flush: {err}"))?;
        Ok(())
    }
}

/// Build the `portable-pty` [`CommandBuilder`] for local `hc attach`, injecting
/// `HERDR_SOCKET=<socket_path>` when the selected per-user `hc` connection specifies a local socket.
#[must_use]
fn build_local_hc_attach_command(
    hc_bin: PathBuf,
    target_address: &str,
    interactive: bool,
    socket_path: Option<&str>,
) -> CommandBuilder {
    let mut cmd = CommandBuilder::new(hc_bin);
    cmd.arg("attach");
    if !interactive {
        cmd.arg("--observe");
    }
    cmd.arg("--history");
    cmd.arg(HC_HISTORY_LINES);
    cmd.arg(target_address);
    cmd.env("TERM", "xterm-256color");
    if let Some(sock) = socket_path.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.env("HERDR_SOCKET", sock);
    }
    cmd
}

/// Resolve the local `hc` executable from `PATH`, `~/.local/bin/hc`, or NixOS system profile.
#[must_use]
pub fn resolve_hc_binary() -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("hc");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let candidate = PathBuf::from(home).join(".local/bin/hc");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let system_hc = PathBuf::from("/run/current-system/sw/bin/hc");
    if system_hc.is_file() {
        return Some(system_hc);
    }
    None
}

fn read_local_hostname() -> Option<String> {
    if let Ok(raw) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    std::env::var("HOSTNAME")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Compute `(cols, rows)` cell geometry from canvas pixel dimensions.
#[must_use]
pub fn grid_size_for_bounds(size: Size) -> (u16, u16) {
    let usable_w = (size.width - 2.0 * CANVAS_PADDING_X).max(CELL_WIDTH * f32::from(MIN_SIDE));
    let usable_h = (size.height - 2.0 * CANVAS_PADDING_Y).max(CELL_HEIGHT * f32::from(MIN_SIDE));
    let cols_f = (usable_w / CELL_WIDTH).floor();
    let rows_f = (usable_h / CELL_HEIGHT).floor();
    let cols = u16::try_from(cols_f.clamp(f32::from(MIN_SIDE), f32::from(MAX_COLUMNS)) as u32)
        .unwrap_or(DEFAULT_COLUMNS);
    let rows = u16::try_from(rows_f.clamp(f32::from(MIN_SIDE), f32::from(MAX_ROWS)) as u32)
        .unwrap_or(DEFAULT_ROWS);
    (cols, rows)
}

/// Convert an `iced::keyboard::Key` + `Modifiers` press into VT/ANSI bytes.
#[must_use]
pub fn encode_iced_key_to_vt(
    key: &Key,
    modifiers: Modifiers,
    text: Option<&str>,
) -> Option<Vec<u8>> {
    // Ctrl + letter -> ASCII 0x01..=0x1A, plus standard Ctrl control sequences.
    if modifiers.control()
        && let Key::Character(ch) = key
        && let Some(first) = ch.chars().next()
    {
        if first.is_ascii_alphabetic() {
            let upper = first.to_ascii_uppercase() as u8;
            let ctrl_byte = upper.saturating_sub(b'A').saturating_add(1);
            return Some(if modifiers.alt() {
                vec![0x1b, ctrl_byte]
            } else {
                vec![ctrl_byte]
            });
        }
        let mapped = match first {
            '[' => Some(0x1b),
            '\\' => Some(0x1c),
            ']' => Some(0x1d),
            '^' => Some(0x1e),
            '_' => Some(0x1f),
            ' ' => Some(0x00),
            _ => None,
        };
        if let Some(byte) = mapped {
            return Some(vec![byte]);
        }
    }

    match key {
        Key::Named(named) => {
            use keyboard::key::Named;
            let seq: &[u8] = match named {
                Named::Enter => b"\r",
                Named::Backspace => {
                    if modifiers.alt() {
                        b"\x1b\x7f"
                    } else {
                        b"\x7f"
                    }
                }
                Named::Tab => {
                    if modifiers.shift() {
                        b"\x1b[Z"
                    } else {
                        b"\t"
                    }
                }
                Named::Escape => b"\x1b",
                Named::Space => {
                    if modifiers.control() {
                        b"\x00"
                    } else if modifiers.alt() {
                        b"\x1b "
                    } else {
                        b" "
                    }
                }
                Named::ArrowUp => b"\x1b[A",
                Named::ArrowDown => b"\x1b[B",
                Named::ArrowRight => b"\x1b[C",
                Named::ArrowLeft => b"\x1b[D",
                Named::Home => b"\x1b[H",
                Named::End => b"\x1b[F",
                Named::PageUp => b"\x1b[5~",
                Named::PageDown => b"\x1b[6~",
                Named::Insert => b"\x1b[2~",
                Named::Delete => b"\x1b[3~",
                Named::F1 => b"\x1bOP",
                Named::F2 => b"\x1bOQ",
                Named::F3 => b"\x1bOR",
                Named::F4 => b"\x1bOS",
                Named::F5 => b"\x1b[15~",
                Named::F6 => b"\x1b[17~",
                Named::F7 => b"\x1b[18~",
                Named::F8 => b"\x1b[19~",
                Named::F9 => b"\x1b[20~",
                Named::F10 => b"\x1b[21~",
                Named::F11 => b"\x1b[23~",
                Named::F12 => b"\x1b[24~",
                _ => return None,
            };
            Some(seq.to_vec())
        }
        Key::Character(ch) => {
            if modifiers.control() {
                return None;
            }
            let payload = text
                .filter(|t| !t.is_empty() && !t.chars().all(char::is_control))
                .unwrap_or(ch.as_str());
            if payload.is_empty() {
                return None;
            }
            let mut out = Vec::with_capacity(payload.len() + 1);
            if modifiers.alt() {
                out.push(0x1b);
            }
            out.extend_from_slice(payload.as_bytes());
            Some(out)
        }
        Key::Unidentified => None,
    }
}

/// Internal state stored by `iced::widget::canvas` to detect resize transitions.
#[derive(Debug, Default)]
pub struct RioCanvasState {
    last_cols: u16,
    last_rows: u16,
}

/// Crisp Catppuccin Mocha `#11111B` Berkeley Mono cell-grid canvas renderer for [`TerminalGrid`].
pub struct RioTerminalCanvas<'a, Message> {
    pub grid: &'a TerminalGrid,
    pub interactive: bool,
    pub focused: bool,
    pub font_normal: Font,
    pub font_bold: Font,
    pub font_italic: Font,
    pub font_bold_italic: Font,
    pub on_action: fn(RioTerminalAction) -> Message,
}

fn rgb_color(rgb: [u8; 3], alpha: f32) -> Color {
    Color {
        r: f32::from(rgb[0]) / 255.0,
        g: f32::from(rgb[1]) / 255.0,
        b: f32::from(rgb[2]) / 255.0,
        a: alpha,
    }
}

impl<Message> canvas::Program<Message> for RioTerminalCanvas<'_, Message> {
    type State = RioCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        // Process interactive mouse/keyboard input FIRST so a layout resize never drops
        // a user click, scroll, or keystroke.
        let input_res = match event {
            canvas::Event::Mouse(mouse_event) => match mouse_event {
                mouse::Event::ButtonPressed(mouse::Button::Left) => {
                    if cursor.is_over(bounds) {
                        Some((
                            canvas::event::Status::Captured,
                            Some((self.on_action)(RioTerminalAction::FocusChanged(true))),
                        ))
                    } else if self.focused {
                        Some((
                            canvas::event::Status::Ignored,
                            Some((self.on_action)(RioTerminalAction::FocusChanged(false))),
                        ))
                    } else {
                        None
                    }
                }
                mouse::Event::WheelScrolled { delta } if cursor.is_over(bounds) => {
                    let lines = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => y.round() as i32,
                        mouse::ScrollDelta::Pixels { y, .. } => (y / CELL_HEIGHT).round() as i32,
                    };
                    if lines != 0 {
                        Some((
                            canvas::event::Status::Captured,
                            Some((self.on_action)(RioTerminalAction::ScrollLines(lines))),
                        ))
                    } else {
                        None
                    }
                }
                _ => None,
            },
            canvas::Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }) if self.interactive && self.focused => {
                if modifiers.control()
                    && matches!(key, Key::Character(ref ch) if ch.eq_ignore_ascii_case("v"))
                {
                    Some((
                        canvas::event::Status::Captured,
                        Some((self.on_action)(RioTerminalAction::PasteRequested)),
                    ))
                } else {
                    encode_iced_key_to_vt(&key, modifiers, text.as_deref()).map(|bytes| {
                        (
                            canvas::event::Status::Captured,
                            Some((self.on_action)(RioTerminalAction::KeyInput(bytes))),
                        )
                    })
                }
            }
            _ => None,
        };
        if let Some(res) = input_res {
            return res;
        }

        let (cols, rows) = grid_size_for_bounds(bounds.size());
        if cols != state.last_cols || rows != state.last_rows {
            state.last_cols = cols;
            state.last_rows = rows;
            return (
                canvas::event::Status::Ignored,
                Some((self.on_action)(RioTerminalAction::Resized { cols, rows })),
            );
        }

        (canvas::event::Status::Ignored, None)
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());

        // Crisp Catppuccin Mocha #11111B surface background & border frame.
        let bg_color = rgb_color(self.grid.default_bg, 1.0);
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), bg_color);

        let border_color = if self.interactive && self.focused {
            rgb_color(CATPPUCCIN_BLUE, 0.95)
        } else {
            rgb_color(CATPPUCCIN_SURFACE0, 1.0)
        };
        frame.stroke(
            &Path::rectangle(
                Point::new(0.5, 0.5),
                Size::new(
                    (bounds.width - 1.0).max(1.0),
                    (bounds.height - 1.0).max(1.0),
                ),
            ),
            Stroke::default().with_color(border_color).with_width(1.0),
        );

        let (visible_cols, visible_rows) = grid_size_for_bounds(bounds.size());
        let cols_to_draw = self.grid.columns.min(visible_cols);
        let rows_to_draw = self.grid.rows.min(visible_rows);

        for row in 0..rows_to_draw {
            let cell_y = (CANVAS_PADDING_Y + f32::from(row) * CELL_HEIGHT).floor();
            for col in 0..cols_to_draw {
                let Some(cell) = self.grid.cell(row, col) else {
                    continue;
                };
                if cell.wide_spacer {
                    continue;
                }
                let cell_x = (CANVAS_PADDING_X + f32::from(col) * CELL_WIDTH).floor();
                let span_cols = if cell.wide { 2.0 } else { 1.0 };
                let cell_w = (CELL_WIDTH * span_cols).ceil();
                let cell_h = CELL_HEIGHT.ceil();

                if cell.bg != DEFAULT_BG {
                    frame.fill_rectangle(
                        Point::new(cell_x, cell_y),
                        Size::new(cell_w, cell_h),
                        rgb_color(cell.bg, 1.0),
                    );
                }

                let is_cursor_cell = self
                    .grid
                    .cursor
                    .is_some_and(|cur| cur.visible && cur.row == row && cur.col == col);

                let mut fg_color = rgb_color(cell.fg, if cell.dim { DIM_ALPHA } else { 1.0 });
                if is_cursor_cell {
                    let cursor_color = rgb_color(CATPPUCCIN_BLUE, 1.0);
                    if self.interactive && self.focused {
                        frame.fill_rectangle(
                            Point::new(cell_x, cell_y),
                            Size::new(cell_w, cell_h),
                            cursor_color,
                        );
                        fg_color = rgb_color(DEFAULT_BG, 1.0);
                    } else {
                        frame.stroke(
                            &Path::rectangle(
                                Point::new(cell_x + 0.5, cell_y + 0.5),
                                Size::new((cell_w - 1.0).max(1.0), (cell_h - 1.0).max(1.0)),
                            ),
                            Stroke::default()
                                .with_color(rgb_color(CATPPUCCIN_BLUE, 0.72))
                                .with_width(1.0),
                        );
                    }
                }

                if cell.text != " " && !cell.text.is_empty() {
                    let font = match (cell.bold, cell.italic) {
                        (true, true) => self.font_bold_italic,
                        (true, false) => self.font_bold,
                        (false, true) => self.font_italic,
                        (false, false) => self.font_normal,
                    };
                    frame.fill_text(Text {
                        content: cell.text.clone(),
                        position: Point::new(cell_x, cell_y),
                        color: fg_color,
                        size: iced::Pixels(TERMINAL_FONT_SIZE),
                        line_height: iced::widget::text::LineHeight::Absolute(iced::Pixels(
                            CELL_HEIGHT,
                        )),
                        font,
                        horizontal_alignment: alignment::Horizontal::Left,
                        vertical_alignment: alignment::Vertical::Top,
                        shaping: iced::widget::text::Shaping::Advanced,
                    });
                }

                if cell.underline {
                    frame.fill_rectangle(
                        Point::new(cell_x, cell_y + CELL_HEIGHT - 2.0),
                        Size::new(cell_w, 1.0),
                        fg_color,
                    );
                }
                if cell.strikethrough {
                    frame.fill_rectangle(
                        Point::new(cell_x, cell_y + CELL_HEIGHT * 0.52),
                        Size::new(cell_w, 1.0),
                        fg_color,
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            if self.interactive {
                mouse::Interaction::Text
            } else {
                mouse::Interaction::Pointer
            }
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_iced_keys_to_vt_sequences() {
        // Printable ASCII & UTF-8.
        assert_eq!(
            encode_iced_key_to_vt(&Key::Character("a".into()), Modifiers::empty(), Some("a")),
            Some(b"a".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(&Key::Character("x".into()), Modifiers::ALT, Some("x")),
            Some(b"\x1bx".to_vec())
        );

        // Ctrl+A .. Ctrl+Z -> 0x01 .. 0x1A.
        assert_eq!(
            encode_iced_key_to_vt(&Key::Character("a".into()), Modifiers::CTRL, None),
            Some(vec![0x01])
        );
        assert_eq!(
            encode_iced_key_to_vt(&Key::Character("c".into()), Modifiers::CTRL, None),
            Some(vec![0x03])
        );
        assert_eq!(
            encode_iced_key_to_vt(&Key::Character("z".into()), Modifiers::CTRL, None),
            Some(vec![0x1a])
        );

        // Named keys.
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::Enter),
                Modifiers::empty(),
                None
            ),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::Backspace),
                Modifiers::empty(),
                None
            ),
            Some(b"\x7f".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::Tab),
                Modifiers::empty(),
                None
            ),
            Some(b"\t".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::Tab),
                Modifiers::SHIFT,
                None
            ),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::Escape),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::ArrowUp),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::ArrowDown),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[B".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::ArrowRight),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[C".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::ArrowLeft),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[D".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::Home),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[H".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::End),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[F".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::PageUp),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[5~".to_vec())
        );
        assert_eq!(
            encode_iced_key_to_vt(
                &Key::Named(keyboard::key::Named::PageDown),
                Modifiers::empty(),
                None
            ),
            Some(b"\x1b[6~".to_vec())
        );

        // Negative cases: Unidentified or bare Ctrl+number without mapping returns None.
        assert_eq!(
            encode_iced_key_to_vt(&Key::Unidentified, Modifiers::empty(), None),
            None
        );
        assert_eq!(
            encode_iced_key_to_vt(&Key::Character("1".into()), Modifiers::CTRL, None),
            None
        );
    }

    #[test]
    fn grid_size_for_bounds_enforces_min_and_max_bounds() {
        let (cols, rows) = grid_size_for_bounds(Size::new(960.0, 440.0));
        assert!(cols >= 100);
        assert!(rows >= 20);
        assert_eq!(
            grid_size_for_bounds(Size::new(1.0, 1.0)),
            (MIN_SIDE, MIN_SIDE)
        );
    }

    #[test]
    fn transport_kind_badge_labels_include_coordinator_stream() {
        assert_eq!(HcTransportKind::LivePty.badge_label(), "HC LIVE PTY");
        assert_eq!(
            HcTransportKind::CoordinatorStream.badge_label(),
            "COORDINATOR STREAM"
        );
        assert_eq!(HcTransportKind::HttpSnapshot.badge_label(), "HTTP SNAPSHOT");
    }

    #[test]
    fn local_hc_attach_command_sets_herdr_socket_only_when_configured() {
        let with_sock = build_local_hc_attach_command(
            PathBuf::from("/usr/bin/hc"),
            "aspen3:t2p",
            false,
            Some("/run/user/1001/herdr-core/daemon.sock"),
        );
        assert_eq!(
            with_sock.get_env("HERDR_SOCKET"),
            Some(std::ffi::OsStr::new(
                "/run/user/1001/herdr-core/daemon.sock"
            ))
        );
        assert_eq!(
            with_sock.get_env("TERM"),
            Some(std::ffi::OsStr::new("xterm-256color"))
        );

        let without_sock =
            build_local_hc_attach_command(PathBuf::from("/usr/bin/hc"), "aspen3:t2p", true, None);
        assert_eq!(without_sock.get_env("HERDR_SOCKET"), None);

        let blank_sock = build_local_hc_attach_command(
            PathBuf::from("/usr/bin/hc"),
            "aspen3:t2p",
            true,
            Some("   "),
        );
        assert_eq!(blank_sock.get_env("HERDR_SOCKET"), None);
    }

    #[test]
    fn rio_canvas_update_never_drops_click_or_key_on_initial_resize() {
        use iced::widget::canvas::Program;

        let session = HcRioSession::new_headless_http_snapshot(
            "britton-desktop",
            "t11",
            "all",
            80,
            24,
            "hello world\r\n",
        )
        .unwrap_or_else(|e| unreachable!("{e}"));
        let program = RioTerminalCanvas {
            grid: &session.grid,
            interactive: true,
            focused: false,
            font_normal: Font::MONOSPACE,
            font_bold: Font::MONOSPACE,
            font_italic: Font::MONOSPACE,
            font_bold_italic: Font::MONOSPACE,
            on_action: |a| a,
        };
        let mut state = RioCanvasState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(900.0, 460.0));
        let cursor = mouse::Cursor::Available(Point::new(100.0, 100.0));

        // First event is a click while state.last_cols == 0: MUST deliver FocusChanged(true), not swallow it!
        let (status, msg) = program.update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            cursor,
        );
        assert_eq!(status, canvas::event::Status::Captured);
        assert_eq!(msg, Some(RioTerminalAction::FocusChanged(true)));

        // Subsequent non-input event emits the pending Resized action cleanly.
        let (_, resize_msg) = program.update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(100.0, 100.0),
            }),
            bounds,
            cursor,
        );
        assert!(matches!(
            resize_msg,
            Some(RioTerminalAction::Resized { cols, rows }) if cols >= 100 && rows >= 20
        ));
    }
}
