//! Machine, attempt, pane, merge-train, policy, autoscaler, and work queue data types.

mod anvil;
mod forge;
mod mantle;
mod prism;
mod pulse;
mod ridge;
mod vault;

pub use anvil::{
    MergeTrainActiveBatchView, MergeTrainAllowlistRuleView, MergeTrainBisectPhaseView,
    MergeTrainBisectView, MergeTrainEntryView, MergeTrainMetricsView, MergeTrainPathMatchRuleView,
};
pub use forge::{
    AutoscaleDecisionView, COMPUTE_SCALE_PROVIDERS, GreenFreshnessView, LivePolicyView,
    MergeQueueFilter, MergeQueueRowKind, MergeQueueUnifiedRow, MergeTrainEnqueueForm,
    MergeTrainStatusView, PathOverlapInfo, RemediationPreview, WorkloadIdentityView,
    compute_provider_label, compute_provider_wire_str,
};
pub use mantle::{
    MANTLE_STATUS_SCHEMA_V1, MAX_CAS_PEERS, MAX_DIFF_REASONS, MAX_RECENT_BUILDS, MantleBuilderNode,
    MantleCacheDiffSummary, MantleCasPeerHealth, MantleLastBuildSummary, MantleProvenanceChain,
    MantleReproducibilityState, MantleStatusSnapshot, parse_mantle_status_json,
};
pub use prism::{
    ApiTokenView, AttemptRow, HerdrPaneMeta, HerdrScrollMetrics, MachineConditionSummary,
    MachineRow, PrApprovalView, ReconcilePlanSummary, pane_meta_key,
};
pub use pulse::{
    ActiveAgentSummary, DeployReceiptSummary, FLEET_PULSE_SCHEMA_V1, FleetPulseSnapshot,
    HostPulseSummary, LatticeRunSummary, MAX_PULSE_ACTIVE_AGENTS, MAX_PULSE_DEPLOY_RECEIPTS,
    MAX_PULSE_HOSTS, MAX_PULSE_LATTICE_RUNS, MAX_PULSE_SWARM_NEWS, MAX_PULSE_TOUCHED_SAMPLE,
    SwarmNewsSummary, parse_fleet_pulse_json,
};
pub use ridge::{
    MergeTrainConflictLocationView, MergeTrainEventView, MergeTrainNextBatchPreviewView,
    MergeTrainPolicySummaryView, MergeTrainSkippedPrPreviewView,
};
#[cfg(test)]
pub use vault::parse_compute_provider_kind;
pub use vault::{
    AdmitWorkSpec, ComputeScaleInput, MergeTrainEnqueueSpec, RemediateApplySpec, WorkAdmitForm,
    WorkFilterQuery, WorkItemMeta, WorkQueueCounts, WorkQueueSummary, WorkSortMode,
    WorkStatusFilter, build_compute_scale_payload, default_compute_scale_provider,
    validate_compute_scale_input, work_meta_key,
};
