//! Machine conditions, drift detail parsing, machine filters, and finalizer key extraction.

/// Extract normalized `/status/conditions` entries from a drift or machine JSON object.
#[must_use]
pub fn parse_machine_conditions_from_entry(
    entry: &serde_json::Value,
) -> Vec<crate::core::MachineConditionSummary> {
    let raw_conditions = entry
        .pointer("/status/conditions")
        .or_else(|| entry.get("conditions"))
        .and_then(serde_json::Value::as_array);
    let Some(rows) = raw_conditions else {
        return Vec::new();
    };
    rows.iter()
        .take(crate::core::MAX_CONDITIONS_PER_MACHINE)
        .filter_map(|cond| {
            let obj = cond.as_object()?;
            let kind = obj
                .get("kind")
                .and_then(serde_json::Value::as_str)
                .map(crate::core::schema::clean_inline_text)
                .filter(|s| !s.is_empty())?;
            let status = obj
                .get("status")
                .and_then(serde_json::Value::as_str)
                .map(crate::core::schema::clean_inline_text)
                .filter(|s| !s.is_empty())?;
            let observed_generation = obj
                .get("observed_generation")
                .and_then(serde_json::Value::as_u64);
            let reason = obj
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .map(crate::core::schema::clean_inline_text)
                .unwrap_or_default();
            Some(crate::core::MachineConditionSummary {
                kind,
                status,
                observed_generation,
                reason,
            })
        })
        .collect()
}

pub(super) fn parse_drift_detail(
    drift_state: Option<&str>,
    drift_obj: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Option<String> {
    match (drift_state, drift_obj) {
        (Some("in_sync"), Some(d)) => {
            let rev = d
                .get("rev")
                .and_then(serde_json::Value::as_str)
                .map(crate::core::logic::zeta::cipher::short_rev);
            let generation = d.get("generation").and_then(serde_json::Value::as_u64);
            match (rev, generation) {
                (Some(r), Some(g)) if !r.is_empty() => Some(format!("rev {r} gen {g}")),
                (Some(r), None) if !r.is_empty() => Some(format!("rev {r}")),
                _ => None,
            }
        }
        (Some("drifted"), Some(d)) => {
            let exp_rev = d
                .get("expected_rev")
                .and_then(serde_json::Value::as_str)
                .map(crate::core::logic::zeta::cipher::short_rev)
                .filter(|s| !s.is_empty());
            let obs_rev = d
                .get("observed_rev")
                .and_then(serde_json::Value::as_str)
                .map(crate::core::logic::zeta::cipher::short_rev)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "none".to_owned());
            let exp_gen = d
                .get("expected_generation")
                .and_then(serde_json::Value::as_u64);
            let obs_gen = d
                .get("observed_generation")
                .and_then(serde_json::Value::as_u64);
            match (exp_rev, obs_gen, exp_gen) {
                (Some(exp), Some(og), Some(eg)) => {
                    Some(format!("rev {obs_rev}->{exp} gen {og}/{eg}"))
                }
                (Some(exp), _, _) => Some(format!("rev {obs_rev}->{exp}")),
                (None, Some(og), Some(eg)) => Some(format!("gen {og}/{eg}")),
                _ => None,
            }
        }
        (Some("degraded" | "unknown"), Some(d)) => d
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// Format a compact badge label for one machine condition (e.g. `READY=T`, `SYNCED=F`).
#[must_use]
pub fn format_condition_badge_label(cond: &crate::core::MachineConditionSummary) -> String {
    let short_status = match cond.status.to_ascii_lowercase().as_str() {
        "true" => "T".to_owned(),
        "false" => "F".to_owned(),
        "unknown" => "?".to_owned(),
        other => other.to_uppercase(),
    };
    format!("{}={short_status}", cond.kind.to_uppercase())
}

/// Map a machine condition to its semantic [`kiln_ui_core::identity::SignalTone`].
/// Note that `degraded=true` is `Danger` and `degraded=false` is `Success`.
#[must_use]
pub fn condition_signal_tone(
    cond: &crate::core::MachineConditionSummary,
) -> kiln_ui_core::identity::SignalTone {
    let status = cond.status.to_ascii_lowercase();
    if cond.kind.eq_ignore_ascii_case("degraded") {
        match status.as_str() {
            "true" => kiln_ui_core::identity::SignalTone::Danger,
            "false" => kiln_ui_core::identity::SignalTone::Success,
            _ => kiln_ui_core::identity::SignalTone::Queued,
        }
    } else {
        match status.as_str() {
            "true" => kiln_ui_core::identity::SignalTone::Success,
            "false" if cond.kind.eq_ignore_ascii_case("synced") => {
                kiln_ui_core::identity::SignalTone::Warning
            }
            "false" => kiln_ui_core::identity::SignalTone::Danger,
            _ => kiln_ui_core::identity::SignalTone::Queued,
        }
    }
}

/// Format a human-readable single-line condition summary for a machine.
#[must_use]
pub fn format_machine_conditions_summary(
    conditions: &[crate::core::MachineConditionSummary],
) -> String {
    if conditions.is_empty() {
        return String::new();
    }
    conditions
        .iter()
        .map(|cond| {
            let should_show_reason = !cond.reason.is_empty()
                && (!cond.status.eq_ignore_ascii_case("true")
                    || cond.kind.eq_ignore_ascii_case("degraded"));
            if should_show_reason {
                format!("{}={} ({})", cond.kind, cond.status, cond.reason)
            } else {
                format!("{}={}", cond.kind, cond.status)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns `true` when `filter` matches any machine field, drift detail, pause, or condition.
#[must_use]
pub fn machine_matches_filter(m: &crate::core::MachineRow, filter: &str) -> bool {
    crate::core::matches_filter(filter, &m.name)
        || crate::core::matches_filter(filter, &m.health)
        || m.drift_state
            .as_deref()
            .is_some_and(|d| crate::core::matches_filter(filter, d))
        || m.drift_detail
            .as_deref()
            .is_some_and(|d| crate::core::matches_filter(filter, d))
        || m.pause_reason
            .as_deref()
            .is_some_and(|r| crate::core::matches_filter(filter, r))
        || m.conditions.iter().any(|c| {
            crate::core::matches_filter(filter, &c.kind)
                || crate::core::matches_filter(filter, &c.status)
                || crate::core::matches_filter(filter, &c.reason)
        })
}

pub(super) fn machine_rows_from_snapshots(
    snapshots: Vec<kiln_ui_core::fleet_snapshot::MachineSnapshot>,
    slot_rows: &[(u64, u64)],
) -> Vec<crate::core::MachineRow> {
    snapshots
        .into_iter()
        .enumerate()
        .map(|(idx, s)| {
            let (free_slots, cap_slots) = slot_rows.get(idx).copied().unwrap_or((0, 0));
            crate::core::MachineRow {
                name: s.name,
                health: s.health,
                draining: s.draining,
                cpu_pct: s.cpu_pct,
                mem_pct: s.mem_pct,
                gpu_pct: s.gpu_pct,
                overloaded: s.overloaded,
                free_slots,
                cap_slots,
                drift_state: s.drift_state,
                drift_detail: None,
                conditions: Vec::new(),
                pause_reason: s.pause_reason,
                taint_count: s.taint_count,
            }
        })
        .collect()
}

pub(super) fn parse_finalizer_pending_keys_map(
    value: &serde_json::Value,
) -> std::collections::BTreeMap<String, Vec<String>> {
    let Some(map) = value
        .get("finalizers")
        .and_then(serde_json::Value::as_object)
    else {
        return std::collections::BTreeMap::new();
    };
    map.iter()
        .filter_map(|(attempt, state)| {
            let keys: Vec<String> = state
                .get("pending")
                .and_then(serde_json::Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|s| crate::core::is_valid_finalizer_key(s))
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            (!keys.is_empty()).then(|| (attempt.clone(), keys))
        })
        .collect()
}

#[must_use]
pub fn parse_machines_json(value: &serde_json::Value) -> Vec<crate::core::MachineRow> {
    let snapshots = kiln_ui_core::fleet_snapshot::parse_machines_json(&value.to_string());
    let slot_rows = crate::core::logic::zeta::cipher::extract_slot_totals(value);
    let mut rows = machine_rows_from_snapshots(snapshots, &slot_rows);
    if let Some(raw_machines) = value.get("machines").and_then(serde_json::Value::as_array) {
        for (row, raw) in rows
            .iter_mut()
            .zip(raw_machines.iter().filter(|v| v.is_object()))
        {
            row.conditions = parse_machine_conditions_from_entry(raw);
            let drift_obj = raw.get("drift").and_then(serde_json::Value::as_object);
            row.drift_detail = parse_drift_detail(row.drift_state.as_deref(), drift_obj);
        }
    }
    rows
}
