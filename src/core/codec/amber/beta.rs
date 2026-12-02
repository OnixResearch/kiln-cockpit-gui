//! Workload identity, remediation plan, live policy, and autoscale decision codecs.

const MS_PER_SECOND: u64 = 1_000;
const MAX_MACHINE_SLOT_OVERRIDES: usize = 4_096;

/// Parse `/.well-known/openid-configuration` + `/.well-known/jwks.json` into a
/// read-only [`crate::core::WorkloadIdentityView`]. Fails closed on malformed discovery or JWKS.
#[must_use]
pub fn parse_workload_identity_json(
    discovery: &serde_json::Value,
    jwks: &serde_json::Value,
) -> Option<crate::core::WorkloadIdentityView> {
    let issuer = super::alpha::non_empty_clean_str(discovery, "issuer")?;
    let jwks_uri = super::alpha::non_empty_clean_str(discovery, "jwks_uri")?;
    if (!issuer.starts_with("https://") && !issuer.starts_with("http://"))
        || (!jwks_uri.starts_with("https://") && !jwks_uri.starts_with("http://"))
    {
        return None;
    }
    let keys = jwks.get("keys").and_then(serde_json::Value::as_array)?;
    if !keys.iter().all(serde_json::Value::is_object) {
        return None;
    }
    let active_kid = keys
        .iter()
        .find_map(|key| super::alpha::non_empty_clean_str(key, "kid").map(ToOwned::to_owned));
    Some(crate::core::WorkloadIdentityView {
        issuer: issuer.to_owned(),
        jwks_uri: jwks_uri.to_owned(),
        key_count: keys.len(),
        active_kid,
    })
}

/// Parse a read-only `POST /v1/remediate/plan` (or `/api/fleet/remediate/plan`) response.
/// Fails closed when `fingerprint` or a valid `decision.outcome` is missing.
#[must_use]
pub fn parse_remediation_plan_json(
    value: &serde_json::Value,
) -> Option<crate::core::RemediationPreview> {
    let fingerprint = super::alpha::non_empty_clean_str(value, "fingerprint")?.to_owned();
    let decision = value.get("decision")?;
    let outcome = super::alpha::non_empty_clean_str(decision, "outcome")?;
    let reason = match outcome {
        "disabled" => "automated remediation is disabled by policy".to_owned(),
        "branch_not_eligible" => {
            let branch = super::alpha::non_empty_clean_str(decision, "branch")?;
            format!("branch '{branch}' is not eligible for auto-remediation")
        }
        "skip_active_duplicate" => {
            let active_candidate =
                super::alpha::non_empty_clean_str(decision, "active_candidate_id")?;
            format!("active repair already running for candidate '{active_candidate}'")
        }
        "defer_cooldown" => {
            let retry_after_ms = decision
                .get("retry_after_ms")
                .and_then(serde_json::Value::as_u64)?;
            if retry_after_ms >= MS_PER_SECOND {
                format!(
                    "cooldown active (retry after {}s)",
                    retry_after_ms / MS_PER_SECOND
                )
            } else {
                format!("cooldown active (retry after {retry_after_ms}ms)")
            }
        }
        "enqueue_repair_work" => {
            let prompt_summary = super::alpha::non_empty_clean_str(decision, "prompt_summary")?;
            let attempt = decision
                .get("attempt_number")
                .and_then(serde_json::Value::as_u64);
            let priority = super::alpha::non_empty_clean_str(decision, "priority_label");
            match (attempt, priority) {
                (Some(n), Some(prio)) => format!("attempt #{n} ({prio}): {prompt_summary}"),
                (Some(n), None) => format!("attempt #{n}: {prompt_summary}"),
                _ => prompt_summary.to_owned(),
            }
        }
        "escalate_operator" => {
            let raw_reason = super::alpha::non_empty_clean_str(decision, "reason")?;
            match decision
                .get("attempts_exhausted")
                .and_then(serde_json::Value::as_u64)
            {
                Some(n) if n > 0 => format!("{raw_reason} (attempts exhausted: {n})"),
                _ => raw_reason.to_owned(),
            }
        }
        _ => return None,
    };
    Some(crate::core::RemediationPreview {
        fingerprint,
        action: outcome.to_owned(),
        reason,
    })
}

/// Parse a `POST /v1/config/reload` (or `/api/fleet/config/reload`) response or
/// inner policy object into a fail-closed [`crate::core::LivePolicyView`].
#[must_use]
pub fn parse_live_policy_json(value: &serde_json::Value) -> Option<crate::core::LivePolicyView> {
    let policy = match value.get("policy") {
        Some(inner) => inner.as_object()?,
        None => value.as_object()?,
    };
    let generation = policy
        .get("generation")
        .and_then(serde_json::Value::as_u64)?;
    let is_autonomous_reconcile = policy
        .get("autonomous_reconcile")
        .and_then(serde_json::Value::as_bool)?;
    let is_auto_remediate = policy
        .get("auto_remediate")
        .and_then(serde_json::Value::as_bool)?;
    let mut machine_slot_overrides = std::collections::BTreeMap::new();
    if let Some(raw_overrides) = policy.get("machine_slot_overrides") {
        let map = raw_overrides.as_object()?;
        for (raw_key, raw_slots) in map {
            if machine_slot_overrides.len() >= MAX_MACHINE_SLOT_OVERRIDES {
                break;
            }
            let machine = raw_key.trim();
            if machine.is_empty() || machine.chars().any(char::is_control) {
                return None;
            }
            let slots = raw_slots
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n <= crate::core::MAX_MACHINE_SLOT_CAP)?;
            machine_slot_overrides.insert(machine.to_owned(), slots);
        }
    }
    Some(crate::core::LivePolicyView {
        generation,
        autonomous_reconcile: is_autonomous_reconcile,
        auto_remediate: is_auto_remediate,
        machine_slot_overrides,
    })
}

/// Parse a `POST /v1/compute/scale/plan` (`{"decision": ...}`),
/// `POST /v1/compute/scale/apply` (`{"report": {"decision": ...}}`), or raw
/// decision JSON payload into a fail-closed [`crate::core::AutoscaleDecisionView`].
#[must_use]
pub fn parse_autoscale_decision_json(
    value: &serde_json::Value,
) -> Option<crate::core::AutoscaleDecisionView> {
    let decision = if let Some(report) = value.get("report") {
        report.get("decision")?
    } else if let Some(inner) = value.get("decision") {
        inner
    } else {
        value
    };
    if !decision.is_object() {
        return None;
    }
    let pool_id = super::alpha::non_empty_clean_str(decision, "pool_id")?.to_owned();
    let action = super::alpha::non_empty_clean_str(decision, "action")?;
    let reason = super::alpha::non_empty_clean_str(decision, "reason")?.to_owned();
    let (delta, current_workers, target_workers) = match action {
        "scale_up" | "scale_down" => {
            let delta = super::alpha::opt_u32(decision, "delta")?;
            let current_workers = super::alpha::opt_u32(decision, "current_workers")?;
            let target_workers = super::alpha::opt_u32(decision, "target_workers")?;
            (delta, current_workers, target_workers)
        }
        "hold" => {
            let current_workers = super::alpha::opt_u32(decision, "current_workers")?;
            (0, current_workers, current_workers)
        }
        "cooldown_active" => {
            let _retry_after_ms = decision
                .get("retry_after_ms")
                .and_then(serde_json::Value::as_u64)?;
            let current_workers = super::alpha::opt_u32(decision, "current_workers").unwrap_or(0);
            (0, current_workers, current_workers)
        }
        "budget_capped" => {
            let current_workers = super::alpha::opt_u32(decision, "current_workers")?;
            let _max_affordable = super::alpha::opt_u32(decision, "max_affordable_workers")?;
            (0, current_workers, current_workers)
        }
        _ => return None,
    };
    Some(crate::core::AutoscaleDecisionView {
        pool_id,
        action: action.to_owned(),
        delta,
        current_workers,
        target_workers,
        reason,
    })
}
