//! Slurm status/detail, scoped work queue, and dry-run plan read endpoints.

/// Decoded work queue payload returned by [`fetch_work_scoped`].
#[derive(Clone, Debug)]
pub struct WorkScopeBatch {
    pub work: Vec<crate::core::WorkRow>,
    pub work_meta: std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    pub work_summary: crate::core::WorkQueueSummary,
}

/// Conditional `GET {prefix}/slurm/status` with `If-None-Match` / `304 Not Modified`
/// backed by `cache`, falling back gracefully to `Ok(FetchOutcome::Modified(None))` when
/// an older coordinator returns HTTP `404`.
pub async fn fetch_slurm_status(
    base_url: &str,
    cache: &mut crate::core::EtagCache,
) -> Result<
    crate::core::FetchOutcome<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>>,
    String,
> {
    let url = crate::client::base::endpoint_url(base_url, "/slurm/status");
    let cached = cache.get(&url).map(ToOwned::to_owned);
    match crate::client::wire::fetch_json_with_etag(&url, cached.as_deref()).await {
        Ok(reply) => {
            if let Some(etag) = reply.new_etag {
                cache.record(&url, &etag);
            }
            match reply.outcome {
                crate::core::FetchOutcome::NotModified => Ok(crate::core::FetchOutcome::NotModified),
                crate::core::FetchOutcome::Modified(val) => Ok(
                    crate::core::FetchOutcome::Modified(crate::core::parse_slurm_status_json(&val)),
                ),
            }
        }
        Err(crate::client::wire::ConditionalGetError::NotFound) => {
            Ok(crate::core::FetchOutcome::Modified(None))
        }
        Err(crate::client::wire::ConditionalGetError::Other(err)) => Err(err),
    }
}

pub(crate) async fn fetch_slurm_status_global(
    base_url: &str,
) -> Option<crate::core::FetchOutcome<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>>> {
    let url = crate::client::base::endpoint_url(base_url, "/slurm/status");
    let cached = crate::client::base::cached_etag_for(&url);
    match crate::client::wire::fetch_json_with_etag(&url, cached.as_deref()).await {
        Ok(reply) => {
            if let Some(etag) = &reply.new_etag {
                crate::client::base::store_etag_for(&url, etag);
            }
            match reply.outcome {
                crate::core::FetchOutcome::NotModified => {
                    Some(crate::core::FetchOutcome::NotModified)
                }
                crate::core::FetchOutcome::Modified(val) => Some(
                    crate::core::FetchOutcome::Modified(crate::core::parse_slurm_status_json(&val)),
                ),
            }
        }
        Err(crate::client::wire::ConditionalGetError::NotFound) => {
            Some(crate::core::FetchOutcome::Modified(None))
        }
        Err(crate::client::wire::ConditionalGetError::Other(_)) => None,
    }
}

/// Unconditional `GET {prefix}/slurm/status` for live Slurm monitor refresh.
pub async fn fetch_slurm_status_live(
    base_url: &str,
) -> Result<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>, String> {
    let url = crate::client::base::endpoint_url(base_url, "/slurm/status");
    let val = crate::client::wire::fetch_json_optional_404(&url).await?;
    Ok(val.and_then(|v| crate::core::parse_slurm_status_json(&v)))
}

/// Fetch a single Slurm job's live metadata and stdout/stderr log tails via
/// `GET {prefix}/slurm/jobs/{id}`.
pub async fn fetch_slurm_job_detail(
    base_url: &str,
    job_id: &str,
) -> Result<crate::core::SlurmJobDetailView, String> {
    let subpath = crate::core::build_slurm_job_detail_subpath(job_id)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let val = crate::client::wire::fetch_json(&url).await?;
    crate::core::parse_slurm_job_detail_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected slurm job detail payload"))
}

/// Fetch `/v1/work` (optionally `?mine=true`) fresh on explicit scope toggle.
///
/// Bypasses `If-None-Match` so toggling `MINE ONLY` ON -> OFF -> ON never stalls on
/// a cached HTTP `304 Not Modified` from the previous scope.
pub async fn fetch_work_scoped(
    base_url: &str,
    is_mine_only: bool,
) -> Result<crate::core::FetchOutcome<WorkScopeBatch>, String> {
    let url = if is_mine_only {
        crate::client::base::endpoint_url(base_url, "/work?mine=true")
    } else {
        crate::client::base::endpoint_url(base_url, "/work")
    };
    let val = crate::client::wire::fetch_json(&url).await?;
    let work = crate::core::parse_work_json(&val);
    let (work_meta, work_summary) = crate::core::parse_work_meta_and_summary(&val);
    Ok(crate::core::FetchOutcome::Modified(WorkScopeBatch {
        work,
        work_meta,
        work_summary,
    }))
}

/// Fetch read-only `GET /v1/reconcile/plan` (or `/api/fleet/reconcile/plan`).
pub async fn fetch_reconcile_plan(
    base_url: &str,
) -> Result<crate::core::ReconcilePlanSummary, String> {
    let url = crate::client::base::endpoint_url(base_url, "/reconcile/plan");
    let val = crate::client::wire::fetch_json(&url).await?;
    crate::core::parse_reconcile_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected reconcile plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/remediate/plan` remediation preview.
pub async fn fetch_remediation_plan(
    base_url: &str,
    payload: serde_json::Value,
) -> Result<crate::core::RemediationPreview, String> {
    let url = crate::client::base::endpoint_url(base_url, "/remediate/plan");
    let val = crate::client::wire::post_json_value(base_url, &url, &payload)
        .await
        .map_err(crate::client::base::MutationError::into_message)?;
    crate::core::parse_remediation_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected remediation plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/compute/scale/plan` autoscaling decision.
pub async fn fetch_compute_scale_plan(
    base_url: &str,
    payload: serde_json::Value,
) -> Result<crate::core::AutoscaleDecisionView, String> {
    let url = crate::client::base::endpoint_url(base_url, "/compute/scale/plan");
    let val = crate::client::wire::post_json_value(base_url, &url, &payload)
        .await
        .map_err(crate::client::base::MutationError::into_message)?;
    crate::core::parse_autoscale_decision_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected compute scale plan payload"))
}
