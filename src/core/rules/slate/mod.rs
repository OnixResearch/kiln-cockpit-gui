//! Pane floor control, operator presence, 409 conflict banners, fairness, and work scoping.

pub(crate) mod alpha;
pub(crate) mod beta;
pub(crate) mod gamma;
pub(crate) mod zeta;

#[cfg(test)]
pub use alpha::derive_pane_control_ui;
#[cfg(test)]
pub use alpha::format_pane_lease_remaining;
pub use alpha::{
    PaneControlUiState, build_pane_control_acquire_request, build_pane_control_release_request,
    build_pane_control_subpath, derive_pane_control_ui_at, parse_pane_control_state_json,
    should_auto_renew_pane_control,
};
pub use beta::{
    build_presence_heartbeat_request, compute_artifact_blake3, format_viewing_indicator,
    parse_presence_list_json, viewers_for_cairn_change, viewers_for_pane,
};
#[cfg(test)]
pub use gamma::ConflictKind;
pub use gamma::{ConflictBanner, classify_conflict_response};
pub use zeta::{
    filter_and_sort_work_scoped, parse_fairness_status_json, summarize_fairness_strip,
    work_matches_mine,
};
