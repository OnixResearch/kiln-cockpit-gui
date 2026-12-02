//! Live `hc attach` PTY session + stateful `RioTerminal` lifecycle management.

mod ops;
pub(crate) mod proc;
mod wire;

pub use proc::resolve_hc_binary;

/// Live `hc attach` PTY session + stateful `RioTerminal` with brokered SSE stream
/// and seamless HTTP capture fallback.
pub struct HcRioSession {
    pub machine: String,
    pub pane_id: String,
    pub connection_id: String,
    pub target_address: String,
    pub interactive: bool,
    pub transport: crate::tty::model::HcTransportKind,
    pub grid: kiln_rio_terminal::TerminalGrid,
    pub display_offset: usize,
    pub history_size: usize,
    pub osc_summary: Option<String>,
    pub last_error: Option<String>,
    pub bytes_received: usize,
    pub needs_http_fallback: bool,
    pub http_truncated: bool,
    pub http_format: Option<String>,
    terminal: Option<kiln_rio_terminal::RioTerminal>,
    socket_path: Option<String>,
    stream_url: Option<String>,
    auth_header: Option<String>,
    has_tried_coordinator_stream: bool,
    pty_master: Option<Box<dyn portable_pty::MasterPty + Send>>,
    pty_writer: Option<Box<dyn std::io::Write + Send>>,
    pty_child: Option<Box<dyn portable_pty::Child + Send + Sync>>,
    rx: Option<std::sync::mpsc::Receiver<crate::tty::model::PtyEvent>>,
    stop_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    reader_thread: Option<std::thread::JoinHandle<()>>,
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
        spec: &crate::tty::model::HeadlessSnapshotSpec<'_>,
    ) -> Result<Self, String> {
        let cols = spec
            .cols
            .clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_COLUMNS);
        let rows = spec
            .rows
            .clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_ROWS);
        let mut terminal = kiln_rio_terminal::RioTerminal::new(
            cols,
            rows,
            crate::tty::model::HEADLESS_SCROLLBACK_LINES,
        )
        .map_err(|err| format!("failed to create headless RioTerminal: {err}"))?;
        terminal.feed(spec.sample_output.as_bytes());
        let grid = terminal.snapshot();
        let display_offset = terminal.display_offset();
        let history_size = terminal.history_size();
        Ok(Self {
            machine: spec.machine.to_owned(),
            pane_id: spec.pane_id.to_owned(),
            connection_id: spec.connection_id.to_owned(),
            target_address: format!("{}:{}", spec.machine, spec.pane_id),
            interactive: false,
            transport: crate::tty::model::HcTransportKind::HttpSnapshot,
            grid,
            display_offset,
            history_size,
            osc_summary: Some("agent=omp state=working".to_owned()),
            last_error: None,
            bytes_received: spec.sample_output.len(),
            needs_http_fallback: false,
            http_truncated: false,
            http_format: Some("ansi".to_owned()),
            terminal: Some(terminal),
            socket_path: None,
            stream_url: None,
            auth_header: None,
            has_tried_coordinator_stream: true,
            pty_master: None,
            pty_writer: None,
            pty_child: None,
            rx: None,
            stop_flag: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
            reader_thread: None,
        })
    }

    /// Attach to `(machine, pane_id)` via local `hc attach [--observe] --history 500 <addr>`
    /// (passing `HERDR_SOCKET=<socket_path>` when a per-user local socket is configured),
    /// automatically falling back to the coordinator SSE stream when local `hc` fails
    /// or coordinator streaming is preferred, and to HTTP snapshot only if coordinator
    /// streaming is also unavailable.
    pub fn open_with_transport(spec: crate::tty::OpenTransportSpec<'_>) -> Self {
        let cols = spec
            .cols
            .clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_COLUMNS);
        let rows = spec
            .rows
            .clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_ROWS);
        let (terminal, grid, display_offset, history_size, init_err) =
            match init_terminal(cols, rows) {
                Ok(mut term) => {
                    let grid = term.snapshot();
                    let display_offset = term.display_offset();
                    let history_size = term.history_size();
                    (Some(term), grid, display_offset, history_size, None)
                }
                Err(err) => (None, empty_grid(cols, rows), 0, 0, Some(err)),
            };
        let local_host = proc::read_local_hostname();
        let target_address = crate::core::resolve_hc_target_address(
            spec.machine,
            local_host.as_deref(),
            spec.pane_id,
            spec.terminal_id,
        );
        let mut session = Self {
            machine: spec.machine.to_owned(),
            pane_id: spec.pane_id.to_owned(),
            connection_id: normalize_connection_id(spec.connection_id),
            target_address,
            interactive: spec.is_interactive,
            transport: crate::tty::model::HcTransportKind::HttpSnapshot,
            grid,
            display_offset,
            history_size,
            osc_summary: None,
            last_error: init_err,
            bytes_received: 0,
            needs_http_fallback: false,
            http_truncated: false,
            http_format: None,
            terminal,
            socket_path: normalize_socket_path(spec.socket_path),
            stream_url: spec.stream_url,
            auth_header: spec.auth_header,
            has_tried_coordinator_stream: false,
            pty_master: None,
            pty_writer: None,
            pty_child: None,
            rx: None,
            stop_flag: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            reader_thread: None,
        };
        if session.terminal.is_some() {
            session.start_initial_transport(cols, rows, spec.prefer_coordinator_stream);
        }
        session
    }

    fn start_initial_transport(&mut self, cols: u16, rows: u16, prefer_coordinator_stream: bool) {
        if prefer_coordinator_stream {
            if let Err(err) = self.try_start_coordinator_stream() {
                self.transport = crate::tty::model::HcTransportKind::HttpSnapshot;
                self.needs_http_fallback = true;
                self.last_error = Some(err);
            }
            return;
        }
        let sock = self.socket_path.clone();
        if let Err(pty_err) = self.spawn_local_hc_pty(cols, rows, sock.as_deref())
            && let Err(stream_err) = self.try_start_coordinator_stream()
        {
            self.transport = crate::tty::model::HcTransportKind::HttpSnapshot;
            self.needs_http_fallback = true;
            self.last_error = Some(format!("{pty_err}; {stream_err}"));
        }
    }

    pub(super) fn try_start_coordinator_stream(&mut self) -> Result<(), String> {
        let Some(url) = self.stream_url.clone() else {
            return Err("coordinator stream URL unavailable".to_owned());
        };
        self.stop_pty();
        self.has_tried_coordinator_stream = true;
        let spawned = wire::spawn_coordinator_stream(url, self.auth_header.clone());
        self.pty_master = None;
        self.pty_writer = None;
        self.pty_child = None;
        self.rx = Some(spawned.rx);
        self.stop_flag = spawned.stop_flag;
        self.reader_thread = Some(spawned.reader_thread);
        self.transport = crate::tty::model::HcTransportKind::CoordinatorStream;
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
        let handles = proc::open_local_pty(
            &self.target_address,
            self.interactive,
            cols,
            rows,
            socket_path,
        )?;
        self.pty_master = Some(handles.master);
        self.pty_writer = Some(handles.writer);
        self.pty_child = Some(handles.child);
        self.rx = Some(handles.rx);
        self.stop_flag = handles.stop_flag;
        self.reader_thread = Some(handles.reader_thread);
        self.transport = crate::tty::model::HcTransportKind::LivePty;
        self.needs_http_fallback = false;
        self.last_error = None;
        Ok(())
    }

    pub(super) fn stop_pty(&mut self) {
        self.stop_flag
            .store(true, std::sync::atomic::Ordering::Relaxed);
        // Drop receiver first so any blocked bounded channel send unblocks immediately.
        self.rx = None;
        self.pty_writer = None;
        self.pty_master = None;
        if let Some(mut child) = self.pty_child.take() {
            proc::cleanup_child(&mut *child);
        }
        if let Some(handle) = self.reader_thread.take() {
            if self.transport == crate::tty::model::HcTransportKind::LivePty {
                if handle.join().is_err() {}
            } else {
                wire::reap_or_park_handle(handle);
            }
        }
    }
}

fn init_terminal(cols: u16, rows: u16) -> Result<kiln_rio_terminal::RioTerminal, String> {
    kiln_rio_terminal::RioTerminal::new(cols, rows, kiln_rio_terminal::MAX_SCROLLBACK_LINES)
        .or_else(|_| {
            kiln_rio_terminal::RioTerminal::new(
                kiln_rio_terminal::DEFAULT_COLUMNS,
                kiln_rio_terminal::DEFAULT_ROWS,
                crate::tty::model::FALLBACK_SCROLLBACK_LINES,
            )
        })
        .map_err(|err| format!("RioTerminal init failed: {err}"))
}

fn empty_grid(cols: u16, rows: u16) -> kiln_rio_terminal::TerminalGrid {
    kiln_rio_terminal::TerminalGrid {
        columns: cols,
        rows,
        cells: Vec::new(),
        cursor: None,
        default_fg: kiln_rio_terminal::DEFAULT_FG,
        default_bg: kiln_rio_terminal::DEFAULT_BG,
    }
}

fn normalize_connection_id(connection_id: &str) -> String {
    let trimmed = connection_id.trim();
    if trimmed.is_empty() {
        crate::core::HC_ALL_CONNECTION_ID.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn normalize_socket_path(socket_path: Option<&str>) -> Option<String> {
    socket_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}
