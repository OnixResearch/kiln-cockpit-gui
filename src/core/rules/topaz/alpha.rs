//! Claim metadata parsing, TTL urgency classification, and active session enumeration.

const MAX_CLAIM_META_ENTRIES: usize = 4_096;
const MS_PER_SECOND: u64 = 1_000;
const MS_PER_MINUTE: u64 = 60_000;
const MS_PER_HOUR: u64 = 3_600_000;

/// Parse claim side-map metadata (`expires_ms`, `holder.{session,tool,host}`) from
/// `/v1/claims` or `/v1/snapshot` `claims` JSON (`{ "claims": [...] }` or bare `[...]`).
#[must_use]
pub fn parse_claim_meta_json(
    value: &serde_json::Value,
) -> std::collections::BTreeMap<String, crate::core::ClaimItemMeta> {
    let mut map = std::collections::BTreeMap::new();
    let Some(items) = value
        .get("claims")
        .and_then(serde_json::Value::as_array)
        .or_else(|| value.as_array())
    else {
        return map;
    };
    for item in items {
        if map.len() >= MAX_CLAIM_META_ENTRIES {
            break;
        }
        let Some(identity) = item
            .get("identity")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if let Some(meta) = crate::core::schema::parse_claim_item_meta_from_value(item) {
            map.insert(identity.to_owned(), meta);
        }
    }
    map
}

/// Derived TTL urgency pill for one active claim row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaimTtlBadge {
    pub label: String,
    pub tone: crate::core::SignalTone,
    pub urgency: kiln_fleet_core::renewal::LeaseUrgency,
}

/// Classify a claim's remaining lease TTL using `kiln_fleet_core::renewal::classify_lease_urgency`
/// into a compact live pill (`42m`, `8m!`, `1m!!`, `EXPIRED`) and semantic [`crate::core::SignalTone`].
#[must_use]
pub fn classify_claim_ttl_badge(expires_ms: u64, now_ms: u64) -> ClaimTtlBadge {
    let urgency = kiln_fleet_core::renewal::classify_lease_urgency(expires_ms, now_ms);
    if urgency == kiln_fleet_core::renewal::LeaseUrgency::Expired {
        return ClaimTtlBadge {
            label: "EXPIRED".to_owned(),
            tone: crate::core::SignalTone::Danger,
            urgency,
        };
    }
    let remaining_ms = expires_ms.saturating_sub(now_ms);
    let duration = if remaining_ms >= MS_PER_HOUR {
        let hours = remaining_ms / MS_PER_HOUR;
        let rem_mins = (remaining_ms % MS_PER_HOUR) / MS_PER_MINUTE;
        if rem_mins > 0 {
            format!("{hours}h{rem_mins:02}m")
        } else {
            format!("{hours}h")
        }
    } else if remaining_ms >= MS_PER_MINUTE {
        let mins = remaining_ms / MS_PER_MINUTE;
        format!("{mins}m")
    } else {
        let secs = remaining_ms.div_ceil(MS_PER_SECOND);
        format!("{secs}s")
    };
    match urgency {
        kiln_fleet_core::renewal::LeaseUrgency::Healthy => ClaimTtlBadge {
            label: duration,
            tone: crate::core::SignalTone::Success,
            urgency,
        },
        kiln_fleet_core::renewal::LeaseUrgency::ExpiringSoon => ClaimTtlBadge {
            label: format!("{duration}!"),
            tone: crate::core::SignalTone::Warning,
            urgency,
        },
        kiln_fleet_core::renewal::LeaseUrgency::Critical => ClaimTtlBadge {
            label: format!("{duration}!!"),
            tone: crate::core::SignalTone::Danger,
            urgency,
        },
        kiln_fleet_core::renewal::LeaseUrgency::Expired => ClaimTtlBadge {
            label: "EXPIRED".to_owned(),
            tone: crate::core::SignalTone::Danger,
            urgency,
        },
    }
}

/// Collect distinct non-empty session identifiers from active claims in deterministic order.
#[must_use]
pub(crate) fn active_claim_sessions(
    claims: &[crate::core::ClaimRow],
    meta: &std::collections::BTreeMap<String, crate::core::ClaimItemMeta>,
) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for c in claims {
        if counts.len() >= MAX_CLAIM_META_ENTRIES {
            break;
        }
        if let Some(session) = meta
            .get(&c.identity)
            .and_then(|m| m.session.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            *counts.entry(session.to_owned()).or_insert(0) += 1;
        }
    }
    counts.into_iter().collect()
}
