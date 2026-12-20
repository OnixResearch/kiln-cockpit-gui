//! Unified `/v1/snapshot` JSON parser and enrichment helpers.

fn enrich_machines_drift_and_conditions(
    machines: &mut [crate::core::MachineRow],
    value: &serde_json::Value,
) {
    let drift_map = value.get("drift").and_then(serde_json::Value::as_object);
    let raw_machines_by_name: std::collections::BTreeMap<&str, &serde_json::Value> = value
        .pointer("/machines/machines")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let name = entry.get("machine").and_then(serde_json::Value::as_str)?;
                    Some((name, entry))
                })
                .collect()
        })
        .unwrap_or_default();

    for m in machines {
        let entry = drift_map
            .and_then(|map| map.get(&m.name))
            .or_else(|| raw_machines_by_name.get(m.name.as_str()).copied());
        if let Some(entry) = entry {
            let drift_obj = entry.get("drift").and_then(serde_json::Value::as_object);
            if m.drift_state.is_none() {
                m.drift_state = drift_obj
                    .and_then(|d| d.get("state"))
                    .and_then(serde_json::Value::as_str)
                    .map(crate::core::schema::clean_inline_text)
                    .filter(|s| !s.is_empty());
            }
            m.drift_detail = super::census::parse_drift_detail(m.drift_state.as_deref(), drift_obj);
            m.conditions = super::census::parse_machine_conditions_from_entry(entry);
        }
    }
}

fn enrich_machines_scheduling(machines: &mut [crate::core::MachineRow], value: &serde_json::Value) {
    let Some(scheduling) = value.get("scheduling") else {
        return;
    };
    let pauses = scheduling
        .get("pauses")
        .and_then(serde_json::Value::as_object);
    let taints = scheduling
        .get("taints")
        .and_then(serde_json::Value::as_object);
    for m in machines {
        if m.pause_reason.is_none()
            && let Some(reason) = pauses
                .and_then(|map| map.get(&m.name))
                .and_then(|c| c.get("Paused"))
                .and_then(|c| c.get("reason"))
                .and_then(serde_json::Value::as_str)
        {
            m.pause_reason = Some(reason.to_owned());
        }
        if m.taint_count == 0
            && let Some(count) = taints
                .and_then(|map| map.get(&m.name))
                .and_then(serde_json::Value::as_array)
                .map(Vec::len)
        {
            m.taint_count = count;
        }
    }
}

fn parse_wrapped_list<T>(
    raw: Option<&serde_json::Value>,
    wrap_key: &str,
    parser: impl FnOnce(&serde_json::Value) -> Vec<T>,
) -> Vec<T> {
    let Some(val) = raw else {
        return Vec::new();
    };
    if val.is_array() {
        parser(&serde_json::json!({ wrap_key: val }))
    } else {
        parser(val)
    }
}

fn enrich_snapshot_work(
    work: &[crate::core::WorkRow],
    value: &serde_json::Value,
) -> (
    std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    crate::core::WorkQueueSummary,
) {
    let (mut work_meta, work_summary) = value
        .get("work")
        .map(crate::core::parse_work_meta_and_summary)
        .unwrap_or_else(|| {
            (
                std::collections::BTreeMap::new(),
                crate::core::schema::empty_work_queue_summary(),
            )
        });
    crate::core::enrich_work_meta_with_fallbacks(
        work,
        &mut work_meta,
        value.get("attempts"),
        value.get("dispatch"),
    );
    (work_meta, work_summary)
}

fn build_enriched_machines(
    base_machines: Vec<kiln_ui_core::fleet_snapshot::MachineSnapshot>,
    value: &serde_json::Value,
) -> Vec<crate::core::MachineRow> {
    let slot_rows = value
        .get("machines")
        .map(crate::core::logic::zeta::cipher::extract_slot_totals)
        .unwrap_or_default();
    let mut machines = super::census::machine_rows_from_snapshots(base_machines, &slot_rows);
    enrich_machines_drift_and_conditions(&mut machines, value);
    enrich_machines_scheduling(&mut machines, value);
    machines
}

fn build_enriched_claims(
    mut claims: Vec<crate::core::ClaimRow>,
    value: &serde_json::Value,
) -> (
    Vec<crate::core::ClaimRow>,
    std::collections::BTreeMap<String, crate::core::ClaimItemMeta>,
) {
    let claim_meta = match value.get("claims") {
        Some(raw_claims) => {
            crate::core::enrich_claim_scopes(&mut claims, raw_claims);
            crate::core::parse_claim_meta_json(raw_claims)
        }
        None => std::collections::BTreeMap::new(),
    };
    (claims, claim_meta)
}

fn attach_optional_snapshot_views(
    snap: &mut crate::core::CockpitSnapshot,
    value: &serde_json::Value,
) {
    snap.attempts = value
        .get("attempts")
        .map(crate::core::parse_attempts_json)
        .unwrap_or_default();
    snap.finalizer_pending_keys = super::census::parse_finalizer_pending_keys_map(value);
    snap.tokens = parse_wrapped_list(
        value.get("tokens"),
        "tokens",
        crate::core::parse_tokens_json,
    );
    snap.approvals = parse_wrapped_list(
        value.get("approvals"),
        "approvals",
        crate::core::parse_approvals_json,
    );
    snap.merge_train = value
        .get("merge_train")
        .and_then(crate::core::parse_merge_train_status_json);
    snap.projects = parse_wrapped_list(
        value.get("projects"),
        "projects",
        crate::core::parse_projects_json,
    );
    snap.cairn_changes = parse_wrapped_list(
        value.get("cairn_changes").or_else(|| value.get("cairn")),
        "changes",
        crate::core::parse_cairn_changes_json,
    );
    snap.slurm_status = value
        .get("slurm")
        .and_then(crate::core::parse_slurm_status_json);
    snap.decisions = value
        .get("decisions")
        .map(crate::core::upgrade::parse_decisions_json)
        .unwrap_or_default();
    snap.fleet_pulse = value
        .get("fleet_pulse")
        .and_then(crate::core::parse_fleet_pulse_json);
    snap.rising_tide_matrix = value
        .get("rising_tide_matrix")
        .and_then(|raw| crate::core::parse_rising_tide_matrix_json(raw).ok());
}

/// Parse a unified `/v1/snapshot` (or `/api/fleet/snapshot`) JSON response via
/// `kiln_ui_core::fleet_snapshot::parse_unified_snapshot_json` and enrich slots, attempts,
/// scheduling fallback fields, drift conditions, finalizer keys, and dispatch state.
#[must_use]
pub fn parse_snapshot_json(raw: &str, observed_at_ms: u64) -> Option<crate::core::CockpitSnapshot> {
    let base = kiln_ui_core::fleet_snapshot::parse_unified_snapshot_json(raw, observed_at_ms)?;
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let machines = build_enriched_machines(base.machines, &value);
    let (work_meta, work_summary) = enrich_snapshot_work(&base.work, &value);
    let (claims, claim_meta) = build_enriched_claims(base.claims, &value);
    let dispatch_state = value
        .get("dispatch_state")
        .or_else(|| value.pointer("/dispatch/state"))
        .and_then(serde_json::Value::as_str)
        .map_or(base.dispatch_state, ToOwned::to_owned);

    let mut snap = crate::core::CockpitSnapshot {
        machines,
        claims,
        claim_meta,
        work: base.work,
        work_meta,
        work_summary,
        attempts: Vec::new(),
        panes: base.panes,
        pane_meta: std::collections::BTreeMap::new(),
        dispatch_state,
        error: base.error,
        observed_at_ms: base.observed_at_ms,
        head_rv: base.head_rv,
        finalizers: base.finalizers,
        finalizer_pending_keys: std::collections::BTreeMap::new(),
        reconcile_plan: None,
        tokens: Vec::new(),
        approvals: Vec::new(),
        merge_train: None,
        workload_identity: None,
        mantle_status: None,
        fleet_pulse: None,
        rising_tide_matrix: None,
        builders_online: 0,
        builders_total: 0,
        last_heartbeat_ms: 0,
        projects: Vec::new(),
        cairn_changes: Vec::new(),
        whoami: None,
        fairness: None,
        presence: Vec::new(),
        slurm_status: None,
        hc_connections: Vec::new(),
        hc_connections_rv: 0,
        decisions: Vec::new(),
    };
    attach_optional_snapshot_views(&mut snap, &value);
    Some(snap)
}
