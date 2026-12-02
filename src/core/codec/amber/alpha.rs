//! Reconcile plan, API token, and PR approval JSON codecs plus shared codec helpers.

pub(crate) fn non_empty_clean_str<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    let text = value.get(key).and_then(serde_json::Value::as_str)?.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

pub(crate) fn non_empty_json_string(value: Option<&serde_json::Value>) -> Option<String> {
    value
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
}

pub(crate) fn opt_u32(value: &serde_json::Value, key: &str) -> Option<u32> {
    value
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

pub(crate) fn clean_string_list(arr: Option<&Vec<serde_json::Value>>) -> Vec<String> {
    arr.map(|items| {
        items
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

/// Parse a read-only `GET /v1/reconcile/plan` (or `/api/fleet/reconcile/plan`) response.
#[must_use]
pub fn parse_reconcile_plan_json(
    value: &serde_json::Value,
) -> Option<crate::core::ReconcilePlanSummary> {
    if value.get("drift_plan").is_none()
        && value.get("finalizer_plan").is_none()
        && value.get("dry_run").is_none()
    {
        return None;
    }
    let is_dry_run = value
        .get("dry_run")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let drift_plan = value.get("drift_plan");
    let drift_actions = drift_plan
        .and_then(|d| d.get("actions"))
        .and_then(serde_json::Value::as_array);
    let drift_action_count = drift_actions.map_or(0, Vec::len);
    let halt_reason = drift_actions.and_then(|actions| {
        actions.iter().find_map(|action| {
            action.get("halt_rollout").map(|halt| {
                halt.get("reason").map_or_else(
                    || "rollout halted".to_owned(),
                    crate::core::schema::format_halt_reason,
                )
            })
        })
    });
    let is_halted = halt_reason.is_some();

    let count_hosts = |key: &str| -> usize {
        drift_plan
            .and_then(|d| d.get(key))
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len)
    };

    let fin_plan = value.get("finalizer_plan");
    let finalizer_action_count = fin_plan
        .and_then(|f| f.get("actions"))
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    let terminating_attempts = fin_plan
        .and_then(|f| f.get("terminating_attempts"))
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let stuck_attempts = fin_plan
        .and_then(|f| f.get("stuck_attempts"))
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);

    Some(crate::core::ReconcilePlanSummary {
        dry_run: is_dry_run,
        drift_action_count,
        halted: is_halted,
        halt_reason,
        finalizer_action_count,
        terminating_attempts,
        stuck_attempts,
        in_sync_count: count_hosts("in_sync_hosts"),
        drifted_count: count_hosts("drifted_hosts"),
        degraded_count: count_hosts("degraded_hosts"),
    })
}

/// Parse redacted `GET /v1/tokens` (or `/api/fleet/tokens`) JSON payload.
/// Fails closed on malformed entries and never stores plaintext secrets or digests.
#[must_use]
pub fn parse_tokens_json(value: &serde_json::Value) -> Vec<crate::core::ApiTokenView> {
    let Some(rows) = value.get("tokens").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|item| {
            if !item.is_object() {
                return None;
            }
            let token_id = non_empty_clean_str(item, "token_id")?.to_owned();
            let owner = non_empty_clean_str(item, "owner")?.to_owned();
            let role = non_empty_clean_str(item, "role")?.to_owned();
            let label = item
                .get("label")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let allowed_repos = item
                .get("allowed_repos")
                .and_then(serde_json::Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let created_ms = item
                .get("created_ms")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let expires_ms = item
                .get("expires_ms")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let revoked_at_ms = item
                .get("revoked_at_ms")
                .and_then(serde_json::Value::as_u64);
            Some(crate::core::ApiTokenView {
                token_id,
                label,
                owner,
                role,
                allowed_repos,
                created_ms,
                expires_ms,
                revoked_at_ms,
            })
        })
        .collect()
}

/// Parse `GET /v1/approvals` (or `/api/fleet/approvals`) JSON payload.
/// Fails closed on entries missing required identity, candidate, or status fields.
#[must_use]
pub fn parse_approvals_json(value: &serde_json::Value) -> Vec<crate::core::PrApprovalView> {
    let Some(rows) = value.get("approvals").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|item| {
            if !item.is_object() {
                return None;
            }
            let approval_id = non_empty_clean_str(item, "approval_id")?.to_owned();
            let repository = non_empty_clean_str(item, "repository")?.to_owned();
            let pull_request_number = item
                .get("pull_request_number")
                .and_then(serde_json::Value::as_u64)?;
            let candidate_id = non_empty_clean_str(item, "candidate_id")?.to_owned();
            let status = non_empty_clean_str(item, "status")?.to_owned();
            let revision = item
                .get("revision")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let author = item
                .get("author")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let decided_by = item
                .get("decided_by")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .map(ToOwned::to_owned);
            let reason = item
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .map(ToOwned::to_owned);
            Some(crate::core::PrApprovalView {
                approval_id,
                repository,
                pull_request_number,
                candidate_id,
                revision,
                author,
                status,
                decided_by,
                reason,
            })
        })
        .collect()
}
