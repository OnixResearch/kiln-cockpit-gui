//! Legacy multi-endpoint snapshot assembly for older coordinators lacking `/v1/snapshot`.

#[derive(Default)]
struct LegacyAuxData {
    dispatch_val: Option<serde_json::Value>,
    dispatch_state: String,
    reconcile_plan: Option<crate::core::ReconcilePlanSummary>,
    tokens: Vec<crate::core::ApiTokenView>,
    approvals: Vec<crate::core::PrApprovalView>,
    merge_train: Option<crate::core::MergeTrainStatusView>,
    workload_identity: Option<crate::core::WorkloadIdentityView>,
    mantle_status: Option<crate::core::MantleStatusSnapshot>,
    fleet_pulse: Option<crate::core::FleetPulseSnapshot>,
    projects: Vec<crate::core::ProjectRecordView>,
    cairn_changes: Vec<crate::core::CairnChangeSummaryView>,
    whoami: Option<kiln_fleet_core::wire_types::CallerWhoamiDto>,
    fairness: Option<kiln_fleet_core::wire_types::FairnessStatusDto>,
    presence: Vec<kiln_fleet_core::wire_types::PresenceEntryDto>,
    slurm_status: Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>,
    hc_connections: Vec<kiln_fleet_core::wire_types::HcConnectionProfileDto>,
    hc_connections_rv: u64,
}

async fn fetch_legacy_aux(
    ctx: &crate::client::base::FetchContext<'_>,
    prev: Option<&crate::core::CockpitSnapshot>,
) -> LegacyAuxData {
    let dispatch_val =
        crate::client::query::aux::fetch_dispatch_status(ctx.base_url, ctx.prefix).await;
    let dispatch_state =
        crate::client::query::aux::dispatch_state_from_value(dispatch_val.as_ref())
            .unwrap_or_else(|| "unknown".to_owned());
    let reconcile_plan = crate::client::fetch_reconcile_plan(ctx.base_url).await.ok();
    let tokens = crate::client::query::aux::fetch_tokens(ctx.base_url, ctx.prefix)
        .await
        .unwrap_or_default();
    let approvals = crate::client::query::aux::fetch_approvals(ctx.base_url, ctx.prefix)
        .await
        .unwrap_or_default();
    let merge_train = match crate::client::query::aux::fetch_merge_train_status_conditional(
        ctx.base_url,
        ctx.prefix,
    )
    .await
    {
        Some(crate::core::FetchOutcome::Modified(mt)) => Some(mt),
        Some(crate::core::FetchOutcome::NotModified) => prev.and_then(|s| s.merge_train.clone()),
        None => None,
    };
    let workload_identity = crate::client::query::aux::fetch_workload_identity(ctx.base_url).await;
    let mantle_status = crate::client::query::aux::fetch_mantle_status(ctx.base_url)
        .await
        .or_else(|| prev.and_then(|s| s.mantle_status.clone()));
    let fleet_pulse = crate::client::query::aux::fetch_fleet_pulse(ctx.base_url)
        .await
        .or_else(|| prev.and_then(|s| s.fleet_pulse.clone()));
    let projects =
        match crate::client::query::aux::fetch_projects_conditional(ctx.base_url, ctx.prefix).await
        {
            Some(crate::core::FetchOutcome::Modified(p)) => p,
            Some(crate::core::FetchOutcome::NotModified) => {
                prev.map(|s| s.projects.clone()).unwrap_or_default()
            }
            None => Vec::new(),
        };
    let cairn_changes =
        match crate::client::query::aux::fetch_cairn_changes_conditional(ctx.base_url, ctx.prefix)
            .await
        {
            Some(crate::core::FetchOutcome::Modified(c)) => c,
            Some(crate::core::FetchOutcome::NotModified) => {
                prev.map(|s| s.cairn_changes.clone()).unwrap_or_default()
            }
            None => Vec::new(),
        };
    fetch_legacy_aux_tail(
        ctx,
        prev,
        LegacyAuxData {
            dispatch_val,
            dispatch_state,
            reconcile_plan,
            tokens,
            approvals,
            merge_train,
            workload_identity,
            mantle_status,
            fleet_pulse,
            projects,
            cairn_changes,
            ..LegacyAuxData::default()
        },
    )
    .await
}

async fn fetch_legacy_aux_tail(
    ctx: &crate::client::base::FetchContext<'_>,
    prev: Option<&crate::core::CockpitSnapshot>,
    mut aux: LegacyAuxData,
) -> LegacyAuxData {
    aux.whoami = crate::client::query::aux::fetch_whoami(ctx.base_url, ctx.prefix)
        .await
        .or_else(|| prev.and_then(|s| s.whoami.clone()));
    aux.fairness = crate::client::query::aux::fetch_fairness(ctx.base_url, ctx.prefix)
        .await
        .or_else(|| prev.and_then(|s| s.fairness.clone()));
    aux.presence = crate::client::query::aux::fetch_presence(ctx.base_url, ctx.prefix)
        .await
        .unwrap_or_else(|| prev.map(|s| s.presence.clone()).unwrap_or_default());
    aux.slurm_status =
        match crate::client::query::queue::fetch_slurm_status_global(ctx.base_url).await {
            Some(crate::core::FetchOutcome::Modified(s)) => s,
            Some(crate::core::FetchOutcome::NotModified) | None => {
                prev.and_then(|s| s.slurm_status.clone())
            }
        };
    let (hc_connections, hc_connections_rv) =
        match crate::client::query::nodes::fetch_hc_connections_global(ctx.base_url).await {
            Some(crate::core::FetchOutcome::Modified(list)) => (list.connections, list.rv),
            Some(crate::core::FetchOutcome::NotModified) | None => prev.map_or_else(
                || {
                    (
                        crate::core::synthetic_all_hc_connections_response().connections,
                        0,
                    )
                },
                |s| (s.hc_connections.clone(), s.hc_connections_rv),
            ),
        };
    aux.hc_connections = hc_connections;
    aux.hc_connections_rv = hc_connections_rv;
    aux
}

fn decode_legacy_work(
    work_res: &Result<
        crate::core::FetchOutcome<serde_json::Value>,
        crate::client::wire::ConditionalGetError,
    >,
    prev: Option<&crate::core::CockpitSnapshot>,
) -> (
    Vec<crate::core::WorkRow>,
    std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    crate::core::WorkQueueSummary,
) {
    match work_res {
        Ok(crate::core::FetchOutcome::Modified(val)) => {
            let work = crate::core::parse_work_json(val);
            let (work_meta, work_summary) = crate::core::parse_work_meta_and_summary(val);
            (work, work_meta, work_summary)
        }
        Ok(crate::core::FetchOutcome::NotModified) => prev.map_or_else(Default::default, |s| {
            (s.work.clone(), s.work_meta.clone(), s.work_summary.clone())
        }),
        Err(_) => Default::default(),
    }
}

struct LegacyCoreData {
    machines: Vec<crate::core::MachineRow>,
    claims: Vec<crate::core::ClaimRow>,
    claim_meta: std::collections::BTreeMap<String, crate::core::ClaimItemMeta>,
    work: Vec<crate::core::WorkRow>,
    work_meta: std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    work_summary: crate::core::WorkQueueSummary,
    attempts: Vec<crate::core::AttemptRow>,
    panes: Vec<crate::core::PaneRow>,
    pane_meta: std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
}

async fn fetch_legacy_core(
    ctx: &crate::client::base::FetchContext<'_>,
    prev: Option<&crate::core::CockpitSnapshot>,
    machines_val: &serde_json::Value,
    dispatch_val: Option<&serde_json::Value>,
) -> LegacyCoreData {
    let claims_res =
        crate::client::wire::fetch_json(&format!("{}{}/claims", ctx.base_url, ctx.prefix)).await;
    let work_url = format!("{}{}/work", ctx.base_url, ctx.prefix);
    let work_res = crate::client::wire::fetch_json_conditional(&work_url).await;
    let attempts_res =
        crate::client::wire::fetch_json(&format!("{}{}/attempts", ctx.base_url, ctx.prefix)).await;
    let machines = crate::core::parse_machines_json(machines_val);
    let claims = claims_res
        .as_ref()
        .map(crate::core::parse_claims_json)
        .unwrap_or_default();
    let claim_meta = claims_res
        .as_ref()
        .map(crate::core::parse_claim_meta_json)
        .unwrap_or_default();
    let (work, mut work_meta, work_summary) = decode_legacy_work(&work_res, prev);
    crate::core::enrich_work_meta_with_fallbacks(
        &work,
        &mut work_meta,
        attempts_res.as_ref().ok(),
        dispatch_val,
    );
    let attempts = attempts_res
        .as_ref()
        .map(crate::core::parse_attempts_json)
        .unwrap_or_default();
    let (panes, pane_meta) = match crate::client::query::nodes::fetch_windows(
        ctx.base_url,
        ctx.prefix,
        &machines,
        ctx.connection,
    )
    .await
    {
        crate::core::FetchOutcome::Modified(pair) => pair,
        crate::core::FetchOutcome::NotModified => prev.map_or_else(
            || (Vec::new(), std::collections::BTreeMap::new()),
            |s| (s.panes.clone(), s.pane_meta.clone()),
        ),
    };
    LegacyCoreData {
        machines,
        claims,
        claim_meta,
        work,
        work_meta,
        work_summary,
        attempts,
        panes,
        pane_meta,
    }
}

fn assemble_legacy_snapshot(
    now_ms: u64,
    core: LegacyCoreData,
    aux: LegacyAuxData,
) -> crate::core::CockpitSnapshot {
    crate::core::CockpitSnapshot {
        machines: core.machines,
        claims: core.claims,
        claim_meta: core.claim_meta,
        work: core.work,
        work_meta: core.work_meta,
        work_summary: core.work_summary,
        attempts: core.attempts,
        panes: core.panes,
        pane_meta: core.pane_meta,
        dispatch_state: aux.dispatch_state,
        observed_at_ms: now_ms,
        reconcile_plan: aux.reconcile_plan,
        tokens: aux.tokens,
        approvals: aux.approvals,
        merge_train: aux.merge_train,
        workload_identity: aux.workload_identity,
        mantle_status: aux.mantle_status,
        fleet_pulse: aux.fleet_pulse,
        projects: aux.projects,
        cairn_changes: aux.cairn_changes,
        whoami: aux.whoami,
        fairness: aux.fairness,
        presence: aux.presence,
        slurm_status: aux.slurm_status,
        hc_connections: aux.hc_connections,
        hc_connections_rv: aux.hc_connections_rv,
        ..crate::core::CockpitSnapshot::default()
    }
}

pub(crate) async fn fetch_legacy_snapshot(
    ctx: &crate::client::base::FetchContext<'_>,
    prev: Option<&crate::core::CockpitSnapshot>,
) -> crate::core::CockpitSnapshot {
    let machines_res =
        crate::client::wire::fetch_json(&format!("{}{}/machines", ctx.base_url, ctx.prefix)).await;
    let aux = fetch_legacy_aux(ctx, prev).await;
    match machines_res {
        Ok(machines_val) => {
            let core = fetch_legacy_core(ctx, prev, &machines_val, aux.dispatch_val.as_ref()).await;
            assemble_legacy_snapshot(ctx.now_ms, core, aux)
        }
        Err(err) => crate::core::CockpitSnapshot {
            dispatch_state: "unreachable".to_owned(),
            error: Some(err),
            whoami: aux.whoami,
            ..crate::core::CockpitSnapshot::default()
        },
    }
}
