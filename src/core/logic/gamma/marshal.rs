//! Work cancellation, Herdr window input, and merge-train control request builders.

fn parse_machine_and_pane(
    machine: &str,
    pane_id: &str,
) -> Result<
    (
        kiln_fleet_core::wire_types::MachineLabel,
        kiln_fleet_core::wire_types::PaneHandle,
    ),
    String,
> {
    let m = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    let p = kiln_fleet_core::wire_types::PaneHandle::parse(pane_id.trim())?;
    Ok((m, p))
}

/// Build `(subpath, WorkCancelRequest)` for `POST /v1/work/{work_id}/cancel`.
pub fn build_cancel_work_typed(
    work_id: &str,
    reason: &str,
) -> Result<(String, kiln_fleet_core::wire_types::WorkCancelRequest), String> {
    let id = super::craft::validate_work_id(work_id)?;
    if reason.chars().any(|ch| ch.is_control() && ch != '\t') {
        return Err("cancel reason contains disallowed control characters".to_owned());
    }
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err("cancel reason must not be empty".to_owned());
    }
    if trimmed.len() > crate::core::MAX_WORK_CANCEL_REASON_BYTES {
        return Err(format!(
            "cancel reason exceeds {} bytes",
            crate::core::MAX_WORK_CANCEL_REASON_BYTES
        ));
    }
    Ok((
        format!("/work/{id}/cancel"),
        kiln_fleet_core::wire_types::WorkCancelRequest {
            reason: trimmed.to_owned(),
        },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/cancel`.
#[cfg(test)]
pub fn build_cancel_work_request(
    work_id: &str,
    reason: &str,
) -> Result<(String, serde_json::Value), String> {
    let (path, req) = build_cancel_work_typed(work_id, reason)?;
    Ok((path, crate::core::schema::serialize_wire_request(&req)?))
}

/// Build `(subpath, WindowSendTextRequest)` for `POST /v1/machines/{machine}/windows/{pane_id}/send`.
pub fn build_window_send_typed(
    machine: &str,
    pane_id: &str,
    text: &str,
) -> Result<(String, kiln_fleet_core::wire_types::WindowSendTextRequest), String> {
    let (m, p) = parse_machine_and_pane(machine, pane_id)?;
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("window send text contains disallowed control characters".to_owned());
    }
    if text.trim().is_empty() {
        return Err("window send text must not be empty".to_owned());
    }
    if text.len() > crate::core::MAX_WINDOW_SEND_BYTES {
        return Err(format!(
            "window send text exceeds {} bytes",
            crate::core::MAX_WINDOW_SEND_BYTES
        ));
    }
    Ok((
        format!("/machines/{m}/windows/{p}/send"),
        kiln_fleet_core::wire_types::WindowSendTextRequest {
            text: text.to_owned(),
        },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/machines/{machine}/windows/{pane_id}/send`.
#[cfg(test)]
pub fn build_window_send_request(
    machine: &str,
    pane_id: &str,
    text: &str,
) -> Result<(String, serde_json::Value), String> {
    let (path, req) = build_window_send_typed(machine, pane_id, text)?;
    Ok((path, crate::core::schema::serialize_wire_request(&req)?))
}

/// Build `(subpath, WindowSendKeysRequest)` for `POST /v1/machines/{machine}/windows/{pane_id}/keys`.
pub fn build_window_keys_typed(
    machine: &str,
    pane_id: &str,
    keys: &[String],
) -> Result<(String, kiln_fleet_core::wire_types::WindowSendKeysRequest), String> {
    let (m, p) = parse_machine_and_pane(machine, pane_id)?;
    if keys.is_empty() || keys.len() > crate::core::MAX_WINDOW_KEYS {
        return Err(format!(
            "keys must contain 1..={} entries",
            crate::core::MAX_WINDOW_KEYS
        ));
    }
    let mut cleaned = Vec::with_capacity(keys.len());
    for key in keys {
        let k = crate::core::schema::clean_inline_text(key);
        if k.is_empty() {
            return Err("window key entry must not be empty".to_owned());
        }
        cleaned.push(k);
    }
    Ok((
        format!("/machines/{m}/windows/{p}/keys"),
        kiln_fleet_core::wire_types::WindowSendKeysRequest { keys: cleaned },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/machines/{machine}/windows/{pane_id}/keys`.
#[cfg(test)]
pub fn build_window_keys_request(
    machine: &str,
    pane_id: &str,
    keys: &[String],
) -> Result<(String, serde_json::Value), String> {
    let (path, req) = build_window_keys_typed(machine, pane_id, keys)?;
    Ok((path, crate::core::schema::serialize_wire_request(&req)?))
}

/// Build `(subpath, payload)` for `POST /v1/machines/{machine}/windows/{pane_id}/interrupt`.
pub fn build_window_interrupt_request(
    machine: &str,
    pane_id: &str,
) -> Result<(String, serde_json::Value), String> {
    let (m, p) = parse_machine_and_pane(machine, pane_id)?;
    Ok((
        format!("/machines/{m}/windows/{p}/interrupt"),
        serde_json::json!({}),
    ))
}

/// Build typed [`kiln_fleet_core::wire_types::MergeTrainPauseRequest`] for `POST /v1/merge-train/pause`.
#[must_use]
pub fn build_merge_train_pause_request(
    actor: Option<&str>,
    reason: Option<&str>,
) -> kiln_fleet_core::wire_types::MergeTrainPauseRequest {
    kiln_fleet_core::wire_types::MergeTrainPauseRequest {
        actor: actor
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty()),
        reason: reason
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty()),
    }
}

/// Build typed [`kiln_fleet_core::wire_types::MergeTrainResumeRequest`] for `POST /v1/merge-train/resume`.
#[must_use]
pub fn build_merge_train_resume_request(
    actor: Option<&str>,
) -> kiln_fleet_core::wire_types::MergeTrainResumeRequest {
    kiln_fleet_core::wire_types::MergeTrainResumeRequest {
        actor: actor
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty()),
    }
}

/// Build typed [`kiln_fleet_core::wire_types::MergeTrainDequeueRequest`] for `POST /v1/merge-train/dequeue`.
#[must_use]
pub fn build_merge_train_dequeue_request(
    pr_number: u64,
    actor: Option<&str>,
    reason: Option<&str>,
) -> kiln_fleet_core::wire_types::MergeTrainDequeueRequest {
    kiln_fleet_core::wire_types::MergeTrainDequeueRequest {
        pr_number,
        actor: actor
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty()),
        reason: reason
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty()),
    }
}

/// Build typed [`kiln_fleet_core::wire_types::MergeTrainFlushRequest`] for `POST /v1/merge-train/flush`.
#[must_use]
pub fn build_merge_train_flush_request(
    actor: Option<&str>,
) -> kiln_fleet_core::wire_types::MergeTrainFlushRequest {
    kiln_fleet_core::wire_types::MergeTrainFlushRequest {
        actor: actor
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty()),
    }
}
