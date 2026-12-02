//! Cairn auto-import sync and Slurm Cairn DAG wave request/response helpers.

/// Build a validated `ProjectsSyncCairnsRequest` for `POST /v1/projects/sync-cairns`.
pub fn build_projects_sync_cairns_request(
    repository: Option<&str>,
    include_incomplete: bool,
) -> Result<kiln_fleet_core::wire_types::ProjectsSyncCairnsRequest, String> {
    let repo = match repository.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(crate::core::schema::validate_repo_slug(raw)?.into_inner()),
        None => None,
    };
    Ok(kiln_fleet_core::wire_types::ProjectsSyncCairnsRequest {
        repository: repo,
        include_incomplete,
    })
}

/// Parse `POST /v1/projects/sync-cairns` JSON into `ProjectsSyncCairnsResponse`.
#[must_use]
pub fn parse_projects_sync_cairns_response_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::ProjectsSyncCairnsResponse> {
    if !value.is_object() {
        return None;
    }
    serde_json::from_value::<kiln_fleet_core::wire_types::ProjectsSyncCairnsResponse>(value.clone())
        .ok()
}

/// Format the operator notice banner for a completed Cairn auto-import sync.
#[must_use]
pub fn format_projects_sync_cairns_notice(
    resp: &kiln_fleet_core::wire_types::ProjectsSyncCairnsResponse,
) -> String {
    if resp.total_failed > 0 {
        format!(
            "Synced Cairns: +{} imported, {} skipped, {} failed",
            resp.total_imported, resp.total_skipped, resp.total_failed
        )
    } else {
        format!(
            "Synced Cairns: +{} imported, {} skipped",
            resp.total_imported, resp.total_skipped
        )
    }
}

/// Parse `POST /v1/slurm/cairn-dag/launch` JSON into `SlurmCairnDagLaunchResponse`.
#[must_use]
pub fn parse_slurm_cairn_dag_launch_response_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse> {
    if !value.is_object() {
        return None;
    }
    serde_json::from_value::<kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse>(
        value.clone(),
    )
    .ok()
}

/// Compute the effective planned node count for a Slurm Cairn DAG wave.
///
/// On `dry_run: true`, coordinators report `submitted_count: 0` (since no jobs were
/// submitted), so the planned count is the number of non-skipped wave nodes.
#[must_use]
pub(crate) fn slurm_cairn_dag_planned_count(
    resp: &kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
) -> usize {
    if resp.dry_run && resp.submitted_count == 0 {
        resp.nodes
            .iter()
            .filter(|n| {
                n.skipped_reason
                    .as_deref()
                    .is_none_or(|reason| reason.trim().is_empty())
            })
            .count()
    } else {
        resp.submitted_count
    }
}

/// Extract a validated Cairn `change_id` from a queued work item's title (`cairn:<id>`) or
/// `cairn_artifact` source metadata, if the work item originated from a Cairn change.
#[must_use]
pub fn extract_cairn_change_id_from_work(
    work: &crate::core::WorkRow,
    meta: Option<&crate::core::WorkItemMeta>,
) -> Option<String> {
    if let Some(rest) = work.title.trim().strip_prefix("cairn:") {
        let candidate = rest.split_whitespace().next().unwrap_or("").trim();
        if let Ok(valid) = crate::core::rules::jade::beta::validate_cairn_change_id(candidate) {
            return Some(valid.into_inner());
        }
    }
    if let Some(m) = meta {
        for src in &m.sources {
            if let Some(after) = src.strip_prefix("cairn_artifact:") {
                let candidate = after
                    .split(['/', ':', ' '])
                    .find(|seg| !seg.trim().is_empty())
                    .unwrap_or("")
                    .trim();
                if let Ok(valid) =
                    crate::core::rules::jade::beta::validate_cairn_change_id(candidate)
                {
                    return Some(valid.into_inner());
                }
            }
        }
    }
    None
}

/// Format the operator notice banner for a Slurm Cairn DAG preview or launch wave.
#[must_use]
pub fn format_slurm_cairn_dag_launch_notice(
    resp: &kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
) -> String {
    if resp.dry_run {
        let planned = slurm_cairn_dag_planned_count(resp);
        format!(
            "Slurm DAG dry-run {} on {} ({}/{}): {} planned, {} skipped",
            resp.wave_id,
            resp.repository,
            resp.agent_kind,
            resp.partition,
            planned,
            resp.skipped_count
        )
    } else {
        format!(
            "Launched Slurm DAG {} on {} ({}/{}): {} submitted, {} skipped",
            resp.wave_id,
            resp.repository,
            resp.agent_kind,
            resp.partition,
            resp.submitted_count,
            resp.skipped_count
        )
    }
}

fn parse_dag_optional_agent(raw: &str) -> Result<Option<String>, String> {
    let agent_clean = raw.trim().to_ascii_lowercase();
    if agent_clean.is_empty() {
        return Ok(None);
    }
    if crate::core::SLURM_CAIRN_DAG_AGENTS.contains(&agent_clean.as_str()) {
        Ok(Some(agent_clean))
    } else {
        Err(format!(
            "Unsupported agent '{agent_clean}' (expected one of: {}).",
            crate::core::SLURM_CAIRN_DAG_AGENTS.join(", ")
        ))
    }
}

fn parse_dag_optional_partition(raw: &str) -> Result<Option<String>, String> {
    let part_clean = raw.trim();
    if part_clean.is_empty() {
        return Ok(None);
    }
    if part_clean.len() > crate::core::MAX_SLURM_PARTITION_BYTES
        || !part_clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!(
            "Slurm partition '{part_clean}' must be 1..={} safe characters.",
            crate::core::MAX_SLURM_PARTITION_BYTES
        ));
    }
    Ok(Some(part_clean.to_owned()))
}

fn parse_dag_optional_cpus(raw: &str) -> Result<Option<u32>, String> {
    let cpus_raw = raw.trim();
    if cpus_raw.is_empty() {
        return Ok(None);
    }
    let parsed: u32 = cpus_raw
        .parse()
        .map_err(|_| "CPUs must be a positive integer.".to_owned())?;
    if parsed == 0 || parsed > crate::core::MAX_SLURM_CAIRN_DAG_CPUS {
        return Err(format!(
            "CPUs must be between 1 and {}.",
            crate::core::MAX_SLURM_CAIRN_DAG_CPUS
        ));
    }
    Ok(Some(parsed))
}

/// Validate [`crate::core::SlurmCairnDagForm`] inputs and build a typed `SlurmCairnDagLaunchRequest`.
pub fn build_slurm_cairn_dag_launch_request(
    form: &crate::core::SlurmCairnDagForm,
) -> Result<kiln_fleet_core::wire_types::SlurmCairnDagLaunchRequest, String> {
    let repo_raw = form.repository.trim();
    if repo_raw.is_empty() {
        return Err("Target repository is required (e.g. owner/repo).".to_owned());
    }
    let repository = crate::core::schema::validate_repo_slug(repo_raw)?.into_inner();
    let root_change_id = match form
        .root_change_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            Some(crate::core::rules::jade::beta::validate_cairn_change_id(raw)?.into_inner())
        }
        None => None,
    };
    let agent_kind = parse_dag_optional_agent(&form.agent_kind)?;
    let partition = parse_dag_optional_partition(&form.partition)?;
    let cpus = parse_dag_optional_cpus(&form.cpus)?;
    Ok(kiln_fleet_core::wire_types::SlurmCairnDagLaunchRequest {
        repository,
        root_change_id,
        agent_kind,
        partition,
        cpus,
        memory_mb: None,
        time_limit_minutes: None,
        dry_run: form.dry_run,
    })
}
