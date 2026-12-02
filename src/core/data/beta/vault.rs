//! Compute scale payloads, work queue view models, and typed cross-module request specs.

const MAX_PRESSURE_PERMILLE: u16 = 1_000;

/// Parse a wire provider name (`micro_vm_pool`, `slurm`, `cloud_api`, `bare_metal_wake`, `dry_run`).
pub fn parse_compute_provider_kind(
    raw: &str,
) -> Result<kiln_fleet_core::autoscaler::ComputeProviderKind, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "micro_vm_pool" => Ok(kiln_fleet_core::autoscaler::ComputeProviderKind::MicroVmPool),
        "cloud_api" => Ok(kiln_fleet_core::autoscaler::ComputeProviderKind::CloudApi),
        "bare_metal_wake" => Ok(kiln_fleet_core::autoscaler::ComputeProviderKind::BareMetalWake),
        "slurm" => Ok(kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm),
        "dry_run" => Ok(kiln_fleet_core::autoscaler::ComputeProviderKind::DryRun),
        other => Err(format!(
            "unknown compute provider '{other}' (expected micro_vm_pool, slurm, cloud_api, bare_metal_wake, or dry_run)"
        )),
    }
}

/// Default autoscaler provider resolved from [`crate::core::DEFAULT_AUTOSCALE_PROVIDER`].
#[must_use]
pub fn default_compute_scale_provider() -> kiln_fleet_core::autoscaler::ComputeProviderKind {
    parse_compute_provider_kind(crate::core::DEFAULT_AUTOSCALE_PROVIDER)
        .unwrap_or(kiln_fleet_core::autoscaler::ComputeProviderKind::MicroVmPool)
}

/// Input parameters for building a `POST /v1/compute/scale/{plan,apply}` payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ComputeScaleInput<'a> {
    pub pool_id: &'a str,
    pub provider: &'a str,
    pub min_workers: u32,
    pub max_workers: u32,
    pub queue_depth: u32,
    pub active_workers: u32,
    pub idle_workers: u32,
    pub pressure_permille: u16,
}

/// Validate a compute autoscaling input against `kiln-fleet-core` bounds before
/// submitting `POST /v1/compute/scale/{plan,apply}`.
pub fn validate_compute_scale_input(input: &ComputeScaleInput<'_>) -> Result<(), String> {
    let pool = input.pool_id.trim();
    if pool.is_empty()
        || pool.len() > crate::core::MAX_AUTOSCALE_POOL_ID_BYTES
        || pool.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(format!(
            "Compute pool ID must be 1..={} non-whitespace ASCII characters.",
            crate::core::MAX_AUTOSCALE_POOL_ID_BYTES
        ));
    }
    let _provider = parse_compute_provider_kind(input.provider)?;
    if input.max_workers == 0 || input.max_workers > crate::core::MAX_AUTOSCALE_POOL_WORKERS {
        return Err(format!(
            "Compute pool max_workers must be within 1..={}.",
            crate::core::MAX_AUTOSCALE_POOL_WORKERS
        ));
    }
    if input.min_workers > input.max_workers {
        return Err("Compute pool min_workers cannot exceed max_workers.".to_owned());
    }
    Ok(())
}

/// Build a validated JSON request body for `POST /v1/compute/scale/{plan,apply}`.
#[must_use]
pub fn build_compute_scale_payload(input: &ComputeScaleInput<'_>) -> serde_json::Value {
    let clamped_min = input.min_workers.min(input.max_workers);
    let clamped_pressure = input.pressure_permille.min(MAX_PRESSURE_PERMILLE);
    serde_json::json!({
        "spec": {
            "pool_id": input.pool_id,
            "provider": input.provider,
            "min_workers": clamped_min,
            "max_workers": input.max_workers,
            "target_queue_per_worker": crate::core::DEFAULT_AUTOSCALE_TARGET_QUEUE_PER_WORKER,
            "scale_up_cooldown_ms": crate::core::DEFAULT_AUTOSCALE_UP_COOLDOWN_MS,
            "scale_down_cooldown_ms": crate::core::DEFAULT_AUTOSCALE_DOWN_COOLDOWN_MS,
            "max_scale_step": crate::core::DEFAULT_AUTOSCALE_MAX_STEP,
            "unit_cost_cents_per_hour": crate::core::DEFAULT_AUTOSCALE_UNIT_COST_CENTS_HR,
            "max_hourly_budget_cents": crate::core::DEFAULT_AUTOSCALE_MAX_BUDGET_CENTS_HR,
        },
        "observation": {
            "queue_depth": input.queue_depth,
            "active_workers": input.active_workers,
            "idle_workers": input.idle_workers,
            "pressure_permille": clamped_pressure,
        }
    })
}

/// Side-map metadata for a queued work item parsed from `/v1/work` or `/v1/snapshot`
/// (with fallback inference from `/v1/attempts` and `/v1/dispatch/status`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorkItemMeta {
    #[serde(default = "crate::core::schema::empty_string")]
    pub identity: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub work_id: String,
    #[serde(default = "crate::core::schema::none_option")]
    pub requested_outcome: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub revision: Option<u64>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub sources: Vec<String>,
    #[serde(default = "crate::core::schema::bool_false")]
    pub exhausted: bool,
    #[serde(default = "crate::core::schema::zero_u32")]
    pub attempt_count: u32,
    #[serde(default = "crate::core::schema::none_option")]
    pub budget_attempts: Option<u32>,
    #[serde(default = "crate::core::schema::empty_string")]
    pub dispatch_target: String,
    #[serde(default = "crate::core::schema::none_option")]
    pub deferral_reason: Option<String>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub permitted_paths: Vec<String>,
    #[serde(default = "crate::core::schema::empty_string")]
    pub source_kind: String,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub blocked_reasons: Vec<String>,
    #[serde(default = "crate::core::schema::bool_false")]
    pub has_server_budget: bool,
    #[serde(default = "crate::core::schema::none_option")]
    pub tenant: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub owner: Option<String>,
}

/// View 3 Work Queue status filter pill selection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkStatusFilter {
    #[default]
    All,
    FleetReady,
    Exhausted,
    Blocked,
    Lattice,
}

/// View 3 Work Queue sort ordering mode.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkSortMode {
    #[default]
    Priority,
    Repository,
    State,
}

impl WorkSortMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Priority => "SORT: PRIO",
            Self::Repository => "SORT: REPO",
            Self::State => "SORT: STATE",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Priority => Self::Repository,
            Self::Repository => Self::State,
            Self::State => Self::Priority,
        }
    }
}

/// Editable View 3 `+ ADMIT WORK` form state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkAdmitForm {
    pub repository: String,
    pub title: String,
    pub requested_outcome: String,
    pub permitted_paths: String,
    pub priority: String,
    pub interactive: bool,
    pub budget_attempts: String,
}

impl Default for WorkAdmitForm {
    fn default() -> Self {
        Self {
            repository: String::new(),
            title: String::new(),
            requested_outcome: String::new(),
            permitted_paths: String::new(),
            priority: crate::core::DEFAULT_WORK_PRIORITY.to_string(),
            interactive: true,
            budget_attempts: crate::core::DEFAULT_WORK_BUDGET_ATTEMPTS.to_string(),
        }
    }
}

/// Queue-level summary counters returned by `/v1/work` and `/v1/snapshot`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorkQueueSummary {
    #[serde(default = "crate::core::schema::zero_u32")]
    pub ready_unclaimed: u32,
    #[serde(default = "crate::core::schema::zero_u32")]
    pub total_ranked: u32,
    #[serde(default = "crate::core::schema::zero_u32")]
    pub total_blocked: u32,
    #[serde(default = "crate::core::schema::bool_false")]
    pub truncated: bool,
}

/// Aggregated badge counts rendered in the View 3 Work Queue summary strip.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WorkQueueCounts {
    pub total: usize,
    pub fleet_ready: usize,
    pub lattice: usize,
    pub exhausted: usize,
    pub blocked: usize,
    pub truncated: bool,
}

/// Canonical lookup key for [`WorkItemMeta`] in [`crate::core::CockpitSnapshot::work_meta`].
#[must_use]
pub fn work_meta_key(repository: &str, title: &str) -> String {
    format!("{repository}\0{title}")
}

/// Typed filter & sort query for [`crate::core::filter_and_sort_work`] and
/// [`crate::core::filter_and_sort_work_scoped`].
#[derive(Clone, Copy, Debug)]
pub struct WorkFilterQuery<'a> {
    pub status_filter: WorkStatusFilter,
    pub repo_filter: Option<&'a str>,
    pub text_filter: &'a str,
    pub sort_mode: WorkSortMode,
    pub mine_for: Option<&'a kiln_fleet_core::wire_types::CallerWhoamiDto>,
}

/// Typed request specification for [`crate::core::build_admit_work_request`].
#[derive(Clone, Copy, Debug)]
pub struct AdmitWorkSpec<'a> {
    pub repository: &'a str,
    pub title: &'a str,
    pub requested_outcome: &'a str,
    pub priority: u64,
    pub permitted_paths: &'a [String],
    pub is_interactive: bool,
    pub budget_attempts: u32,
}

/// Typed request specification for [`crate::core::build_merge_train_enqueue_payload`].
#[derive(Clone, Copy, Debug)]
pub struct MergeTrainEnqueueSpec<'a> {
    pub pr_number: u64,
    pub repository: &'a str,
    pub target_branch: &'a str,
    pub head_sha: &'a str,
    pub change_id: Option<&'a str>,
    pub author: &'a str,
    pub is_reviewed: bool,
    pub last_green_ms: Option<u64>,
    pub touched_paths: &'a [String],
    pub actor: Option<&'a str>,
}

/// Typed request specification for [`crate::core::build_remediate_apply_payload`].
#[derive(Clone, Copy, Debug)]
pub struct RemediateApplySpec<'a> {
    pub repository: &'a str,
    pub branch: &'a str,
    pub revision: &'a str,
    pub candidate_id: &'a str,
    pub gate_name: &'a str,
    pub error_summary: &'a str,
}
