//! Direct witness-gated mutation endpoints (hc connections, presence, floor control, claims, Slurm).

/// Register a dynamic per-user `hc` connection via `POST {prefix}/hc/connections/register`,
/// requiring a sealed [`crate::core::VerifiedHcConnectionRegister`] witness.
pub async fn register_hc_connection(
    base_url: &str,
    _witness: &crate::core::VerifiedHcConnectionRegister,
    request: &kiln_fleet_core::wire_types::HcConnectionRegisterRequest,
) -> Result<kiln_fleet_core::wire_types::HcConnectionProfileDto, crate::client::base::MutationError>
{
    let url = crate::client::base::endpoint_url(base_url, "/hc/connections/register");
    let val = crate::client::wire::post_json_value(base_url, &url, request).await?;
    crate::core::parse_hc_connection_profile_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected hc connection profile"
        ))
    })
}

/// Remove a dynamic per-user `hc` connection via `POST {prefix}/hc/connections/remove`,
/// requiring a sealed [`crate::core::VerifiedHcConnectionRemove`] witness.
pub async fn remove_hc_connection(
    base_url: &str,
    witness: &crate::core::VerifiedHcConnectionRemove,
    request: &kiln_fleet_core::wire_types::HcConnectionRemoveRequest,
) -> Result<String, crate::client::base::MutationError> {
    let url = crate::client::base::endpoint_url(base_url, "/hc/connections/remove");
    crate::client::wire::post_json(base_url, &url, request).await?;
    Ok(format!(
        "Removed hc connection '{}'.",
        witness.as_inner().connection_id
    ))
}

/// Send a viewer presence heartbeat to `POST {prefix}/presence`.
pub async fn send_presence_heartbeat(
    base_url: &str,
    request: &kiln_fleet_core::wire_types::PresenceHeartbeatRequest,
) -> Result<kiln_fleet_core::wire_types::PresenceEntryDto, String> {
    let url = crate::client::base::endpoint_url(base_url, "/presence");
    let val = crate::client::wire::post_json_value(base_url, &url, request)
        .await
        .map_err(crate::client::base::MutationError::into_message)?;
    serde_json::from_value::<kiln_fleet_core::wire_types::PresenceEntryDto>(val)
        .map_err(|err| format!("decode {url}: {err}"))
}

/// Acquire (or admin force-takeover) floor control for a verified `(machine, pane_id)`.
pub async fn acquire_pane_control(
    base_url: &str,
    witness: &crate::core::VerifiedPaneControlAcquire,
    ttl_ms: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::PaneControlStateDto, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let (subpath, req) = crate::core::build_pane_control_acquire_request(
        p.machine.as_str(),
        p.pane_id.as_str(),
        ttl_ms,
        p.force,
    )?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let val = crate::client::wire::post_json_value(base_url, &url, &req).await?;
    crate::core::parse_pane_control_state_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected pane control"
        ))
    })
}

/// Release floor control for a verified `(machine, pane_id)`.
pub async fn release_pane_control(
    base_url: &str,
    witness: &crate::core::VerifiedPaneControlRelease,
    is_forced: bool,
) -> Result<kiln_fleet_core::wire_types::PaneControlStateDto, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let (subpath, req) = crate::core::build_pane_control_release_request(
        p.machine.as_str(),
        p.pane_id.as_str(),
        is_forced,
    )?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let val = crate::client::wire::post_json_value(base_url, &url, &req).await?;
    crate::core::parse_pane_control_state_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected pane control"
        ))
    })
}

/// Batch-renew all live claims held by a verified session via `POST {prefix}/claims/renew-session`.
pub async fn renew_session_claims(
    base_url: &str,
    witness: &crate::core::VerifiedSessionRenew,
    tool: Option<&str>,
    lease_minutes: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::RenewSessionResponse, crate::client::base::MutationError> {
    let req =
        crate::core::build_renew_session_request(&witness.as_inner().session, tool, lease_minutes)?;
    let url = crate::client::base::endpoint_url(base_url, "/claims/renew-session");
    let val = crate::client::wire::post_json_value(base_url, &url, &req).await?;
    crate::core::parse_renew_session_response_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected renew-session payload"
        ))
    })
}

/// Submit a bounded Slurm batch job via `POST {prefix}/slurm/submit` using a sealed
/// [`crate::core::VerifiedSlurmSubmit`] witness.
pub async fn submit_slurm_job(
    base_url: &str,
    witness: &crate::core::VerifiedSlurmSubmit,
    expected_rv: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::SlurmJobSummaryDto, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let request = kiln_fleet_core::wire_types::SlurmSubmitRequest {
        partition: p.partition.clone(),
        cpus: p.cpus,
        memory_mb: p.memory_mb,
        gpus: p.gpus,
        time_limit_minutes: p.time_limit_minutes,
        command: p.command.clone(),
        work_id: None,
        tenant: None,
        job_label: p.job_label.clone(),
        expected_rv,
        depends_on_job_ids: Vec::new(),
        working_dir: None,
        repository: None,
        change_id: None,
    };
    let url = crate::client::base::endpoint_url(base_url, "/slurm/submit");
    let val = crate::client::wire::post_json_value(base_url, &url, &request).await?;
    crate::core::parse_slurm_job_summary_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected slurm job payload"
        ))
    })
}

/// Cancel a non-terminal Slurm batch job via `POST {prefix}/slurm/jobs/{id}/cancel` using a sealed
/// [`crate::core::VerifiedSlurmCancel`] witness.
pub async fn cancel_slurm_job(
    base_url: &str,
    witness: &crate::core::VerifiedSlurmCancel,
    reason: Option<&str>,
) -> Result<String, crate::client::base::MutationError> {
    let id = witness.as_inner().job_id.as_str();
    let (subpath, validated_req) = crate::core::build_slurm_cancel_request(id, reason)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    crate::client::wire::post_json(base_url, &url, &validated_req).await?;
    Ok(format!(
        "Cancelled Slurm job {}.",
        crate::core::abbreviate_id(id, 12)
    ))
}

/// Auto-import Cairn changes across enrolled projects via `POST {prefix}/projects/sync-cairns`
/// using a sealed [`crate::core::VerifiedProjectsSyncCairns`] witness.
pub async fn sync_project_cairns(
    base_url: &str,
    witness: &crate::core::VerifiedProjectsSyncCairns,
    should_include_incomplete: bool,
) -> Result<
    kiln_fleet_core::wire_types::ProjectsSyncCairnsResponse,
    crate::client::base::MutationError,
> {
    let request = crate::core::build_projects_sync_cairns_request(
        witness.as_inner().repository.as_ref().map(|r| r.as_str()),
        should_include_incomplete,
    )?;
    let url = crate::client::base::endpoint_url(base_url, "/projects/sync-cairns");
    let val = crate::client::wire::post_json_value(base_url, &url, &request).await?;
    crate::core::parse_projects_sync_cairns_response_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected sync-cairns payload"
        ))
    })
}

/// Preview (dry-run) a Slurm coding-agent Cairn DAG wave via `POST {prefix}/slurm/cairn-dag/launch`
/// using a sealed [`crate::core::VerifiedSlurmCairnDagPlan`] witness.
pub async fn plan_slurm_cairn_dag(
    base_url: &str,
    witness: &crate::core::VerifiedSlurmCairnDagPlan,
) -> Result<
    kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
    crate::client::base::MutationError,
> {
    let p = witness.as_inner();
    let request = kiln_fleet_core::wire_types::SlurmCairnDagLaunchRequest {
        repository: p.repository.as_str().to_owned(),
        root_change_id: p.root_change_id.as_ref().map(|c| c.as_str().to_owned()),
        agent_kind: Some(p.agent_kind.to_owned()),
        partition: p.partition.clone(),
        cpus: p.cpus,
        memory_mb: p.memory_mb,
        time_limit_minutes: p.time_limit_minutes,
        dry_run: true,
    };
    let url = crate::client::base::endpoint_url(base_url, "/slurm/cairn-dag/launch");
    let val = crate::client::wire::post_json_value(base_url, &url, &request).await?;
    crate::core::parse_slurm_cairn_dag_launch_response_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected slurm cairn-dag payload"
        ))
    })
}

/// Launch a live (`dry_run: false`) Slurm coding-agent Cairn DAG wave via
/// `POST {prefix}/slurm/cairn-dag/launch` using a sealed [`crate::core::VerifiedSlurmCairnDagLaunch`] witness.
pub async fn launch_slurm_cairn_dag(
    base_url: &str,
    witness: &crate::core::VerifiedSlurmCairnDagLaunch,
) -> Result<
    kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
    crate::client::base::MutationError,
> {
    let p = witness.as_inner();
    let request = kiln_fleet_core::wire_types::SlurmCairnDagLaunchRequest {
        repository: p.repository.as_str().to_owned(),
        root_change_id: p.root_change_id.as_ref().map(|c| c.as_str().to_owned()),
        agent_kind: Some(p.agent_kind.to_owned()),
        partition: Some(p.partition.clone()),
        cpus: p.cpus,
        memory_mb: p.memory_mb,
        time_limit_minutes: p.time_limit_minutes,
        dry_run: false,
    };
    let url = crate::client::base::endpoint_url(base_url, "/slurm/cairn-dag/launch");
    let val = crate::client::wire::post_json_value(base_url, &url, &request).await?;
    crate::core::parse_slurm_cairn_dag_launch_response_json(&val).ok_or_else(|| {
        crate::client::base::MutationError::Message(format!(
            "decode {url}: unexpected slurm cairn-dag payload"
        ))
    })
}

/// Trigger an on-demand Mantle canary build via `POST /api/mantle/canary`.
pub async fn trigger_mantle_canary(base_url: &str) -> Result<String, String> {
    let base = crate::core::normalize_base_url(base_url);
    let url = format!("{base}{}", crate::sse::MANTLE_CANARY_ROUTE);
    let payload = serde_json::json!({});
    let val = crate::client::wire::post_json_value(base_url, &url, &payload)
        .await
        .map_err(crate::client::base::MutationError::into_message)?;
    Ok(format_mantle_trigger_notice("canary", &val))
}

/// Trigger an on-demand Mantle project build via `POST /api/mantle/build` (`{"project":"..."}`).
pub async fn trigger_mantle_project_build(base_url: &str, project: &str) -> Result<String, String> {
    let trimmed = project.trim();
    if trimmed.is_empty() {
        return Err("Mantle project name must not be empty.".to_owned());
    }
    let base = crate::core::normalize_base_url(base_url);
    let url = format!("{base}{}", crate::sse::MANTLE_BUILD_ROUTE);
    let payload = serde_json::json!({ "project": trimmed });
    let val = crate::client::wire::post_json_value(base_url, &url, &payload)
        .await
        .map_err(crate::client::base::MutationError::into_message)?;
    Ok(format_mantle_trigger_notice(trimmed, &val))
}

fn format_mantle_trigger_notice(target: &str, val: &serde_json::Value) -> String {
    if let Some(msg) = val
        .get("message")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        return msg.trim().to_owned();
    }
    if let Some(outcome) = val
        .get("outcome")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        return format!("Mantle build `{target}`: {}", outcome.trim());
    }
    format!("Mantle build triggered for `{target}`.")
}
