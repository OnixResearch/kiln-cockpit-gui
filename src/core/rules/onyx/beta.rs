//! Connection-scoped window list, capture, stream, and input subpath builders.

/// Build validated relative subpath for `GET {prefix}/windows[?connection=<id>]`.
pub fn build_windows_list_subpath(connection: &str) -> Result<String, String> {
    match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => Ok("/windows".to_owned()),
        Some(id) => Ok(format!("/windows?connection={id}")),
    }
}

/// Build validated relative subpath for `GET {prefix}/machines/{machine}/windows[?connection=<id>]`.
pub fn build_machine_windows_subpath(machine: &str, connection: &str) -> Result<String, String> {
    let m = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => Ok(format!("/machines/{m}/windows")),
        Some(id) => Ok(format!("/machines/{m}/windows?connection={id}")),
    }
}

/// Build validated capture subpath with optional `&connection=<id>` query parameter.
pub fn build_pane_capture_subpath_for_connection(
    machine: &str,
    pane_id: &str,
    lines: u16,
    connection: &str,
) -> Result<String, String> {
    let base = crate::core::build_pane_capture_subpath(machine, pane_id, lines)?;
    match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => Ok(base),
        Some(id) => Ok(format!("{base}&connection={id}")),
    }
}

/// Build validated ANSI capture subpath with optional `&connection=<id>` query parameter.
pub fn build_pane_capture_ansi_subpath_for_connection(
    machine: &str,
    pane_id: &str,
    lines: u16,
    connection: &str,
) -> Result<String, String> {
    let base = crate::core::build_pane_capture_ansi_subpath(machine, pane_id, lines)?;
    match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => Ok(base),
        Some(id) => Ok(format!("{base}&connection={id}")),
    }
}

/// Build validated SSE stream subpath with optional `&connection=<id>` query parameter.
pub fn build_pane_stream_subpath_for_connection(
    machine: &str,
    pane_id: &str,
    history: u16,
    observe: bool,
    connection: &str,
) -> Result<String, String> {
    let base = crate::core::rules::quartz::beta::build_pane_stream_subpath(
        machine, pane_id, history, observe,
    )?;
    match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => Ok(base),
        Some(id) => Ok(format!("{base}&connection={id}")),
    }
}

/// Build `(subpath, WindowSendTextRequest)` with optional `?connection=<id>`.
pub fn build_window_send_typed_for_connection(
    machine: &str,
    pane_id: &str,
    text: &str,
    connection: &str,
) -> Result<(String, kiln_fleet_core::wire_types::WindowSendTextRequest), String> {
    let (base, req) = crate::core::build_window_send_typed(machine, pane_id, text)?;
    let path = match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => base,
        Some(id) => format!("{base}?connection={id}"),
    };
    Ok((path, req))
}

/// Build `(subpath, WindowSendKeysRequest)` with optional `?connection=<id>`.
pub fn build_window_keys_typed_for_connection(
    machine: &str,
    pane_id: &str,
    keys: &[String],
    connection: &str,
) -> Result<(String, kiln_fleet_core::wire_types::WindowSendKeysRequest), String> {
    let (base, req) = crate::core::build_window_keys_typed(machine, pane_id, keys)?;
    let path = match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => base,
        Some(id) => format!("{base}?connection={id}"),
    };
    Ok((path, req))
}

/// Build `(subpath, payload)` for pane interrupt with optional `?connection=<id>`.
pub fn build_window_interrupt_request_for_connection(
    machine: &str,
    pane_id: &str,
    connection: &str,
) -> Result<(String, serde_json::Value), String> {
    let (base, body) = crate::core::build_window_interrupt_request(machine, pane_id)?;
    let path = match super::alpha::normalize_hc_connection_param(Some(connection))? {
        None => base,
        Some(id) => format!("{base}?connection={id}"),
    };
    Ok((path, body))
}
