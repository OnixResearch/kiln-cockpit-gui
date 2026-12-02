//! Public constants, actions, transport specs, and internal PTY events for the
//! embedded Rio terminal widget.

/// Nominal monospace glyph metrics for Berkeley Mono at `TERMINAL_FONT_SIZE` (`13.0px`).
pub const TERMINAL_FONT_SIZE: f32 = 13.0;
pub const CELL_WIDTH: f32 = 7.8;
pub const CELL_HEIGHT: f32 = 17.0;
pub const CANVAS_PADDING_X: f32 = 10.0;
pub const CANVAS_PADDING_Y: f32 = 8.0;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) const PTY_READ_BUF_BYTES: usize = 8_192;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const PTY_EVENT_CHANNEL_CAPACITY: usize = 256;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const MAX_PTY_CHUNKS_PER_TICK: usize = 64;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const MAX_SSE_DATA_BUF_BYTES: usize = 256 * 1_024;
pub(crate) const FALLBACK_SCROLLBACK_LINES: usize = 2_000;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) const HEADLESS_SCROLLBACK_LINES: usize = 256;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const HC_HISTORY_LINES: &str = "500";
pub(crate) const SCROLLBAR_GUTTER_WIDTH: f32 = 10.0;
pub(crate) const SCROLLBAR_TRACK_WIDTH: f32 = 4.0;
pub(crate) const SCROLLBAR_MIN_THUMB_HEIGHT: f32 = 18.0;
pub(crate) const WHEEL_LINES_PER_NOTCH: f32 = 3.0;
pub(crate) const PAGE_SCROLL_LINES: i32 = 10;

/// Actions emitted by [`crate::tty::RioTerminalCanvas`] when focused, scrolled, resized, or typed into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RioTerminalAction {
    FocusChanged(bool),
    Resized { cols: u16, rows: u16 },
    KeyInput(Vec<u8>),
    CopyRequested(Option<String>),
    SelectionChanged(Option<String>),
    PasteRequested,
    ScrollLines(i32),
    ScrollToBottom,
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

/// Configuration for constructing an in-memory HTTP-snapshot Rio session in headless tests.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[derive(Clone, Copy, Debug)]
pub struct HeadlessSnapshotSpec<'a> {
    pub machine: &'a str,
    pub pane_id: &'a str,
    pub connection_id: &'a str,
    pub cols: u16,
    pub rows: u16,
    pub sample_output: &'a str,
}

/// Parameters for opening an attached Rio session with PTY/SSE/HTTP fallback transport.
#[derive(Clone, Debug)]
pub struct OpenTransportSpec<'a> {
    pub machine: &'a str,
    pub pane_id: &'a str,
    pub terminal_id: Option<&'a str>,
    pub is_interactive: bool,
    pub cols: u16,
    pub rows: u16,
    pub stream_url: Option<String>,
    pub auth_header: Option<String>,
    pub prefer_coordinator_stream: bool,
    pub connection_id: &'a str,
    pub socket_path: Option<&'a str>,
}

/// Parameters for applying an HTTP ANSI capture snapshot into an active Rio session.
#[derive(Clone, Debug)]
pub struct HttpSnapshotUpdate<'a> {
    pub text: &'a str,
    pub columns: Option<u16>,
    pub rows: Option<u16>,
    pub osc_summary: Option<String>,
    pub is_truncated: bool,
    pub format: String,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum PtyEvent {
    Data(Vec<u8>),
    Closed(Option<String>),
}
