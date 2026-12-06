//! Core domain data types, constants, forms, snapshot structures, and pending mutations.

mod alpha;
mod beta;
mod gamma;
mod zeta;

pub use alpha::{
    CAIRN_PAGE_SIZE, CLAIM_RENEW_MINUTES, COCKPIT_MODULES, CockpitModuleConfig, CockpitModuleSpec,
    CockpitTab, DEFAULT_AUTOSCALE_DOWN_COOLDOWN_MS, DEFAULT_AUTOSCALE_MAX_BUDGET_CENTS_HR,
    DEFAULT_AUTOSCALE_MAX_STEP, DEFAULT_AUTOSCALE_MAX_WORKERS, DEFAULT_AUTOSCALE_MIN_WORKERS,
    DEFAULT_AUTOSCALE_POOL_ID, DEFAULT_AUTOSCALE_PRESSURE_PERMILLE, DEFAULT_AUTOSCALE_PROVIDER,
    DEFAULT_AUTOSCALE_TARGET_QUEUE_PER_WORKER, DEFAULT_AUTOSCALE_UNIT_COST_CENTS_HR,
    DEFAULT_AUTOSCALE_UP_COOLDOWN_MS, DEFAULT_CAIRN_ARCHIVE_REASON,
    DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS, DEFAULT_CAIRN_PROMOTE_PRIORITY,
    DEFAULT_FORCE_CLEAR_REASON, DEFAULT_LOCAL_URL, DEFAULT_MERGE_TRAIN_BATCH_WAIT_MS,
    DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS, DEFAULT_MERGE_TRAIN_MAX_CONFLICT_ITERS,
    DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS, DEFAULT_REMOTE_URL, DEFAULT_SLURM_CAIRN_DAG_AGENT,
    DEFAULT_SLURM_CAIRN_DAG_CPUS, DEFAULT_SLURM_CAIRN_DAG_PARTITION, DEFAULT_SLURM_CANCEL_REASON,
    DEFAULT_SLURM_CPUS, DEFAULT_SLURM_GPUS, DEFAULT_SLURM_MEM_MB, DEFAULT_SLURM_TIME_MIN,
    DEFAULT_WORK_BUDGET_ATTEMPTS, DEFAULT_WORK_CANCEL_REASON, DEFAULT_WORK_PRIORITY,
    MAX_AUTOSCALE_POOL_ID_BYTES, MAX_AUTOSCALE_POOL_WORKERS, MAX_CAIRN_ARCHIVE_REASON_BYTES,
    MAX_CAIRN_ARTIFACT_BYTES, MAX_CAIRN_REQUEST_BYTES, MAX_CONDITIONS_PER_MACHINE,
    MAX_FINALIZER_OR_TOKEN_ID_BYTES, MAX_FORCE_CLEAR_REASON_BYTES, MAX_HC_CONNECTION_LABEL_BYTES,
    MAX_HC_HERDR_MACHINE_BYTES, MAX_HC_SOCKET_PATH_BYTES, MAX_MACHINE_REASON_BYTES,
    MAX_MACHINE_SLOT_CAP, MAX_MERGE_TRAIN_IDENT_BYTES, MAX_MERGE_TRAIN_REASON_LEN,
    MAX_PROJECT_CHECKOUT_BYTES, MAX_PROJECT_SLUG_CHARS, MAX_SESSION_ID_BYTES, MAX_SLURM_ARG_BYTES,
    MAX_SLURM_CAIRN_DAG_CPUS, MAX_SLURM_CANCEL_REASON_BYTES, MAX_SLURM_COMMAND_ARGS,
    MAX_SLURM_DAG_ROOT_CHIPS, MAX_SLURM_JOB_ID_BYTES, MAX_SLURM_PARTITION_BYTES,
    MAX_TOP_CAIRN_REPOS, MAX_TOP_WORK_REPOS, MAX_WATCH_EVENTS_PER_BATCH, MAX_WINDOW_KEYS,
    MAX_WINDOW_SEND_BYTES, MAX_WORK_CANCEL_REASON_BYTES, MAX_WORK_PERMITTED_PATHS,
    MAX_WORK_PRIORITY, MERGE_TRAIN_GREEN_DANGER_MS, MERGE_TRAIN_GREEN_WARN_MS, MIN_SLURM_MEM_MB,
    PANE_LEASE_WARNING_MS, PROJECTS_PREVIEW_LIMIT, SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW,
    SLURM_CAIRN_DAG_AGENTS, SLURM_CAIRN_DAG_PARTITIONS, VALID_FINALIZER_KEYS, WORK_PAGE_SIZE,
    claim_renew_minutes_for_scope, module_spec, parse_cli_args, resolve_launch_modules,
    resolve_module_config_path, tab_label,
};
#[cfg(test)]
pub use alpha::{CLAIM_WHOLE_MACHINE_RENEW_MINUTES, LaunchArgs};
#[cfg(test)]
pub use beta::parse_compute_provider_kind;
pub use beta::{
    ActiveAgentSummary, AdmitWorkSpec, ApiTokenView, AttemptRow, AutoscaleDecisionView,
    COMPUTE_SCALE_PROVIDERS, ComputeScaleInput, DeployReceiptSummary, FLEET_PULSE_SCHEMA_V1,
    FleetPulseSnapshot, GreenFreshnessView, HerdrPaneMeta, HerdrScrollMetrics, HostPulseSummary,
    LatticeRunSummary, LivePolicyView, MANTLE_STATUS_SCHEMA_V1, MAX_CAS_PEERS, MAX_DIFF_REASONS,
    MAX_PULSE_ACTIVE_AGENTS, MAX_PULSE_DEPLOY_RECEIPTS, MAX_PULSE_HOSTS, MAX_PULSE_LATTICE_RUNS,
    MAX_PULSE_SWARM_NEWS, MAX_PULSE_TOUCHED_SAMPLE, MAX_RECENT_BUILDS, MachineConditionSummary,
    MachineRow, MantleBuilderNode, MantleCacheDiffSummary, MantleCasPeerHealth,
    MantleLastBuildSummary,
    MantleProvenanceChain, MantleReproducibilityState, MantleStatusSnapshot, MergeQueueFilter,
    MergeQueueRowKind,
    MergeQueueUnifiedRow,
    MergeTrainActiveBatchView, MergeTrainAllowlistRuleView, MergeTrainBisectPhaseView,
    MergeTrainBisectView, MergeTrainConflictLocationView, MergeTrainEnqueueForm,
    MergeTrainEnqueueSpec, MergeTrainEntryView, MergeTrainEventView, MergeTrainMetricsView,
    MergeTrainNextBatchPreviewView, MergeTrainPathMatchRuleView, MergeTrainPolicySummaryView,
    MergeTrainSkippedPrPreviewView, MergeTrainStatusView, PathOverlapInfo, PrApprovalView,
    ReconcilePlanSummary, RemediateApplySpec, RemediationPreview, SwarmNewsSummary, WorkAdmitForm,
    WorkFilterQuery, WorkItemMeta, WorkQueueCounts, WorkQueueSummary, WorkSortMode,
    WorkStatusFilter, WorkloadIdentityView, build_compute_scale_payload, compute_provider_label,
    compute_provider_wire_str, default_compute_scale_provider, pane_meta_key,
    parse_fleet_pulse_json, parse_mantle_status_json, validate_compute_scale_input, work_meta_key,
};
pub use gamma::{
    CairnArtifactTab, CairnChangeDetailView, CairnChangeSummaryView, CairnCreateForm,
    CairnPromoteForm, CairnStageCounts, CairnStageFilter, CairnTaskItemView,
    CairnValidationResultView, ClaimItemMeta, CockpitSnapshot, DeltaApplyOutcome,
    HcConnectionRegisterForm, MAX_MERGE_TRAIN_ENTRIES, MAX_USER_HC_CONNECTIONS, ProjectEnrollForm,
    ProjectRecordView, SlurmCairnDagForm, SlurmSubmitForm, VerifiedEgglogRemoteProof,
    WatchEventFrame, WatchPollBatch, attempt_effective_state, cairn_active_graph,
    cairn_detail_structural_gates_pass, cairn_launch_candidates, cairn_structural_gates_pass,
    derive_hc_connection_id_from_label, finalizer_key_wire_str, machine_is_degraded,
    project_has_checkout, project_is_dispatchable, prove_egglog_remote_proof,
    slurm_readiness_from_status, snapshot_is_connected, unavailable_machine_names,
};
pub use zeta::{
    DEFAULT_ANSI_CAPTURE_LINES, DEFAULT_PANE_CAPTURE_LINES, GaugeAnimator,
    MAX_ATTEMPT_PROMPT_BYTES, MAX_PANE_CAPTURE_LINES, PendingMutation, TARGET_FRAME_SECS,
    check_freshness, extract_origin, normalize_base_url, sanitize_bearer_token,
};
