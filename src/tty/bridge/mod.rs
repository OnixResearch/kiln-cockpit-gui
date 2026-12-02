//! Live `hc attach` PTY session + stateful `RioTerminal` lifecycle management.

mod ops;
pub(crate) mod proc;
#[cfg(not(target_arch = "wasm32"))]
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
    #[cfg(not(target_arch = "wasm32"))]
    native: wire::NativeSessionState,
}

impl Drop for HcRioSession {
    fn drop(&mut self) {
        self.stop_pty();
    }
}

impl HcRioSession {
    /// Construct an in-memory HTTP-snapshot Rio session for headless layout/UI tests
    /// without spawning any PTY or background network thread.
    #[cfg(all(test, not(target_arch = "wasm32")))]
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
            native: wire::NativeSessionState::new(None, None, None, true),
        })
    }

    /// Attach to `(machine, pane_id)` via local `hc attach [--observe] --history 500 <addr>`
    /// on native (falling back to coordinator SSE stream and HTTP snapshot) or directly via
    /// coordinator HTTP capture in browser WebAssembly builds.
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
            #[cfg(not(target_arch = "wasm32"))]
            native: wire::NativeSessionState::new(
                normalize_socket_path(spec.socket_path),
                spec.stream_url,
                spec.auth_header,
                false,
            ),
        };
        if session.terminal.is_some() {
            session.start_initial_transport(cols, rows, spec.prefer_coordinator_stream);
        }
        session
    }

    #[cfg(target_arch = "wasm32")]
    fn start_initial_transport(&mut self, _cols: u16, _rows: u16, _prefer_coordinator_stream: bool) {
        self.transport = crate::tty::model::HcTransportKind::HttpSnapshot;
        self.needs_http_fallback = true;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_initial_transport(&mut self, cols: u16, rows: u16, prefer_coordinator_stream: bool) {
        if prefer_coordinator_stream {
            if let Err(err) = self.try_start_coordinator_stream() {
                self.transport = crate::tty::model::HcTransportKind::HttpSnapshot;
                self.needs_http_fallback = true;
                self.last_error = Some(err);
            }
            return;
        }
        let sock = self.native.socket_path.clone();
        if let Err(pty_err) = self.spawn_local_hc_pty(cols, rows, sock.as_deref())
            && let Err(stream_err) = self.try_start_coordinator_stream()
        {
            self.transport = crate::tty::model::HcTransportKind::HttpSnapshot;
            self.needs_http_fallback = true;
            self.last_error = Some(format!("{pty_err}; {stream_err}"));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn try_start_coordinator_stream(&mut self) -> Result<(), String> {
        let Some(url) = self.native.stream_url.clone() else {
            return Err("coordinator stream URL unavailable".to_owned());
        };
        self.stop_pty();
        self.native.has_tried_coordinator_stream = true;
        let spawned = wire::spawn_coordinator_stream(url, self.native.auth_header.clone());
        self.native.pty_master = None;
        self.native.pty_writer = None;
        self.native.pty_child = None;
        self.native.rx = Some(spawned.rx);
        self.native.stop_flag = spawned.stop_flag;
        self.native.reader_thread = Some(spawned.reader_thread);
        self.transport = crate::tty::model::HcTransportKind::CoordinatorStream;
        self.needs_http_fallback = false;
        self.last_error = None;
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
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
        self.native.pty_master = Some(handles.master);
        self.native.pty_writer = Some(handles.writer);
        self.native.pty_child = Some(handles.child);
        self.native.rx = Some(handles.rx);
        self.native.stop_flag = handles.stop_flag;
        self.native.reader_thread = Some(handles.reader_thread);
        self.transport = crate::tty::model::HcTransportKind::LivePty;
        self.needs_http_fallback = false;
        self.last_error = None;
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn stop_pty(&mut self) {}

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn stop_pty(&mut self) {
        self.native
            .stop_flag
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.native.rx = None;
        self.native.pty_writer = None;
        self.native.pty_master = None;
        if let Some(mut child) = self.native.pty_child.take() {
            proc::cleanup_child(&mut *child);
        }
        if let Some(handle) = self.native.reader_thread.take() {
            if self.transport == crate::tty::model::HcTransportKind::LivePty {
                let _joined = handle.join().is_ok();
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

#[cfg(not(target_arch = "wasm32"))]
fn normalize_socket_path(socket_path: Option<&str>) -> Option<String> {
    socket_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}
