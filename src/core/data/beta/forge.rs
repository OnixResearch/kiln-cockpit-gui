//! Merge queue UI models, workload identity, policy, and autoscaler view types.

/// Filter chip selection on the Merge Queue page.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MergeQueueFilter {
    #[default]
    All,
    InFlight,
    Queued,
    Skipped,
    GreenUnder2h,
}

/// Visual state classification for one unified Merge Queue table row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MergeQueueRowKind {
    Testing,
    Bisecting,
    Deferred,
    Queued,
    Skipped,
    Barrier,
}

impl MergeQueueRowKind {
    /// Short square badge token rendered in the Merge Queue table.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Testing => "TEST",
            Self::Bisecting => "BISECT",
            Self::Deferred => "DEFER",
            Self::Queued => "QUEU",
            Self::Skipped => "SKIP",
            Self::Barrier => "BARR",
        }
    }

    /// Semantic signal tone for this row state.
    #[must_use]
    pub const fn tone(self) -> kiln_ui_core::identity::SignalTone {
        match self {
            Self::Testing => kiln_ui_core::identity::SignalTone::Info,
            Self::Bisecting | Self::Skipped => kiln_ui_core::identity::SignalTone::Warning,
            Self::Deferred | Self::Queued => kiln_ui_core::identity::SignalTone::Queued,
            Self::Barrier => kiln_ui_core::identity::SignalTone::Danger,
        }
    }

    /// True when the PR is part of an in-flight batch or active bisection/deferred tail.
    #[must_use]
    pub const fn is_in_flight(self) -> bool {
        matches!(self, Self::Testing | Self::Bisecting | Self::Deferred)
    }
}

/// One unified row projected from `active_batch`, `bisect` / `deferred`, and `queue`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MergeQueueUnifiedRow {
    pub kind: MergeQueueRowKind,
    pub position: Option<usize>,
    pub entry: super::anvil::MergeTrainEntryView,
    pub overlapping_paths: Vec<String>,
    pub overlapping_prs: Vec<u64>,
    pub is_barrier: bool,
    pub will_unwind_on_eject: bool,
    pub batch_id: Option<String>,
}

/// Computed 8-hour CI green freshness metrics for one merge-train PR.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GreenFreshnessView {
    pub age_ms: u64,
    pub window_ms: u64,
    pub remaining_ms: u64,
    pub used_pct: f32,
    pub bar_pct: f32,
    pub tone: kiln_ui_core::identity::SignalTone,
    pub expired: bool,
}

/// Classification of one touched path on a selected merge-train PR.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PathOverlapInfo {
    pub path: String,
    pub autofix_regenerator: Option<String>,
    pub overlapping_prs: Vec<u64>,
}

/// Editable form state for the inline `+ ENQUEUE PR` drawer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MergeTrainEnqueueForm {
    pub pr_number: String,
    pub repository: String,
    pub target_branch: String,
    pub head_sha: String,
    pub change_id: String,
    pub author: String,
    pub reviewed: bool,
    pub touched_paths: String,
}

impl Default for MergeTrainEnqueueForm {
    fn default() -> Self {
        Self {
            pr_number: String::new(),
            repository: String::new(),
            target_branch: "dev".to_owned(),
            head_sha: String::new(),
            change_id: String::new(),
            author: String::new(),
            reviewed: true,
            touched_paths: String::new(),
        }
    }
}

/// Read-only merge train status view parsed from `GET /v1/merge-train/status`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainStatusView::empty")]
pub struct MergeTrainStatusView {
    pub schema_version: u16,
    pub repository: Option<String>,
    pub target_branch: String,
    pub target_base_sha: Option<String>,
    pub paused: bool,
    pub paused_by: Option<String>,
    pub paused_reason: Option<String>,
    pub paused_at_ms: Option<u64>,
    pub active_batch_id: Option<String>,
    pub active_batch_prs: Vec<u64>,
    pub active_batch_is_bisect: bool,
    pub active_batch: Option<super::anvil::MergeTrainActiveBatchView>,
    pub bisect_phase: Option<String>,
    pub bisect_root_batch_id: Option<String>,
    pub bisect: Option<super::anvil::MergeTrainBisectView>,
    pub queue: Vec<super::anvil::MergeTrainEntryView>,
    pub metrics: super::anvil::MergeTrainMetricsView,
    pub policy: Option<super::ridge::MergeTrainPolicySummaryView>,
    pub next_batch_preview: Option<super::ridge::MergeTrainNextBatchPreviewView>,
    pub recent_events: Vec<super::ridge::MergeTrainEventView>,
}

impl MergeTrainStatusView {
    fn empty() -> Self {
        Self {
            schema_version: 0,
            repository: None,
            target_branch: String::new(),
            target_base_sha: None,
            paused: false,
            paused_by: None,
            paused_reason: None,
            paused_at_ms: None,
            active_batch_id: None,
            active_batch_prs: Vec::new(),
            active_batch_is_bisect: false,
            active_batch: None,
            bisect_phase: None,
            bisect_root_batch_id: None,
            bisect: None,
            queue: Vec::new(),
            metrics: super::anvil::MergeTrainMetricsView::default(),
            policy: None,
            next_batch_preview: None,
            recent_events: Vec::new(),
        }
    }
}

/// Public OIDC Workload Identity discovery + JWKS summary view.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorkloadIdentityView {
    pub issuer: String,
    pub jwks_uri: String,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub key_count: usize,
    #[serde(default = "crate::core::schema::none_option")]
    pub active_kid: Option<String>,
}

/// Dry-run self-healing CI remediation plan preview.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RemediationPreview {
    pub fingerprint: String,
    pub action: String,
    pub reason: String,
}

/// Live hot-reloaded fleet policy state returned by `POST /v1/config/reload`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LivePolicyView {
    pub generation: u64,
    pub autonomous_reconcile: bool,
    pub auto_remediate: bool,
    #[serde(default = "crate::core::schema::empty_map")]
    pub machine_slot_overrides: std::collections::BTreeMap<String, u32>,
}

/// Deterministic compute pool autoscaling decision (`POST /v1/compute/scale/{plan,apply}`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AutoscaleDecisionView {
    pub pool_id: String,
    pub action: String,
    pub delta: u32,
    pub current_workers: u32,
    pub target_workers: u32,
    pub reason: String,
}

/// All selectable autoscaler compute providers in UI order (including Slurm).
pub const COMPUTE_SCALE_PROVIDERS: [kiln_fleet_core::autoscaler::ComputeProviderKind; 5] = [
    kiln_fleet_core::autoscaler::ComputeProviderKind::MicroVmPool,
    kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm,
    kiln_fleet_core::autoscaler::ComputeProviderKind::CloudApi,
    kiln_fleet_core::autoscaler::ComputeProviderKind::BareMetalWake,
    kiln_fleet_core::autoscaler::ComputeProviderKind::DryRun,
];

/// Canonical wire identifier (`snake_case`) for a compute provider kind.
#[must_use]
pub const fn compute_provider_wire_str(
    kind: kiln_fleet_core::autoscaler::ComputeProviderKind,
) -> &'static str {
    match kind {
        kiln_fleet_core::autoscaler::ComputeProviderKind::MicroVmPool => "micro_vm_pool",
        kiln_fleet_core::autoscaler::ComputeProviderKind::CloudApi => "cloud_api",
        kiln_fleet_core::autoscaler::ComputeProviderKind::BareMetalWake => "bare_metal_wake",
        kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm => "slurm",
        kiln_fleet_core::autoscaler::ComputeProviderKind::DryRun => "dry_run",
    }
}

/// Compact uppercase label rendered on Compute Scale provider selector chips.
#[must_use]
pub const fn compute_provider_label(
    kind: kiln_fleet_core::autoscaler::ComputeProviderKind,
) -> &'static str {
    match kind {
        kiln_fleet_core::autoscaler::ComputeProviderKind::MicroVmPool => "MICRO_VM",
        kiln_fleet_core::autoscaler::ComputeProviderKind::CloudApi => "CLOUD_API",
        kiln_fleet_core::autoscaler::ComputeProviderKind::BareMetalWake => "BARE_METAL",
        kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm => "SLURM",
        kiln_fleet_core::autoscaler::ComputeProviderKind::DryRun => "DRY_RUN",
    }
}
