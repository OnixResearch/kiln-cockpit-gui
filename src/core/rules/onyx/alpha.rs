//! Herdr connection profile decoding, ordering, resolution, and UI badge formatting.

/// Synthetic built-in `"all"` fleet connection profile returned as a graceful 404 fallback
/// when talking to older coordinators without `/v1/hc/connections`.
#[must_use]
pub fn synthetic_all_hc_connection_profile() -> kiln_fleet_core::wire_types::HcConnectionProfileDto
{
    kiln_fleet_core::wire_types::HcConnectionProfileDto {
        id: kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID.to_owned(),
        owner: kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID.to_owned(),
        label: "All Fleet Hosts".to_owned(),
        scope: kiln_fleet_core::wire_types::HcConnectionScope::All,
        backend: "herdr".to_owned(),
        machine: None,
        socket_path: None,
        herdr_machine: None,
        active: true,
        source: "builtin".to_owned(),
        created_at_ms: 0,
    }
}

/// Synthetic `HcConnectionsListResponse` containing only the built-in `"all"` profile.
#[must_use]
pub fn synthetic_all_hc_connections_response()
-> kiln_fleet_core::wire_types::HcConnectionsListResponse {
    kiln_fleet_core::wire_types::HcConnectionsListResponse {
        rv: 0,
        active_principal: String::new(),
        connections: vec![synthetic_all_hc_connection_profile()],
    }
}

/// Parse `GET /v1/hc/connections` JSON into `HcConnectionsListResponse`.
#[must_use]
pub fn parse_hc_connections_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::HcConnectionsListResponse> {
    if !value.is_object() {
        return None;
    }
    value
        .get("connections")
        .and_then(serde_json::Value::as_array)?;
    serde_json::from_value::<kiln_fleet_core::wire_types::HcConnectionsListResponse>(value.clone())
        .ok()
}

/// Parse `POST /v1/hc/connections/register` JSON (either bare `HcConnectionProfileDto`
/// or `{ "connection": ... }` / `{ "profile": ... }`).
#[must_use]
pub fn parse_hc_connection_profile_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::HcConnectionProfileDto> {
    let target = value
        .get("connection")
        .or_else(|| value.get("profile"))
        .unwrap_or(value);
    serde_json::from_value::<kiln_fleet_core::wire_types::HcConnectionProfileDto>(target.clone())
        .ok()
}

/// Return the ordered list of `hc` connections for the View 2 selector strip,
/// always ensuring the built-in `"all"` fleet profile appears first without duplicates.
#[must_use]
pub fn effective_hc_connections(
    connections: &[kiln_fleet_core::wire_types::HcConnectionProfileDto],
) -> Vec<kiln_fleet_core::wire_types::HcConnectionProfileDto> {
    let all_profile = connections
        .iter()
        .find(|c| {
            c.scope == kiln_fleet_core::wire_types::HcConnectionScope::All
                || c.id
                    .eq_ignore_ascii_case(kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID)
        })
        .cloned()
        .unwrap_or_else(synthetic_all_hc_connection_profile);
    let mut out = Vec::with_capacity(connections.len().saturating_add(1));
    out.push(all_profile);
    for conn in connections {
        if conn.scope == kiln_fleet_core::wire_types::HcConnectionScope::All
            || conn
                .id
                .eq_ignore_ascii_case(kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID)
        {
            continue;
        }
        out.push(conn.clone());
    }
    out
}

/// Normalize an optional `hc` connection selector into `Ok(None)` for `"all"`/empty,
/// or `Ok(Some(HcConnectionId))` for a validated per-user connection ID.
pub fn normalize_hc_connection_param(
    connection: Option<&str>,
) -> Result<Option<kiln_fleet_core::wire_types::HcConnectionId>, String> {
    let Some(raw) = connection else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case(kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID)
    {
        return Ok(None);
    }
    let parsed = kiln_fleet_core::wire_types::HcConnectionId::parse(trimmed)?;
    if parsed.is_all() {
        Ok(None)
    } else {
        Ok(Some(parsed))
    }
}

/// Resolve `active_id` against the latest `connections` list, falling back cleanly
/// to `"all"` when a previously selected per-user connection is removed or unavailable.
#[must_use]
pub fn resolve_active_hc_connection(
    active_id: &str,
    connections: &[kiln_fleet_core::wire_types::HcConnectionProfileDto],
) -> String {
    let trimmed = active_id.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case(kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID)
    {
        return kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID.to_owned();
    }
    if let Some(found) = connections
        .iter()
        .find(|c| c.id.eq_ignore_ascii_case(trimmed))
    {
        found.id.clone()
    } else {
        kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID.to_owned()
    }
}

/// Look up the `HcConnectionProfileDto` matching `active_id` (case-insensitive).
#[must_use]
pub fn find_hc_connection_profile<'a>(
    active_id: &str,
    connections: &'a [kiln_fleet_core::wire_types::HcConnectionProfileDto],
) -> Option<&'a kiln_fleet_core::wire_types::HcConnectionProfileDto> {
    let trimmed = active_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    connections
        .iter()
        .find(|c| c.id.eq_ignore_ascii_case(trimmed))
}

/// Format the clickable chip text for View 2's `HC CONNECTION` selector strip:
/// `ALL (FLEET)` for `"all"` or `<label> · @<owner>` for per-user profiles.
#[must_use]
pub fn format_hc_connection_chip_label(
    profile: &kiln_fleet_core::wire_types::HcConnectionProfileDto,
) -> String {
    if profile.scope == kiln_fleet_core::wire_types::HcConnectionScope::All
        || profile
            .id
            .eq_ignore_ascii_case(kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID)
    {
        return "ALL (FLEET)".to_owned();
    }
    let label = crate::core::schema::clean_inline_text(&profile.label);
    let display = if label.is_empty() {
        profile.id.clone()
    } else {
        label
    };
    let owner = crate::core::schema::clean_inline_text(&profile.owner);
    if owner.is_empty() {
        display
    } else {
        format!("{display} · @{owner}")
    }
}

/// Format the Rio terminal header badge for the active `hc` connection:
/// `HC: ALL` vs `HC: <label>`.
#[must_use]
pub fn format_hc_connection_header_badge(
    active_id: &str,
    connections: &[kiln_fleet_core::wire_types::HcConnectionProfileDto],
) -> String {
    let trimmed = active_id.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case(kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID)
    {
        return "HC: ALL".to_owned();
    }
    if let Some(profile) = find_hc_connection_profile(trimmed, connections) {
        let label = crate::core::schema::clean_inline_text(&profile.label);
        if !label.is_empty() {
            return format!("HC: {label}");
        }
    }
    format!("HC: {trimmed}")
}

/// Returns `true` when `profile` is a dynamic per-user connection eligible for `REMOVE`.
#[must_use]
pub fn is_removable_hc_connection(
    profile: &kiln_fleet_core::wire_types::HcConnectionProfileDto,
) -> bool {
    profile.scope == kiln_fleet_core::wire_types::HcConnectionScope::User
        && profile.source.eq_ignore_ascii_case("dynamic")
        && !profile
            .id
            .eq_ignore_ascii_case(kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID)
}
