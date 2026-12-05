//! Conditional and full cockpit snapshot fetch orchestration.

async fn hydrate_windows_and_hc(
    ctx: &crate::client::base::FetchContext<'_>,
    snap: &mut crate::core::CockpitSnapshot,
    prev: Option<&crate::core::CockpitSnapshot>,
) {
    match crate::client::query::nodes::fetch_windows(
        ctx.base_url,
        ctx.prefix,
        &snap.machines,
        ctx.connection,
    )
    .await
    {
        crate::core::FetchOutcome::Modified((panes, pane_meta)) => {
            snap.panes = panes;
            snap.pane_meta = pane_meta;
        }
        crate::core::FetchOutcome::NotModified => {
            if let Some(prev_snap) = prev {
                snap.panes = prev_snap.panes.clone();
                snap.pane_meta = prev_snap.pane_meta.clone();
            }
        }
    }
    match crate::client::query::nodes::fetch_hc_connections_global(ctx.base_url).await {
        Some(crate::core::FetchOutcome::Modified(hc_list)) => {
            snap.hc_connections = hc_list.connections;
            snap.hc_connections_rv = hc_list.rv;
        }
        Some(crate::core::FetchOutcome::NotModified) => {
            if let Some(prev_snap) = prev {
                snap.hc_connections = prev_snap.hc_connections.clone();
                snap.hc_connections_rv = prev_snap.hc_connections_rv;
            }
        }
        None => {
            if let Some(prev_snap) = prev {
                snap.hc_connections = prev_snap.hc_connections.clone();
                snap.hc_connections_rv = prev_snap.hc_connections_rv;
            } else {
                snap.hc_connections =
                    crate::core::synthetic_all_hc_connections_response().connections;
            }
        }
    }
}

async fn hydrate_governance_and_cairn(
    ctx: &crate::client::base::FetchContext<'_>,
    snap: &mut crate::core::CockpitSnapshot,
    prev: Option<&crate::core::CockpitSnapshot>,
) {
    snap.reconcile_plan = crate::client::fetch_reconcile_plan(ctx.base_url)
        .await
        .ok()
        .or_else(|| prev.and_then(|s| s.reconcile_plan.clone()));
    if let Some(tokens) = crate::client::query::aux::fetch_tokens(ctx.base_url, ctx.prefix).await {
        snap.tokens = tokens;
    } else if snap.tokens.is_empty()
        && let Some(prev_snap) = prev
    {
        snap.tokens = prev_snap.tokens.clone();
    }
    if let Some(approvals) =
        crate::client::query::aux::fetch_approvals(ctx.base_url, ctx.prefix).await
    {
        snap.approvals = approvals;
    } else if snap.approvals.is_empty()
        && let Some(prev_snap) = prev
    {
        snap.approvals = prev_snap.approvals.clone();
    }
    match crate::client::query::aux::fetch_merge_train_status_conditional(ctx.base_url, ctx.prefix)
        .await
    {
        Some(crate::core::FetchOutcome::Modified(merge_train)) => {
            snap.merge_train = Some(merge_train);
        }
        Some(crate::core::FetchOutcome::NotModified) | None if snap.merge_train.is_none() => {
            snap.merge_train = prev.and_then(|s| s.merge_train.clone());
        }
        Some(crate::core::FetchOutcome::NotModified) | None => {}
    }
    snap.workload_identity = crate::client::query::aux::fetch_workload_identity(ctx.base_url)
        .await
        .or_else(|| prev.and_then(|s| s.workload_identity.clone()));
    snap.mantle_status = crate::client::query::aux::fetch_mantle_status(ctx.base_url)
        .await
        .or_else(|| prev.and_then(|s| s.mantle_status.clone()));
    snap.fleet_pulse = crate::client::query::aux::fetch_fleet_pulse(ctx.base_url)
        .await
        .or_else(|| prev.and_then(|s| s.fleet_pulse.clone()));
    hydrate_projects_and_cairn(ctx, snap, prev).await;
}

async fn hydrate_projects_and_cairn(
    ctx: &crate::client::base::FetchContext<'_>,
    snap: &mut crate::core::CockpitSnapshot,
    prev: Option<&crate::core::CockpitSnapshot>,
) {
    match crate::client::query::aux::fetch_projects_conditional(ctx.base_url, ctx.prefix).await {
        Some(crate::core::FetchOutcome::Modified(projects)) => snap.projects = projects,
        Some(crate::core::FetchOutcome::NotModified) | None => {
            if snap.projects.is_empty()
                && let Some(prev_snap) = prev
            {
                snap.projects = prev_snap.projects.clone();
            }
        }
    }
    match crate::client::query::aux::fetch_cairn_changes_conditional(ctx.base_url, ctx.prefix).await
    {
        Some(crate::core::FetchOutcome::Modified(cairn_changes)) => {
            snap.cairn_changes = cairn_changes;
        }
        Some(crate::core::FetchOutcome::NotModified) | None => {
            if snap.cairn_changes.is_empty()
                && let Some(prev_snap) = prev
            {
                snap.cairn_changes = prev_snap.cairn_changes.clone();
            }
        }
    }
}

async fn hydrate_modified_snapshot(
    ctx: &crate::client::base::FetchContext<'_>,
    mut snap: crate::core::CockpitSnapshot,
    prev: Option<&crate::core::CockpitSnapshot>,
) -> crate::core::CockpitSnapshot {
    let dispatch_val =
        crate::client::query::aux::fetch_dispatch_status(ctx.base_url, ctx.prefix).await;
    if let Some(dispatch) =
        crate::client::query::aux::dispatch_state_from_value(dispatch_val.as_ref())
    {
        snap.dispatch_state = dispatch;
    }
    crate::core::enrich_work_meta_with_fallbacks(
        &snap.work,
        &mut snap.work_meta,
        None,
        dispatch_val.as_ref(),
    );
    hydrate_windows_and_hc(ctx, &mut snap, prev).await;
    hydrate_governance_and_cairn(ctx, &mut snap, prev).await;
    snap.whoami = crate::client::query::aux::fetch_whoami(ctx.base_url, ctx.prefix)
        .await
        .or_else(|| prev.and_then(|s| s.whoami.clone()));
    snap.fairness = crate::client::query::aux::fetch_fairness(ctx.base_url, ctx.prefix)
        .await
        .or_else(|| prev.and_then(|s| s.fairness.clone()));
    snap.presence = crate::client::query::aux::fetch_presence(ctx.base_url, ctx.prefix)
        .await
        .unwrap_or_else(|| prev.map(|s| s.presence.clone()).unwrap_or_default());
    match crate::client::query::queue::fetch_slurm_status_global(ctx.base_url).await {
        Some(crate::core::FetchOutcome::Modified(slurm_status)) => snap.slurm_status = slurm_status,
        Some(crate::core::FetchOutcome::NotModified) => {
            if let Some(prev_snap) = prev {
                snap.slurm_status = prev_snap.slurm_status.clone();
            }
        }
        None => {
            if snap.slurm_status.is_none() {
                snap.slurm_status = prev.and_then(|s| s.slurm_status.clone());
            }
        }
    }
    snap
}

async fn fetch_snapshot_inner(
    ctx: &crate::client::base::FetchContext<'_>,
    prev: Option<&crate::core::CockpitSnapshot>,
    snap_url: &str,
) -> crate::core::FetchOutcome<crate::core::CockpitSnapshot> {
    match crate::client::wire::fetch_text_conditional(snap_url).await {
        Ok(crate::core::FetchOutcome::NotModified) => {
            let Some(prev_snap) = prev else {
                return crate::core::FetchOutcome::NotModified;
            };
            let mut next = prev_snap.clone();
            next.observed_at_ms = ctx.now_ms;
            next.error = None;
            let has_primary_change =
                crate::client::query::aux::refresh_unchanged_windows_and_cairn(ctx, &mut next)
                    .await;
            let has_aux_change =
                crate::client::query::aux::refresh_unchanged_meta(ctx, &mut next).await;
            if has_primary_change || has_aux_change {
                crate::core::FetchOutcome::Modified(next)
            } else {
                crate::core::FetchOutcome::NotModified
            }
        }
        Ok(crate::core::FetchOutcome::Modified(raw)) => {
            let snap = match crate::core::parse_snapshot_json(&raw, ctx.now_ms) {
                Some(parsed) => hydrate_modified_snapshot(ctx, parsed, prev).await,
                None => crate::client::query::fallback::fetch_legacy_snapshot(ctx, prev).await,
            };
            crate::core::FetchOutcome::Modified(snap)
        }
        Err(crate::client::wire::ConditionalGetError::NotFound) => {
            crate::core::FetchOutcome::Modified(
                crate::client::query::fallback::fetch_legacy_snapshot(ctx, prev).await,
            )
        }
        Err(crate::client::wire::ConditionalGetError::Other(err)) => {
            crate::core::FetchOutcome::Modified(crate::core::CockpitSnapshot {
                dispatch_state: "unreachable".to_owned(),
                error: Some(err),
                whoami: prev.and_then(|s| s.whoami.clone()),
                ..crate::core::CockpitSnapshot::default()
            })
        }
    }
}

/// Conditional snapshot refresh using `If-None-Match` / `ETag` across `/v1/snapshot`,
/// `/v1/windows[?connection=<id>]`, `/v1/hc/connections`, `/v1/projects`, and `/v1/cairn/changes`.
pub async fn fetch_snapshot_cached_for_connection(
    base_url: &str,
    prev: Option<&crate::core::CockpitSnapshot>,
    connection: &str,
) -> crate::core::FetchOutcome<crate::core::CockpitSnapshot> {
    let base = crate::core::normalize_base_url(base_url);
    let ctx = crate::client::base::FetchContext {
        base_url: base,
        prefix: crate::core::api_prefix(base),
        now_ms: crate::client::base::unix_now_ms(),
        connection,
    };
    let snap_url = format!("{}{}/snapshot", ctx.base_url, ctx.prefix);
    let outcome = fetch_snapshot_inner(&ctx, prev, &snap_url).await;
    if prev.is_none() && matches!(outcome, crate::core::FetchOutcome::NotModified) {
        crate::client::base::clear_etag_cache();
        return fetch_snapshot_inner(&ctx, None, &snap_url).await;
    }
    outcome
}

pub async fn fetch_snapshot_for_connection(
    base_url: &str,
    connection: &str,
) -> crate::core::CockpitSnapshot {
    crate::client::base::clear_etag_cache();
    match fetch_snapshot_cached_for_connection(base_url, None, connection).await {
        crate::core::FetchOutcome::Modified(snap) => snap,
        crate::core::FetchOutcome::NotModified => crate::core::CockpitSnapshot::default(),
    }
}

pub async fn fetch_snapshot(base_url: &str) -> crate::core::CockpitSnapshot {
    fetch_snapshot_for_connection(base_url, crate::core::HC_ALL_CONNECTION_ID).await
}
