//! Slurm cluster status/detail codecs, filter enums, and active job counter.

/// Parse `GET /v1/slurm/status` JSON into `SlurmClusterStatusDto`.
#[must_use]
pub fn parse_slurm_status_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto> {
    if !value.is_object() {
        return None;
    }
    serde_json::from_value::<kiln_fleet_core::wire_types::SlurmClusterStatusDto>(value.clone()).ok()
}

/// Parse `POST /v1/slurm/submit` JSON (either bare `SlurmJobSummaryDto` or `{ "job": ... }`).
#[must_use]
pub fn parse_slurm_job_summary_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::SlurmJobSummaryDto> {
    let target = value.get("job").unwrap_or(value);
    serde_json::from_value::<kiln_fleet_core::wire_types::SlurmJobSummaryDto>(target.clone()).ok()
}

/// Active sub-view within `03 WORK QUEUE`: queued work items vs. live Slurm cluster monitor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkQueueSubView {
    #[default]
    WorkItems,
    LiveSlurm,
}

/// Filter chips for the Live Slurm jobs table.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SlurmJobFilter {
    #[default]
    All,
    Running,
    Pending,
    Terminal,
}

impl SlurmJobFilter {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Running => "RUNNING",
            Self::Pending => "PENDING",
            Self::Terminal => "TERMINAL",
        }
    }
}

/// Stream filter for the Live Slurm job log tail inspector.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SlurmLogStream {
    #[default]
    Both,
    Stdout,
    Stderr,
}

impl SlurmLogStream {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Both => "BOTH",
            Self::Stdout => "STDOUT",
            Self::Stderr => "STDERR",
        }
    }
}

/// Decoded live Slurm job detail returned by `GET /v1/slurm/jobs/{id}`.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SlurmJobDetailView {
    pub job: kiln_fleet_core::wire_types::SlurmJobSummaryDto,
    #[serde(default = "crate::core::schema::none_option")]
    pub stdout_tail: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub stderr_tail: Option<String>,
}

/// Parse `GET /v1/slurm/jobs/{id}` JSON into [`SlurmJobDetailView`].
#[must_use]
pub fn parse_slurm_job_detail_json(value: &serde_json::Value) -> Option<SlurmJobDetailView> {
    if let Ok(detail) = serde_json::from_value::<SlurmJobDetailView>(value.clone()) {
        return Some(detail);
    }
    let job = parse_slurm_job_summary_json(value)?;
    let stdout_tail = value
        .get("stdout_tail")
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned);
    let stderr_tail = value
        .get("stderr_tail")
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned);
    Some(SlurmJobDetailView {
        job,
        stdout_tail,
        stderr_tail,
    })
}

/// Build a validated `/slurm/jobs/{id}` subpath for `GET /v1/slurm/jobs/{id}`.
pub fn build_slurm_job_detail_subpath(id: &str) -> Result<String, String> {
    let valid = super::beta::validate_slurm_job_id(id)?;
    Ok(format!("/slurm/jobs/{valid}"))
}

/// Classify whether a Slurm job belongs to a [`SlurmJobFilter`] bucket.
#[must_use]
pub fn slurm_job_matches_filter(
    job: &kiln_fleet_core::wire_types::SlurmJobSummaryDto,
    filter: SlurmJobFilter,
    query: &str,
) -> bool {
    let phase = job.phase.to_ascii_lowercase();
    let state = job.state.to_ascii_lowercase();
    let is_phase_ok = match filter {
        SlurmJobFilter::All => true,
        SlurmJobFilter::Running => {
            phase == "running" || state.starts_with("run") || state == "completing"
        }
        SlurmJobFilter::Pending => {
            phase == "queued" || phase == "pending" || state.starts_with("pend")
        }
        SlurmJobFilter::Terminal => {
            matches!(
                phase.as_str(),
                "completed" | "failed" | "cancelled" | "canceled" | "timeout"
            ) || state.starts_with("comp")
                || state.starts_with("fail")
                || state.starts_with("cancel")
                || state.starts_with("time")
        }
    };
    if !is_phase_ok {
        return false;
    }
    if query.trim().is_empty() {
        return true;
    }
    crate::core::matches_filter(query, &job.external_ref)
        || crate::core::matches_filter(query, &job.correlation_id)
        || crate::core::matches_filter(query, &job.name)
        || crate::core::matches_filter(query, &job.partition)
        || crate::core::matches_filter(query, &job.state)
        || crate::core::matches_filter(query, &job.phase)
        || job
            .node_list
            .as_deref()
            .is_some_and(|n| crate::core::matches_filter(query, n))
        || job
            .work_id
            .as_deref()
            .is_some_and(|w| crate::core::matches_filter(query, w))
}

/// Count active (running + pending) jobs in a Slurm cluster snapshot.
#[must_use]
pub(crate) fn count_slurm_active_jobs(
    status: Option<&kiln_fleet_core::wire_types::SlurmClusterStatusDto>,
) -> (usize, usize) {
    let Some(s) = status.filter(|s| s.enabled) else {
        return (0, 0);
    };
    let active = s
        .jobs
        .iter()
        .filter(|j| {
            slurm_job_matches_filter(j, SlurmJobFilter::Running, "")
                || slurm_job_matches_filter(j, SlurmJobFilter::Pending, "")
        })
        .count();
    (active, s.jobs.len())
}
