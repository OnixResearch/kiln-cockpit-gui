//! URL prefixing, HTTP error formatting, VT key mapping, and Herdr pane badges/subtitles.

mod bridge;
pub(crate) mod glyph;
pub(crate) mod portal;

#[cfg(test)]
pub use bridge::extract_server_error_detail;
pub use bridge::{
    api_prefix, format_http_status_error, format_transport_error_message, resolve_egglog_url,
};
pub use glyph::{
    HerdrPaneGroup, LinkedPaneItem, PanesViewModel, classify_attempt_phase_tone,
    format_herdr_pane_subtitle, herdr_attention_rank, herdr_status_filter_token, is_attempt_active,
};
#[cfg(test)]
pub use portal::format_pane_subtitle;
pub use portal::{
    WindowKeyOrText, build_attempt_prompt_payload, build_pane_capture_ansi_subpath,
    build_pane_capture_subpath, classify_herdr_pane_badge, format_endpoint_label,
    map_vt_bytes_to_window_op,
};
