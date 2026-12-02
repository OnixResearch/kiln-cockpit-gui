//! Batch session claim renewal requests, responses, and operator notice banners.

/// Validate and build a `RenewSessionRequest` for `POST /v1/claims/renew-session`.
pub fn build_renew_session_request(
    session: &str,
    tool: Option<&str>,
    lease_minutes: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::RenewSessionRequest, String> {
    let trimmed = session.trim();
    if trimmed.is_empty() {
        return Err("Session identifier is required for batch renewal.".to_owned());
    }
    if trimmed.len() > crate::core::MAX_SESSION_ID_BYTES
        || trimmed.bytes().any(|b| b.is_ascii_control())
    {
        return Err(
            "Session identifier contains invalid characters or exceeds 128 bytes.".to_owned(),
        );
    }
    let cleaned_tool = match tool.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => {
            if t.len() > crate::core::MAX_SESSION_ID_BYTES
                || t.bytes().any(|b| b.is_ascii_control())
            {
                return Err("Tool filter contains invalid characters.".to_owned());
            }
            Some(t.to_owned())
        }
        None => None,
    };
    if let Some(mins) = lease_minutes
        && mins == 0
    {
        return Err("Lease minutes must be at least 1.".to_owned());
    }
    Ok(kiln_fleet_core::wire_types::RenewSessionRequest {
        session: trimmed.to_owned(),
        tool: cleaned_tool,
        lease_minutes,
    })
}

/// Parse `POST /v1/claims/renew-session` JSON into `RenewSessionResponse`.
#[must_use]
pub fn parse_renew_session_response_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::RenewSessionResponse> {
    serde_json::from_value::<kiln_fleet_core::wire_types::RenewSessionResponse>(value.clone()).ok()
}

/// Format a crisp notice banner summarizing a `RenewSessionResponse`.
#[must_use]
pub fn format_renew_session_notice(
    resp: &kiln_fleet_core::wire_types::RenewSessionResponse,
) -> String {
    if resp.renewed.is_empty() {
        return format!(
            "Session '{}': 0 claims renewed ({} skipped).",
            resp.session,
            resp.skipped.len()
        );
    }
    if let [single] = resp.renewed.as_slice() {
        return format!(
            "Renewed session '{}': {} (fence {} -> {}).",
            resp.session, single.scope, single.previous_fence, single.fence
        );
    }
    let max_fence = resp.renewed.iter().map(|c| c.fence).max().unwrap_or(0);
    if resp.skipped.is_empty() {
        format!(
            "Renewed session '{}': {} claims renewed (max fence {}).",
            resp.session,
            resp.renewed.len(),
            max_fence
        )
    } else {
        format!(
            "Renewed session '{}': {} claims renewed (max fence {}, {} skipped).",
            resp.session,
            resp.renewed.len(),
            max_fence,
            resp.skipped.len()
        )
    }
}

/// Extract the bumped fence token returned by `POST /v1/claims/{id}/renew`.
#[must_use]
pub fn parse_renew_claim_bumped_fence(value: &serde_json::Value) -> Option<u64> {
    value
        .pointer("/claim/fence")
        .or_else(|| value.get("fence"))
        .and_then(serde_json::Value::as_u64)
}

/// Format a single-claim renew notice banner reporting the bumped fence when present.
#[must_use]
pub fn format_renew_claim_notice(
    scope: &str,
    old_fence: u64,
    bumped_fence: Option<u64>,
    lease_minutes: u64,
) -> String {
    match bumped_fence {
        Some(new_fence) => {
            format!("Renewed claim {scope} (+{lease_minutes}m, fence {old_fence} -> {new_fence}).")
        }
        None => format!("Renewed claim {scope} (+{lease_minutes}m, fence {old_fence})."),
    }
}
