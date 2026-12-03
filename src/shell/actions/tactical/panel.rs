//! Tactical HUD state grouped under `CockpitApp::hud`: palette, help, rail, telemetry,
//! log viewer, decisions, audit timeline, and browser route/announcement sync markers.

/// Lines rendered per virtualized log window.
pub const LOG_WINDOW_LINES: usize = 200;
/// Most recent log lines parsed into the structured log viewer.
pub(crate) const MAX_LOG_LINES: u32 = 20_000;
/// `log_page_offset` sentinel that keeps the log window pinned to the tail.
pub(crate) const LOG_TAIL_OFFSET: usize = usize::MAX;
/// Rows shown in the command palette.
pub(crate) const PALETTE_LIMIT: u32 = 40;
/// Ticks to wait before retrying a failed browser watch stream.
pub(crate) const STREAM_RETRY_TICKS: u64 = 15;

/// Mutation identity captured at confirmation and closed into an [`AuditEntry`] when
/// the coordinator answers.
///
/// [`AuditEntry`]: crate::core::upgrade::AuditEntry
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct PendingAuditMeta {
    pub(crate) actor: String,
    pub(crate) action: String,
    pub(crate) target: String,
    pub(crate) fence: Option<u64>,
    pub(crate) rv_before: u64,
    /// Decision whose draft is cleared once the answer succeeds.
    pub(crate) decision_id: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct HudState {
    pub(crate) chord: crate::core::upgrade::KeyChordState,
    pub(crate) palette_open: bool,
    pub(crate) palette_query: String,
    pub(crate) palette_selected: usize,
    pub(crate) help_open: bool,
    pub(crate) rail_compact: bool,
    pub(crate) debug_hud: bool,
    pub(crate) telemetry: crate::core::upgrade::TelemetryHistory,
    pub(crate) expanded_host: Option<String>,
    pub(crate) log_search: String,
    pub(crate) log_collapsed: std::collections::BTreeSet<u32>,
    pub(crate) log_anchor: Option<u32>,
    pub(crate) log_range: Option<(u32, u32)>,
    pub(crate) log_page_offset: usize,
    pub(crate) decision_drafts: std::collections::BTreeMap<String, String>,
    pub(crate) audit: crate::core::upgrade::AuditTimeline,
    pub(crate) audit_filter: String,
    /// `Some` while a confirmed mutation is in flight (optimistic HUD indicator).
    pub(crate) pending_audit_meta: Option<PendingAuditMeta>,
    pub(crate) pane_show_diff: bool,
    /// Successful mutation waiting for the next snapshot's `head_rv` as `rv_after`.
    pub(crate) audit_awaiting_rv: Option<crate::core::upgrade::AuditDraft>,
    /// Last hash route written to the browser location.
    pub(crate) synced_route: Option<crate::core::upgrade::HashRoute>,
    /// Last summary written to the polite ARIA live region.
    pub(crate) announced: String,
    /// Slurm job whose log-viewer state (search, collapse, range, window) is current.
    pub(crate) log_job: Option<String>,
    /// Tick before which the browser watch stream is not retried after a failure.
    pub(crate) stream_retry_tick: u64,
}

impl HudState {
    /// Reset per-job log viewer state when another Slurm job is inspected.
    pub(crate) fn reset_log_view(&mut self, job: Option<String>) {
        self.log_job = job;
        self.log_search.clear();
        self.log_collapsed.clear();
        self.log_anchor = None;
        self.log_range = None;
        self.log_page_offset = LOG_TAIL_OFFSET;
    }

    /// The `g` chord is armed and still inside its second-key window.
    #[must_use]
    pub(crate) fn chord_armed(&self, now_ms: u64) -> bool {
        self.chord.since_ms.is_some_and(|since| {
            now_ms >= since && now_ms - since <= crate::core::upgrade::CHORD_TIMEOUT_MS
        })
    }
}
