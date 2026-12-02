//! Herdr connection profile management, connection-scoped subpaths, and form builders.

pub(crate) mod alpha;
pub(crate) mod beta;
pub(crate) mod gamma;

#[cfg(test)]
pub use alpha::synthetic_all_hc_connection_profile;
pub use alpha::{
    effective_hc_connections, find_hc_connection_profile, format_hc_connection_chip_label,
    format_hc_connection_header_badge, is_removable_hc_connection,
    parse_hc_connection_profile_json, parse_hc_connections_json, resolve_active_hc_connection,
    synthetic_all_hc_connections_response,
};
pub use beta::{
    build_machine_windows_subpath, build_pane_capture_ansi_subpath_for_connection,
    build_pane_capture_subpath_for_connection, build_pane_stream_subpath_for_connection,
    build_window_interrupt_request_for_connection, build_window_keys_typed_for_connection,
    build_window_send_typed_for_connection, build_windows_list_subpath,
};
pub use gamma::{build_hc_connection_register_request, build_hc_connection_remove_request};
