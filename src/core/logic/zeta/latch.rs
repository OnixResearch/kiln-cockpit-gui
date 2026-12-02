//! Machine, claim, attempt, and token mutation request builders.

/// Build validated `(subpath, payload)` for `POST {prefix}/machines/{name}/drain`.
pub fn build_drain_machine_request(
    machine: &str,
    draining: bool,
) -> Result<(String, serde_json::Value), String> {
    let label = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    Ok((
        format!("/machines/{label}/drain"),
        serde_json::json!({
            "draining": draining,
            "reason": "kiln-cockpit-gui operator action",
        }),
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/machines/{name}/pause`.
pub fn build_pause_machine_request(
    machine: &str,
    reason: &str,
) -> Result<(String, serde_json::Value), String> {
    let label = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    if reason.chars().any(char::is_control) {
        return Err("Pause reason must be single-line with no control characters.".to_owned());
    }
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err("Pause reason is required.".to_owned());
    }
    if trimmed.len() > crate::core::MAX_MACHINE_REASON_BYTES {
        return Err(format!(
            "Pause reason exceeds {} bytes.",
            crate::core::MAX_MACHINE_REASON_BYTES
        ));
    }
    Ok((
        format!("/machines/{label}/pause"),
        serde_json::json!({ "reason": trimmed }),
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/machines/{name}/resume`.
pub fn build_resume_machine_request(machine: &str) -> Result<(String, serde_json::Value), String> {
    let label = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    Ok((format!("/machines/{label}/resume"), serde_json::json!({})))
}

/// Build validated `(subpath, payload, renew_minutes)` for `POST {prefix}/claims/{id}/renew`.
pub fn build_renew_claim_request(
    identity: &str,
    fence: u64,
    scope: &str,
) -> Result<(String, serde_json::Value, u64), String> {
    let id = kiln_fleet_core::wire_types::HexIdentity::parse(identity.trim())?;
    let renew_minutes = crate::core::claim_renew_minutes_for_scope(scope);
    Ok((
        format!("/claims/{id}/renew"),
        serde_json::json!({
            "fence": fence,
            "lease_minutes": renew_minutes,
        }),
        renew_minutes,
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/claims/{id}/release`.
pub fn build_release_claim_request(
    identity: &str,
    fence: u64,
) -> Result<(String, serde_json::Value), String> {
    let id = kiln_fleet_core::wire_types::HexIdentity::parse(identity.trim())?;
    Ok((
        format!("/claims/{id}/release"),
        serde_json::json!({
            "fence": fence,
            "note": "released from kiln-cockpit-gui",
        }),
    ))
}

/// Verify the `outcome` field returned by `POST /v1/claims/{id}/{renew,release}` on HTTP 200.
pub fn check_claim_mutation_outcome(
    expected: &str,
    response: &serde_json::Value,
) -> Result<(), String> {
    let Some(outcome) = response.get("outcome") else {
        return Ok(());
    };
    if outcome.as_str() == Some(expected) {
        return Ok(());
    }
    if let Some(tag) = outcome.as_str() {
        return Err(format!(
            "Claim mutation did not succeed (server outcome: {tag}). Reload latest claims and retry."
        ));
    }
    if let Some(obj) = outcome.as_object()
        && let Some((variant, detail)) = obj.iter().next()
    {
        return Err(format!(
            "Claim mutation rejected by coordinator ({variant}: {}). Reload latest claims and retry.",
            crate::core::schema::clean_inline_text(&detail.to_string())
        ));
    }
    Err(format!(
        "Claim mutation returned unexpected outcome: {}",
        crate::core::schema::clean_inline_text(&outcome.to_string())
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/attempts/{id}/prompt`.
pub fn build_attempt_prompt_request(
    attempt_id: &str,
    raw: &str,
) -> Result<(String, serde_json::Value), String> {
    let id = kiln_fleet_core::wire_types::HexIdentity::parse(attempt_id.trim())?;
    let payload = crate::core::build_attempt_prompt_payload(raw)?;
    Ok((format!("/attempts/{id}/prompt"), payload))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/attempts/{id}/interrupt`.
pub fn build_attempt_interrupt_request(
    attempt_id: &str,
) -> Result<(String, serde_json::Value), String> {
    let id = kiln_fleet_core::wire_types::HexIdentity::parse(attempt_id.trim())?;
    Ok((
        format!("/attempts/{id}/interrupt"),
        serde_json::json!({ "reason": "kiln-cockpit-gui operator interrupt" }),
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/tokens/{id}/revoke`.
pub fn build_revoke_token_request(token_id: &str) -> Result<(String, serde_json::Value), String> {
    let id = token_id.trim();
    if !super::cipher::is_valid_finalizer_or_token_id(id) {
        return Err("Invalid token ID for revocation (expected [A-Za-z0-9_-]{1,128}).".to_owned());
    }
    Ok((format!("/tokens/{id}/revoke"), serde_json::json!({})))
}
