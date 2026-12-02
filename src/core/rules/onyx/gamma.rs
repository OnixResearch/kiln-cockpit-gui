//! Validation and request builders for registering and removing `hc` connections.

fn parse_optional_hc_socket_path(raw: &str) -> Result<Option<String>, String> {
    let socket_raw = raw.trim();
    if socket_raw.is_empty() {
        return Ok(None);
    }
    if socket_raw.len() > crate::core::MAX_HC_SOCKET_PATH_BYTES {
        return Err(format!(
            "Socket path must be <= {} bytes.",
            crate::core::MAX_HC_SOCKET_PATH_BYTES
        ));
    }
    if !socket_raw.starts_with('/') {
        return Err("Socket path must be an absolute path starting with '/'.".to_owned());
    }
    if socket_raw.contains("..") || socket_raw.chars().any(char::is_control) {
        return Err(
            "Socket path must not contain '..' traversal or control characters.".to_owned(),
        );
    }
    Ok(Some(socket_raw.to_owned()))
}

fn parse_optional_herdr_machine(raw: &str) -> Result<Option<String>, String> {
    let hm_raw = raw.trim();
    if hm_raw.is_empty() {
        return Ok(None);
    }
    if hm_raw.len() > crate::core::MAX_HC_HERDR_MACHINE_BYTES {
        return Err(format!(
            "herdr_machine alias must be <= {} bytes.",
            crate::core::MAX_HC_HERDR_MACHINE_BYTES
        ));
    }
    if !hm_raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!(
            "herdr_machine alias '{hm_raw}' contains disallowed characters."
        ));
    }
    Ok(Some(hm_raw.to_owned()))
}

/// Validate the inline `+ CONNECT HC` form and build `HcConnectionRegisterRequest`.
pub fn build_hc_connection_register_request(
    form: &crate::core::HcConnectionRegisterForm,
    expected_rv: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::HcConnectionRegisterRequest, String> {
    let label = form.label.trim();
    if label.is_empty() || label.len() > crate::core::MAX_HC_CONNECTION_LABEL_BYTES {
        return Err(format!(
            "Connection label must be 1..={} characters.",
            crate::core::MAX_HC_CONNECTION_LABEL_BYTES
        ));
    }
    if label.chars().any(char::is_control) {
        return Err("Connection label must not contain control characters.".to_owned());
    }
    let socket_path = parse_optional_hc_socket_path(&form.socket_path)?;
    let herdr_machine = parse_optional_herdr_machine(&form.herdr_machine)?;
    let machine_raw = form.machine.trim();
    let machine = if machine_raw.is_empty() {
        None
    } else {
        Some(kiln_fleet_core::wire_types::MachineLabel::parse(
            machine_raw,
        )?)
    };
    Ok(kiln_fleet_core::wire_types::HcConnectionRegisterRequest {
        id: None,
        label: label.to_owned(),
        owner: None,
        machine,
        socket_path,
        herdr_machine,
        expected_rv,
    })
}

/// Validate a connection ID and build `HcConnectionRemoveRequest` (rejecting `"all"`).
pub fn build_hc_connection_remove_request(
    id: &str,
    expected_rv: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::HcConnectionRemoveRequest, String> {
    let parsed = kiln_fleet_core::wire_types::HcConnectionId::parse(id.trim())?;
    if parsed.is_all() {
        return Err("Cannot remove the built-in 'all' fleet connection.".to_owned());
    }
    Ok(kiln_fleet_core::wire_types::HcConnectionRemoveRequest {
        id: parsed,
        expected_rv,
    })
}
