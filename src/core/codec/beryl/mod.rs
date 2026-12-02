//! Merge-train decoding, projection, freshness, and time-formatting helpers.

pub(crate) mod alpha;
pub(crate) mod beta;
pub(crate) mod eta;
pub(crate) mod gamma;
pub(crate) mod theta;
pub(crate) mod zeta;

#[cfg(test)]
pub use alpha::classify_merge_train_status_tone;
pub use alpha::merge_train_entry_matches_filter;
pub use eta::{
    classify_pr_touched_paths, compute_green_freshness, format_compact_duration_ms,
    format_merge_queue_sidebar_badge, format_utc_hms_ms,
};
pub use gamma::parse_merge_train_status_json;
pub use zeta::project_merge_queue_rows;
