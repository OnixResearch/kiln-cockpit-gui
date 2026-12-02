//! PendingMutation enum, confirmation summaries, gauge animator, freshness, and URL origin helpers.

mod beacon;
mod meter;
mod ticket;
mod vessel;

pub use beacon::PendingMutation;
pub use meter::{
    DEFAULT_ANSI_CAPTURE_LINES, DEFAULT_PANE_CAPTURE_LINES, GaugeAnimator,
    MAX_ATTEMPT_PROMPT_BYTES, MAX_PANE_CAPTURE_LINES, TARGET_FRAME_SECS, check_freshness,
    extract_origin, normalize_base_url, sanitize_bearer_token,
};
