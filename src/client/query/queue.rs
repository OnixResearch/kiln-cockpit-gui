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
pub fn fetch_slurm_status(
    base_url: &str,
    cache: &mut crate::core::EtagCache,
) -> Result<
    crate::core::FetchOutcome<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>>,
    String,
> {
    let url = crate::client::base::endpoint_url(base_url, "/slurm/status");
    let mut req = crate::client::base::apply_auth(crate::client::base::agent().get(&url));
    if let Some(etag) = cache.get(&url) {
        req = req.set("If-None-Match", etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            if resp.status() == 304 {
                return Ok(crate::core::FetchOutcome::NotModified);
            }
            let val = resp
                .into_json::<serde_json::Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            Ok(crate::core::FetchOutcome::Modified(
                crate::core::parse_slurm_status_json(&val),
            ))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            Ok(crate::core::FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Ok(crate::core::FetchOutcome::Modified(None)),
        Err(err) => Err(crate::client::wire::format_ureq_error("GET", &url, err)),
    }
}

pub(crate) fn fetch_slurm_status_global(
    base_url: &str,
) -> Option<crate::core::FetchOutcome<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>>> {
    let mut guard = crate::client::base::etag_cache().lock().ok()?;
    crate::client::fetch_slurm_status(base_url, &mut guard).ok()
}

/// Unconditional `GET {prefix}/slurm/status` for live Slurm monitor refresh.
pub fn fetch_slurm_status_live(
    base_url: &str,
) -> Result<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>, String> {
    let url = crate::client::base::endpoint_url(base_url, "/slurm/status");
    match crate::client::base::apply_auth(crate::client::base::agent().get(&url)).call() {
        Ok(resp) => {
            let val = resp
                .into_json::<serde_json::Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            Ok(crate::core::parse_slurm_status_json(&val))
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(err) => Err(crate::client::wire::format_ureq_error("GET", &url, err)),
    }
}

/// Fetch a single Slurm job's live metadata and stdout/stderr log tails via
/// `GET {prefix}/slurm/jobs/{id}`.
pub fn fetch_slurm_job_detail(
    base_url: &str,
    job_id: &str,
) -> Result<crate::core::SlurmJobDetailView, String> {
    let subpath = crate::core::build_slurm_job_detail_subpath(job_id)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    match crate::client::base::apply_auth(crate::client::base::agent().get(&url)).call() {
        Ok(resp) => {
            let val = resp
                .into_json::<serde_json::Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            crate::core::parse_slurm_job_detail_json(&val)
                .ok_or_else(|| format!("decode {url}: unexpected slurm job detail payload"))
        }
        Err(err) => Err(crate::client::wire::format_ureq_error("GET", &url, err)),
    }
}

/// Fetch `/v1/work` (optionally `?mine=true`) fresh on explicit scope toggle.
///
/// Bypasses `If-None-Match` so toggling `MINE ONLY` ON -> OFF -> ON never stalls on
/// a cached HTTP `304 Not Modified` from the previous scope.
pub fn fetch_work_scoped(
    base_url: &str,
    mine_only: bool,
) -> Result<crate::core::FetchOutcome<WorkScopeBatch>, String> {
    let url = if mine_only {
        crate::client::base::endpoint_url(base_url, "/work?mine=true")
    } else {
        crate::client::base::endpoint_url(base_url, "/work")
    };
    let val = crate::client::wire::fetch_json(crate::client::base::agent(), &url)?;
    let work = crate::core::parse_work_json(&val);
    let (work_meta, work_summary) = crate::core::parse_work_meta_and_summary(&val);
    Ok(crate::core::FetchOutcome::Modified(WorkScopeBatch {
        work,
        work_meta,
        work_summary,
    }))
}

/// Fetch read-only `GET /v1/reconcile/plan` (or `/api/fleet/reconcile/plan`).
pub fn fetch_reconcile_plan(base_url: &str) -> Result<crate::core::ReconcilePlanSummary, String> {
    let url = crate::client::base::endpoint_url(base_url, "/reconcile/plan");
    let val = crate::client::wire::fetch_json(crate::client::base::agent(), &url)?;
    crate::core::parse_reconcile_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected reconcile plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/remediate/plan` remediation preview.
pub fn fetch_remediation_plan(
    base_url: &str,
    payload: serde_json::Value,
) -> Result<crate::core::RemediationPreview, String> {
    let url = crate::client::base::endpoint_url(base_url, "/remediate/plan");
    let val = crate::client::wire::post_json_value(
        crate::client::base::agent(),
        base_url,
        &url,
        &payload,
    )
    .map_err(crate::client::base::MutationError::into_message)?;
    crate::core::parse_remediation_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected remediation plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/compute/scale/plan` autoscaling decision.
pub fn fetch_compute_scale_plan(
    base_url: &str,
    payload: serde_json::Value,
) -> Result<crate::core::AutoscaleDecisionView, String> {
    let url = crate::client::base::endpoint_url(base_url, "/compute/scale/plan");
    let val = crate::client::wire::post_json_value(
        crate::client::base::agent(),
        base_url,
        &url,
        &payload,
    )
    .map_err(crate::client::base::MutationError::into_message)?;
    crate::core::parse_autoscale_decision_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected compute scale plan payload"))
}
