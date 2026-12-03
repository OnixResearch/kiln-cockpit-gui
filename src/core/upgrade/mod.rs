//! Pure cockpit upgrade core: hash routes and web keymap, command palette, telemetry
//! sparklines, structured ANSI logs, decisions inbox, mutation audit, and attempt diffs.
//!
//! Zero I/O, zero `iced`, zero `web_sys`, and no ambient clock: every time-dependent
//! function receives `now_ms` or `observed_ms` from the imperative shell. Module names
//! avoid repeating their items' words (Octet `path_segment_repetition`); consumers use
//! the flat re-exports below.

mod chronicle;
mod compass;
mod launcher;
mod logs;
mod patch;
mod spark;
mod steering;
#[cfg(test)]
mod suite;

pub use chronicle::{AuditDraft, AuditEntry, AuditOutcome, AuditTimeline, MAX_AUDIT_ENTRIES};
pub use compass::{
    CHORD_BINDINGS, CHORD_TIMEOUT_MS, HashRoute, KeyChordState, KeyIntent, WebKeyEvent,
    format_route, parse_route, resolve_web_key_intent,
};
pub use launcher::{
    PaletteAction, PaletteCategory, PaletteEntry, build_palette_entries, filter_palette_entries,
};
pub use logs::{
    LogLineView, LogSection, extract_line_range, filter_log_lines, format_log_permalink,
    parse_structured_log,
};
pub use patch::{
    AttemptDiffView, DiffFileSummary, DiffLineKind, extract_diff_from_capture, parse_unified_diff,
};
pub use spark::{MAX_SPARK_SAMPLES, TelemetryHistory, format_slots_label};
pub use steering::{
    FleetDecisionRow, InboxItem, InboxItemKind, InboxUrgency, MAX_DECISION_ANSWER_BYTES,
    VerifiedDecisionAnswer, build_answer_decision_request, build_inbox_items, parse_decisions_json,
    prove_decision_answer,
};
