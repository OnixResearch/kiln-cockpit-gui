//! Atomic in-place watch delta applier for machines, scheduling, finalizers, and bookmarks.

fn apply_machine_drift_delta(
    snapshot: &mut crate::core::CockpitSnapshot,
    ev: &crate::core::WatchEventFrame,
) -> Result<(), String> {
    let raw = ev
        .payload_json
        .as_deref()
        .ok_or_else(|| "machine_drift delta missing payload_json".to_owned())?;
    let val: serde_json::Value = serde_json::from_str(raw)
        .map_err(|_| "machine_drift delta invalid payload_json".to_owned())?;
    let Some(drift_obj) = val.get("drift").and_then(serde_json::Value::as_object) else {
        return Err(
            "machine spec changed; full resync required for drift classification".to_owned(),
        );
    };
    let drift_state = drift_obj
        .get("state")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty());
    let drift_detail = super::census::parse_drift_detail(drift_state.as_deref(), Some(drift_obj));
    let conditions = super::census::parse_machine_conditions_from_entry(&val);
    let machine = snapshot
        .machines
        .iter_mut()
        .find(|m| m.name == ev.key)
        .ok_or_else(|| format!("unknown machine '{}' in drift delta", ev.key))?;
    machine.drift_state = drift_state;
    machine.drift_detail = drift_detail;
    machine.conditions = conditions;
    Ok(())
}

fn apply_machine_scheduling_delta(
    snapshot: &mut crate::core::CockpitSnapshot,
    ev: &crate::core::WatchEventFrame,
) -> Result<(), String> {
    let raw = ev
        .payload_json
        .as_deref()
        .ok_or_else(|| "machine_scheduling delta missing payload_json".to_owned())?;
    let val: serde_json::Value = serde_json::from_str(raw)
        .map_err(|_| "machine_scheduling delta invalid payload_json".to_owned())?;
    let machine = snapshot
        .machines
        .iter_mut()
        .find(|m| m.name == ev.key)
        .ok_or_else(|| format!("unknown machine '{}' in scheduling delta", ev.key))?;
    if val.as_str() == Some("Active") {
        let was_paused = machine.pause_reason.is_some();
        machine.pause_reason = None;
        if was_paused {
            machine.draining = false;
        }
        return Ok(());
    }
    if let Some(reason) = val
        .pointer("/Paused/reason")
        .and_then(serde_json::Value::as_str)
    {
        machine.pause_reason = Some(crate::core::schema::clean_inline_text(reason));
        machine.draining = true;
        return Ok(());
    }
    if let Some(taints) = val.as_array() {
        machine.taint_count = taints.len();
        return Ok(());
    }
    Err("unrecognized machine_scheduling payload".to_owned())
}

fn apply_finalizer_delta(
    snapshot: &mut crate::core::CockpitSnapshot,
    ev: &crate::core::WatchEventFrame,
) -> Result<(), String> {
    match ev.kind.as_str() {
        "deleted" => {
            snapshot.finalizers.retain(|f| f.attempt != ev.key);
            snapshot.finalizer_pending_keys.remove(&ev.key);
            Ok(())
        }
        "added" | "modified" => {
            let raw = ev
                .payload_json
                .as_deref()
                .ok_or_else(|| "finalizer delta missing payload_json".to_owned())?;
            let val: serde_json::Value = serde_json::from_str(raw)
                .map_err(|_| "finalizer delta invalid payload_json".to_owned())?;
            let (row, pending_keys) = super::trace::parse_finalizer_row_from_value(&ev.key, &val)
                .ok_or_else(|| "finalizer delta malformed".to_owned())?;
            if pending_keys.is_empty() {
                snapshot.finalizer_pending_keys.remove(&row.attempt);
            } else {
                snapshot
                    .finalizer_pending_keys
                    .insert(row.attempt.clone(), pending_keys);
            }
            if let Some(existing) = snapshot
                .finalizers
                .iter_mut()
                .find(|f| f.attempt == row.attempt)
            {
                *existing = row;
            } else {
                snapshot.finalizers.push(row);
            }
            Ok(())
        }
        other => Err(format!("unsupported finalizer watch kind '{other}'")),
    }
}

fn apply_watch_resource_event(
    next_snapshot: &mut crate::core::CockpitSnapshot,
    ev: &crate::core::WatchEventFrame,
) -> Result<(), String> {
    match ev.resource.as_str() {
        "claim" => super::trace::apply_claim_delta(next_snapshot, ev),
        "machine_drift" => apply_machine_drift_delta(next_snapshot, ev),
        "machine_scheduling" => apply_machine_scheduling_delta(next_snapshot, ev),
        "finalizer" => apply_finalizer_delta(next_snapshot, ev),
        "disruption_budget" => Ok(()),
        other => Err(format!("watch resource '{other}' requires full resync")),
    }
}

/// Pure, atomic in-place incremental watch-delta applier for `kiln-cockpit-gui`.
#[must_use]
pub fn apply_watch_batch(
    snapshot: &mut crate::core::CockpitSnapshot,
    last_rv: u64,
    batch: &crate::core::WatchPollBatch,
    observed_at_ms: u64,
) -> crate::core::DeltaApplyOutcome {
    if batch.resync_required {
        return crate::core::DeltaApplyOutcome::FullResyncRequired {
            reason: "410 resync_required".to_owned(),
        };
    }
    if batch.head_rv < last_rv {
        return crate::core::DeltaApplyOutcome::FullResyncRequired {
            reason: format!(
                "watch head_rv {} regressed below last_rv {}",
                batch.head_rv, last_rv
            ),
        };
    }

    let mut next_snapshot = snapshot.clone();
    let mut cursor_rv = last_rv;
    let mut deltas_applied = 0usize;
    let mut has_bookmark_updated = false;

    for ev in &batch.events {
        let is_bookmark = ev.kind == "bookmark" || ev.resource == "bookmark";
        if ev.rv < cursor_rv {
            return crate::core::DeltaApplyOutcome::FullResyncRequired {
                reason: format!("non-monotonic watch event rv {} < {}", ev.rv, cursor_rv),
            };
        }
        if is_bookmark {
            if ev.rv > cursor_rv {
                cursor_rv = ev.rv;
                has_bookmark_updated = true;
            }
            continue;
        }
        if ev.rv <= cursor_rv {
            return crate::core::DeltaApplyOutcome::FullResyncRequired {
                reason: format!(
                    "replayed or duplicate watch event rv {} <= {}",
                    ev.rv, cursor_rv
                ),
            };
        }
        if let Err(reason) = apply_watch_resource_event(&mut next_snapshot, ev) {
            return crate::core::DeltaApplyOutcome::FullResyncRequired { reason };
        }
        cursor_rv = cursor_rv.max(ev.rv);
        deltas_applied = deltas_applied.saturating_add(1);
    }

    let next_rv = cursor_rv.max(batch.bookmark_rv).max(batch.head_rv);
    if next_rv > last_rv {
        has_bookmark_updated = true;
    }
    next_snapshot.head_rv = next_rv;
    next_snapshot.observed_at_ms = observed_at_ms;
    next_snapshot.error = None;
    *snapshot = next_snapshot;

    crate::core::DeltaApplyOutcome::Applied {
        cursor_rv: next_rv,
        deltas_applied,
        bookmark_updated: has_bookmark_updated,
    }
}
