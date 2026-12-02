//! Operator presence heartbeats, viewer indicators, and Cairn BLAKE3 digesting.

const MAX_PRESENCE_VIEWERS: usize = 256;

/// Build a `PresenceHeartbeatRequest` reflecting the operator's currently viewed tab, pane, or Cairn change.
#[must_use]
pub fn build_presence_heartbeat_request(
    tab: crate::core::CockpitTab,
    active_pane: Option<(&str, &str)>,
    active_cairn: Option<(&str, &str)>,
) -> kiln_fleet_core::wire_types::PresenceHeartbeatRequest {
    kiln_fleet_core::wire_types::PresenceHeartbeatRequest {
        view: tab.as_str().to_owned(),
        machine: active_pane.map(|(m, _)| m.to_owned()),
        pane_id: active_pane.map(|(_, p)| p.to_owned()),
        repository: active_cairn.map(|(r, _)| r.to_owned()),
        change_id: active_cairn.map(|(_, c)| c.to_owned()),
    }
}

/// Parse `GET /v1/presence` JSON (`{ "entries": [...] }` or bare array) into `PresenceEntryDto` rows.
#[must_use]
pub fn parse_presence_list_json(
    value: &serde_json::Value,
) -> Vec<kiln_fleet_core::wire_types::PresenceEntryDto> {
    let entries_val = value.get("entries").unwrap_or(value);
    serde_json::from_value::<Vec<kiln_fleet_core::wire_types::PresenceEntryDto>>(
        entries_val.clone(),
    )
    .unwrap_or_default()
}

/// Collect other users currently viewing `(machine, pane_id)` from active presence entries.
#[must_use]
pub fn viewers_for_pane(
    presence: &[kiln_fleet_core::wire_types::PresenceEntryDto],
    machine: &str,
    pane_id: &str,
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
) -> Vec<String> {
    let mut handles = Vec::with_capacity(presence.len().min(MAX_PRESENCE_VIEWERS));
    for entry in presence {
        if handles.len() >= MAX_PRESENCE_VIEWERS {
            break;
        }
        if entry.target_machine.as_deref() == Some(machine)
            && entry.pane_id.as_deref() == Some(pane_id)
            && !super::alpha::principal_matches_whoami(&entry.principal, whoami)
        {
            let h = super::alpha::format_user_handle(&entry.principal);
            if !handles.contains(&h) {
                handles.push(h);
            }
        }
    }
    handles
}

/// Collect other users currently inspecting Cairn change `(repository, change_id)`.
#[must_use]
pub fn viewers_for_cairn_change(
    presence: &[kiln_fleet_core::wire_types::PresenceEntryDto],
    repository: &str,
    change_id: &str,
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
) -> Vec<String> {
    let mut handles = Vec::with_capacity(presence.len().min(MAX_PRESENCE_VIEWERS));
    for entry in presence {
        if handles.len() >= MAX_PRESENCE_VIEWERS {
            break;
        }
        if entry.repository.as_deref() == Some(repository)
            && entry.change_id.as_deref() == Some(change_id)
            && !super::alpha::principal_matches_whoami(&entry.principal, whoami)
        {
            let h = super::alpha::format_user_handle(&entry.principal);
            if !handles.contains(&h) {
                handles.push(h);
            }
        }
    }
    handles
}

/// Format a subtle `"viewing: @bob"` indicator when other users match an item's presence.
#[must_use]
pub fn format_viewing_indicator(viewers: &[String]) -> Option<String> {
    let first = viewers.first()?;
    match viewers.len() {
        1 => Some(format!("viewing: {first}")),
        2 => {
            let second = viewers.get(1).map_or("", String::as_str);
            Some(format!("viewing: {first}, {second}"))
        }
        n => {
            let second = viewers.get(1).map_or("", String::as_str);
            Some(format!(
                "viewing: {first}, {second} +{}",
                n.saturating_sub(2)
            ))
        }
    }
}

/// Compute lowercase 64-char hex BLAKE3 digest of a Cairn artifact body for CAS `expected_blake3`.
#[must_use]
pub fn compute_artifact_blake3(content: &str) -> String {
    blake3::hash(content.as_bytes()).to_hex().to_string()
}
