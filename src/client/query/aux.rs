//! Auxiliary metadata, presence, governance, and Cairn read endpoints.

pub(crate) async fn fetch_whoami(
    base_url: &str,
    prefix: &str,
) -> Option<kiln_fleet_core::wire_types::CallerWhoamiDto> {
    crate::client::wire::fetch_json(&format!("{base_url}{prefix}/whoami"))
        .await
        .ok()
        .and_then(|val| crate::core::parse_whoami_json(&val))
}

pub(crate) async fn fetch_fairness(
    base_url: &str,
    prefix: &str,
) -> Option<kiln_fleet_core::wire_types::FairnessStatusDto> {
    crate::client::wire::fetch_json(&format!("{base_url}{prefix}/fairness"))
        .await
        .ok()
        .and_then(|val| crate::core::parse_fairness_status_json(&val))
}

pub(crate) async fn fetch_presence(
    base_url: &str,
    prefix: &str,
) -> Option<Vec<kiln_fleet_core::wire_types::PresenceEntryDto>> {
    crate::client::wire::fetch_json(&format!("{base_url}{prefix}/presence"))
        .await
        .ok()
        .map(|val| crate::core::parse_presence_list_json(&val))
}

pub(crate) async fn fetch_dispatch_status(
    base_url: &str,
    prefix: &str,
) -> Option<serde_json::Value> {
    crate::client::wire::fetch_json(&format!("{base_url}{prefix}/dispatch/status"))
        .await
        .ok()
}

pub(crate) fn dispatch_state_from_value(val: Option<&serde_json::Value>) -> Option<String> {
    val.and_then(|v| v.get("state"))
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
}

pub(crate) async fn fetch_tokens(
    base_url: &str,
    prefix: &str,
) -> Option<Vec<crate::core::ApiTokenView>> {
    crate::client::wire::fetch_json(&format!("{base_url}{prefix}/tokens"))
        .await
        .ok()
        .map(|val| crate::core::parse_tokens_json(&val))
}

pub(crate) async fn fetch_approvals(
    base_url: &str,
    prefix: &str,
) -> Option<Vec<crate::core::PrApprovalView>> {
    crate::client::wire::fetch_json(&format!("{base_url}{prefix}/approvals"))
        .await
        .ok()
        .map(|val| crate::core::parse_approvals_json(&val))
}

pub(crate) async fn fetch_merge_train_status_conditional(
    base_url: &str,
    prefix: &str,
) -> Option<crate::core::FetchOutcome<crate::core::MergeTrainStatusView>> {
    let url = format!("{base_url}{prefix}/merge-train/status");
    match crate::client::wire::fetch_json_conditional(&url).await.ok()? {
        crate::core::FetchOutcome::NotModified => Some(crate::core::FetchOutcome::NotModified),
        crate::core::FetchOutcome::Modified(val) => {
            crate::core::parse_merge_train_status_json(&val)
                .map(crate::core::FetchOutcome::Modified)
        }
    }
}

pub(crate) async fn fetch_workload_identity(
    base_url: &str,
) -> Option<crate::core::WorkloadIdentityView> {
    let discovery =
        crate::client::wire::fetch_json(&format!("{base_url}/.well-known/openid-configuration"))
            .await
            .ok()?;
    let jwks = crate::client::wire::fetch_json(&format!("{base_url}/.well-known/jwks.json"))
        .await
        .ok()?;
    crate::core::parse_workload_identity_json(&discovery, &jwks)
}

pub(crate) async fn fetch_mantle_status(
    base_url: &str,
) -> Option<crate::core::MantleStatusSnapshot> {
    crate::client::wire::fetch_json(&format!("{base_url}/api/mantle/status"))
        .await
        .ok()
        .and_then(|val| crate::core::parse_mantle_status_json(&val))
}

/// Fetches live `kiln.fleet-pulse.v1` telemetry from `GET /api/cockpit/pulse`.
pub async fn fetch_fleet_pulse(base_url: &str) -> Option<crate::core::FleetPulseSnapshot> {
    let base = crate::core::normalize_base_url(base_url);
    crate::client::wire::fetch_json(&format!("{base}{}", crate::sse::COCKPIT_PULSE_ROUTE))
        .await
        .ok()
        .and_then(|val| crate::core::parse_fleet_pulse_json(&val))
}

pub(crate) async fn fetch_projects_conditional(
    base_url: &str,
    prefix: &str,
) -> Option<crate::core::FetchOutcome<Vec<crate::core::ProjectRecordView>>> {
    let url = format!("{base_url}{prefix}/projects");
    crate::client::wire::fetch_json_conditional(&url)
        .await
        .ok()
        .map(|outcome| outcome.map(|val| crate::core::parse_projects_json(&val)))
}

pub(crate) async fn fetch_cairn_changes_conditional(
    base_url: &str,
    prefix: &str,
) -> Option<crate::core::FetchOutcome<Vec<crate::core::CairnChangeSummaryView>>> {
    let url = format!("{base_url}{prefix}/cairn/changes");
    crate::client::wire::fetch_json_conditional(&url)
        .await
        .ok()
        .map(|outcome| outcome.map(|val| crate::core::parse_cairn_changes_json(&val)))
}

/// Lazily fetch archived Cairn changes from `GET {prefix}/cairn/changes?include_archived=true`.
///
/// Kept off the periodic poll loop because archived payloads can exceed 1 MB / 1s
/// whereas active-only `/cairn/changes` stays ~87 KB / ~25ms.
pub async fn fetch_archived_cairn_changes(
    base_url: &str,
) -> Result<Vec<crate::core::CairnChangeSummaryView>, String> {
    let url = crate::client::base::endpoint_url(base_url, "/cairn/changes?include_archived=true");
    let val = crate::client::wire::fetch_json(&url).await?;
    let all = crate::core::parse_cairn_changes_json(&val);
    Ok(all
        .into_iter()
        .filter(|c| c.archived || c.stage.eq_ignore_ascii_case("archived"))
        .collect())
}

/// Fetch full Cairn change artifacts and task checklist from `GET {prefix}/cairn/detail`.
pub async fn fetch_cairn_detail(
    base_url: &str,
    repository: &str,
    change_id: &str,
    is_archived: bool,
) -> Result<crate::core::CairnChangeDetailView, String> {
    let subpath = crate::core::build_cairn_detail_subpath(repository, change_id, is_archived)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let val = crate::client::wire::fetch_json(&url).await?;
    crate::core::parse_cairn_detail_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected Cairn detail payload"))
}

pub(crate) async fn refresh_unchanged_windows_and_cairn(
    ctx: &crate::client::base::FetchContext<'_>,
    next: &mut crate::core::CockpitSnapshot,
) -> bool {
    let mut has_changed = false;
    if let crate::core::FetchOutcome::Modified((panes, pane_meta)) =
        crate::client::query::nodes::fetch_windows(
            ctx.base_url,
            ctx.prefix,
            &next.machines,
            ctx.connection,
        )
        .await
        && (next.panes != panes || next.pane_meta != pane_meta)
    {
        next.panes = panes;
        next.pane_meta = pane_meta;
        has_changed = true;
    }
    if let Some(crate::core::FetchOutcome::Modified(hc_list)) =
        crate::client::query::nodes::fetch_hc_connections_global(ctx.base_url).await
        && (next.hc_connections != hc_list.connections || next.hc_connections_rv != hc_list.rv)
    {
        next.hc_connections = hc_list.connections;
        next.hc_connections_rv = hc_list.rv;
        has_changed = true;
    }
    if let Some(crate::core::FetchOutcome::Modified(projects)) =
        fetch_projects_conditional(ctx.base_url, ctx.prefix).await
        && next.projects != projects
    {
        next.projects = projects;
        has_changed = true;
    }
    if let Some(crate::core::FetchOutcome::Modified(cairn_changes)) =
        fetch_cairn_changes_conditional(ctx.base_url, ctx.prefix).await
        && next.cairn_changes != cairn_changes
    {
        next.cairn_changes = cairn_changes;
        has_changed = true;
    }
    has_changed
}

pub(crate) async fn refresh_unchanged_meta(
    ctx: &crate::client::base::FetchContext<'_>,
    next: &mut crate::core::CockpitSnapshot,
) -> bool {
    let mut has_changed = false;
    if let Some(whoami) = fetch_whoami(ctx.base_url, ctx.prefix).await
        && next.whoami.as_ref() != Some(&whoami)
    {
        next.whoami = Some(whoami);
        has_changed = true;
    }
    if let Some(fairness) = fetch_fairness(ctx.base_url, ctx.prefix).await
        && next.fairness.as_ref() != Some(&fairness)
    {
        next.fairness = Some(fairness);
        has_changed = true;
    }
    if let Some(presence) = fetch_presence(ctx.base_url, ctx.prefix).await
        && next.presence != presence
    {
        next.presence = presence;
        has_changed = true;
    }
    if let Some(crate::core::FetchOutcome::Modified(slurm_status)) =
        crate::client::query::queue::fetch_slurm_status_global(ctx.base_url).await
        && next.slurm_status != slurm_status
    {
        next.slurm_status = slurm_status;
        has_changed = true;
    }
    if let Some(crate::core::FetchOutcome::Modified(merge_train)) =
        fetch_merge_train_status_conditional(ctx.base_url, ctx.prefix).await
        && next.merge_train.as_ref() != Some(&merge_train)
    {
        next.merge_train = Some(merge_train);
        has_changed = true;
    }
    if let Some(mantle_status) = fetch_mantle_status(ctx.base_url).await
        && next.mantle_status.as_ref() != Some(&mantle_status)
    {
        next.mantle_status = Some(mantle_status);
        has_changed = true;
    }
    if let Some(fleet_pulse) = fetch_fleet_pulse(ctx.base_url).await
        && next.fleet_pulse.as_ref() != Some(&fleet_pulse)
    {
        next.fleet_pulse = Some(fleet_pulse);
        has_changed = true;
    }
    has_changed
}
