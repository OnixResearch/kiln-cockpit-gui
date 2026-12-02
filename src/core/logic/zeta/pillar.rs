//! PR approval, live policy reload, remediation apply, and finalizer force-clear request builders.

/// Build validated `(subpath, payload)` for `POST {prefix}/approvals/{id}/approve`.
pub fn build_decide_pr_approval_request(
    approval_id: &str,
    expected_candidate_id: &str,
    approve: bool,
    reason: Option<&str>,
) -> Result<(String, serde_json::Value), String> {
    let id = approval_id.trim();
    if !super::cipher::is_valid_finalizer_or_token_id(id) {
        return Err("Invalid PR approval ID (expected [A-Za-z0-9_-]{1,128}).".to_owned());
    }
    if expected_candidate_id.chars().any(char::is_control) {
        return Err("Expected candidate ID must not contain control characters.".to_owned());
    }
    let cand = expected_candidate_id.trim();
    if cand.is_empty() || cand.len() > crate::core::MAX_FINALIZER_OR_TOKEN_ID_BYTES {
        return Err("Expected candidate ID is required.".to_owned());
    }
    let mut body = serde_json::json!({
        "expected_candidate_id": cand,
        "approve": approve,
    });
    if let Some(raw_reason) = reason {
        if raw_reason.chars().any(char::is_control) {
            return Err("Approval reason must not contain control characters.".to_owned());
        }
        let trimmed = raw_reason.trim();
        if !trimmed.is_empty()
            && let Some(map) = body.as_object_mut()
        {
            map.insert(
                "reason".to_owned(),
                serde_json::Value::String(trimmed.to_owned()),
            );
        }
    }
    Ok((format!("/approvals/{id}/approve"), body))
}

/// Build validated JSON body for `POST {prefix}/config/reload`.
pub fn build_reload_config_payload(
    machine_slot: Option<&(String, u32)>,
    autonomous_reconcile: Option<bool>,
    auto_remediate: Option<bool>,
    reload_from_disk: bool,
) -> Result<serde_json::Value, String> {
    let mut body = serde_json::Map::new();
    if reload_from_disk {
        body.insert("reload_from_disk".to_owned(), serde_json::Value::Bool(true));
    }
    if let Some((machine, max_slots)) = machine_slot {
        let label = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
        if *max_slots > crate::core::MAX_MACHINE_SLOT_CAP {
            return Err(format!(
                "Machine slot cap {max_slots} exceeds MAX_MACHINE_SLOT_CAP ({}).",
                crate::core::MAX_MACHINE_SLOT_CAP
            ));
        }
        body.insert(
            "machine_slots".to_owned(),
            serde_json::json!([{ "machine": label.as_str(), "max_slots": max_slots }]),
        );
    }
    if let Some(is_enabled) = autonomous_reconcile {
        body.insert(
            "autonomous_reconcile".to_owned(),
            serde_json::Value::Bool(is_enabled),
        );
    }
    if let Some(is_enabled) = auto_remediate {
        body.insert(
            "auto_remediate".to_owned(),
            serde_json::Value::Bool(is_enabled),
        );
    }
    Ok(serde_json::Value::Object(body))
}

/// Build validated JSON body for `POST {prefix}/remediate/apply`.
pub fn build_remediate_apply_payload(
    spec: &crate::core::RemediateApplySpec<'_>,
) -> Result<serde_json::Value, String> {
    let repo = crate::core::schema::validate_repo_slug(spec.repository)?.into_inner();
    let branch_clean = crate::core::schema::clean_inline_text(spec.branch);
    if branch_clean.is_empty() {
        return Err("Remediation branch must not be empty.".to_owned());
    }
    let rev_clean = crate::core::schema::clean_inline_text(spec.revision);
    if rev_clean.is_empty() {
        return Err("Remediation revision must not be empty.".to_owned());
    }
    let cand_clean = crate::core::schema::clean_inline_text(spec.candidate_id);
    if cand_clean.is_empty() {
        return Err("Remediation candidate_id must not be empty.".to_owned());
    }
    let summary_clean = crate::core::schema::clean_inline_text(spec.error_summary);
    if summary_clean.is_empty() {
        return Err("Remediation error_summary must not be empty.".to_owned());
    }
    let gate_clean = crate::core::schema::clean_inline_text(spec.gate_name);
    let source = if gate_clean.is_empty() {
        serde_json::json!({ "kind": "nix_eval" })
    } else {
        serde_json::json!({ "kind": "check_gate", "gate_name": gate_clean })
    };
    Ok(serde_json::json!({
        "report": {
            "repository": repo,
            "branch": branch_clean,
            "revision": rev_clean,
            "candidate_id": cand_clean,
            "source": source,
            "error_summary": summary_clean,
        }
    }))
}

/// Build the validated subpath and JSON payload for `POST {prefix}/finalizers/{id}/force-clear`.
pub fn build_force_clear_request(
    attempt_id: &str,
    key: &str,
    reason: &str,
) -> Result<(String, serde_json::Value), String> {
    let attempt = attempt_id.trim();
    if !super::cipher::is_valid_finalizer_or_token_id(attempt) {
        return Err("invalid attempt id for finalizer force-clear".to_owned());
    }
    let normalized_key = key.trim();
    if !super::cipher::is_valid_finalizer_key(normalized_key) {
        return Err(format!("unsupported finalizer key '{normalized_key}'"));
    }
    let normalized_reason = super::cipher::normalize_force_clear_reason(reason)?;
    Ok((
        format!("/finalizers/{attempt}/force-clear"),
        serde_json::json!({
            "key": normalized_key,
            "reason": normalized_reason,
        }),
    ))
}

/// Collect the ordered, deduplicated finalizer keys eligible for operator force-clear
/// on a `terminating` or `finalizer_stuck` finalizer row (rejecting `running` and `terminal`).
#[must_use]
pub fn finalizer_clearable_keys(
    fin: &crate::core::FinalizerRow,
    pending_keys_map: &std::collections::BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let phase = fin.phase.trim().to_ascii_lowercase();
    if !matches!(phase.as_str(), "terminating" | "finalizer_stuck") {
        return Vec::new();
    }
    let mut keys = Vec::with_capacity(crate::core::VALID_FINALIZER_KEYS.len());
    if let Some(stuck) = fin.stuck_key.as_deref()
        && super::cipher::is_valid_finalizer_key(stuck)
    {
        keys.push(stuck.to_owned());
    }
    if let Some(pending) = pending_keys_map.get(&fin.attempt) {
        for key in pending {
            if super::cipher::is_valid_finalizer_key(key)
                && !keys.iter().any(|existing| existing == key)
                && keys.len() < crate::core::VALID_FINALIZER_KEYS.len()
            {
                keys.push(key.clone());
            }
        }
    }
    keys
}
