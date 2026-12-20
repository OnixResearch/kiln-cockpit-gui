//! Pure functional core for `kiln-cockpit-gui`.
//!
//! Zero I/O, zero `iced` coupling. Delegates snapshot parsing, filter predicates,
//! freshness constants, and Rex OSC 7501 parsing to `kiln-ui-core` while owning
//! desktop-specific 60 FPS gauge interpolation and offline Egglog verification.

mod codec;
mod data;
pub mod factory;
mod logic;
pub mod rising_tide_matrix;
mod rules;
pub(crate) mod schema;
#[cfg(test)]
mod suite;
pub mod upgrade;

#[cfg(test)]
pub use kiln_fleet_core::action_witnesses::prove_work_admit;
pub use kiln_fleet_core::action_witnesses::{
    ActionBlock, CairnDependInput, CairnPromoteInput, CallerAuthContext, LivePolicyReloadMode,
    PaneControlHolder, PaneInputKind, SlurmCairnDagInput, SlurmSubmitInput, VerifiedCairnValidate,
    VerifiedClaimRelease, VerifiedClaimRenew, VerifiedFinalizerForceClear,
    VerifiedHcConnectionRegister, VerifiedHcConnectionRemove, VerifiedMachinePause,
    VerifiedMachineResume, VerifiedMergeTrainEnqueue, VerifiedMergeTrainFlush,
    VerifiedMergeTrainReorder, VerifiedPaneControlAcquire, VerifiedPaneControlRelease,
    VerifiedPaneWindowInput, VerifiedProjectsSyncCairns, VerifiedSessionRenew,
    VerifiedSlurmCairnDagLaunch, VerifiedSlurmCairnDagPlan, VerifiedSlurmCancel,
    VerifiedSlurmSubmit, prove_attempt_interrupt, prove_attempt_prompt, prove_cairn_archive,
    prove_cairn_artifact_update, prove_cairn_create, prove_cairn_depend, prove_cairn_promote,
    prove_cairn_validate, prove_claim_release, prove_claim_renew, prove_compute_scale_apply,
    prove_dispatch_toggle, prove_finalizer_force_clear, prove_hc_connection_register,
    prove_hc_connection_remove, prove_live_policy_reload, prove_machine_drain, prove_machine_pause,
    prove_machine_resume, prove_merge_train_dequeue, prove_merge_train_flush,
    prove_merge_train_pause, prove_merge_train_reorder, prove_merge_train_resume,
    prove_pane_control_acquire, prove_pane_control_release, prove_pane_window_input,
    prove_pr_approval_decision, prove_project_enroll, prove_project_remove,
    prove_projects_sync_cairns, prove_remediation_apply, prove_session_renew,
    prove_slurm_cairn_dag_launch, prove_slurm_cairn_dag_plan, prove_slurm_cancel,
    prove_slurm_submit, prove_token_revoke, prove_work_budget_reset, prove_work_cancel,
    prove_work_promote_fleet, prove_work_reprioritize, slurm_job_state_is_terminal,
};
pub use kiln_fleet_core::cairn_dag::CairnDagLaunchability;
pub use kiln_fleet_core::tokens::{ApiTokenAction, TokenRole};
pub use kiln_ui_core::DEFAULT_NUDGE_TEMPLATE;
pub use kiln_ui_core::identity::SignalTone;
/// Kiln's authoritative 30-second snapshot freshness window for state mutations.
pub use kiln_ui_core::safety::CONTROL_FRESHNESS_MS;

pub type AutoscaleProviderKind = kiln_fleet_core::autoscaler::ComputeProviderKind;
pub const HC_ALL_CONNECTION_ID: &str = kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID;
pub type ClaimRow = kiln_ui_core::fleet_snapshot::ClaimSnapshot;
pub type FinalizerRow = kiln_ui_core::fleet_snapshot::FinalizerSnapshot;
pub type PaneRow = kiln_ui_core::fleet_snapshot::PaneSnapshot;
pub type WorkRow = kiln_ui_core::fleet_snapshot::WorkSnapshot;

#[cfg(test)]
pub use codec::classify_merge_train_status_tone;
pub use codec::{
    classify_pr_touched_paths, compute_green_freshness, enrich_claim_scopes,
    enrich_work_meta_with_fallbacks, format_compact_duration_ms, format_merge_queue_sidebar_badge,
    format_plain_snapshot, format_utc_hms_ms, merge_train_entry_matches_filter,
    parse_approvals_json, parse_attempts_json, parse_autoscale_decision_json,
    parse_cairn_changes_json, parse_cairn_detail_json, parse_cairn_validation_json,
    parse_claims_json, parse_live_policy_json, parse_merge_train_status_json, parse_projects_json,
    parse_reconcile_plan_json, parse_remediation_plan_json, parse_tokens_json, parse_windows_json,
    parse_windows_meta_json, parse_work_json, parse_work_meta_and_summary,
    parse_workload_identity_json, project_merge_queue_rows, summarize_pane_osc7501,
    verify_egglog_offline,
};
pub use data::{
    ActiveAgentSummary, AdmitWorkSpec, ApiTokenView, AttemptRow, AutoscaleDecisionView,
    CAIRN_PAGE_SIZE, CLAIM_RENEW_MINUTES, COCKPIT_MODULES, COMPUTE_SCALE_PROVIDERS,
    CairnArtifactTab, CairnChangeDetailView, CairnChangeSummaryView, CairnCreateForm,
    CairnPromoteForm, CairnStageCounts, CairnStageFilter, CairnTaskItemView,
    CairnValidationResultView, ClaimItemMeta, CockpitModuleConfig, CockpitModuleSpec,
    CockpitSnapshot, CockpitTab, ComputeScaleInput, DEFAULT_ANSI_CAPTURE_LINES,
    DEFAULT_AUTOSCALE_DOWN_COOLDOWN_MS, DEFAULT_AUTOSCALE_MAX_BUDGET_CENTS_HR,
    DEFAULT_AUTOSCALE_MAX_STEP, DEFAULT_AUTOSCALE_MAX_WORKERS, DEFAULT_AUTOSCALE_MIN_WORKERS,
    DEFAULT_AUTOSCALE_POOL_ID, DEFAULT_AUTOSCALE_PRESSURE_PERMILLE, DEFAULT_AUTOSCALE_PROVIDER,
    DEFAULT_AUTOSCALE_TARGET_QUEUE_PER_WORKER, DEFAULT_AUTOSCALE_UNIT_COST_CENTS_HR,
    DEFAULT_AUTOSCALE_UP_COOLDOWN_MS, DEFAULT_CAIRN_ARCHIVE_REASON,
    DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS, DEFAULT_CAIRN_PROMOTE_PRIORITY,
    DEFAULT_FORCE_CLEAR_REASON, DEFAULT_LOCAL_URL, DEFAULT_MERGE_TRAIN_BATCH_WAIT_MS,
    DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS, DEFAULT_MERGE_TRAIN_MAX_CONFLICT_ITERS,
    DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS, DEFAULT_PANE_CAPTURE_LINES, DEFAULT_REMOTE_URL,
    DEFAULT_SLURM_CAIRN_DAG_AGENT, DEFAULT_SLURM_CAIRN_DAG_CPUS, DEFAULT_SLURM_CAIRN_DAG_PARTITION,
    DEFAULT_SLURM_CANCEL_REASON, DEFAULT_SLURM_CPUS, DEFAULT_SLURM_GPUS, DEFAULT_SLURM_MEM_MB,
    DEFAULT_SLURM_TIME_MIN, DEFAULT_WORK_BUDGET_ATTEMPTS, DEFAULT_WORK_CANCEL_REASON,
    DEFAULT_WORK_PRIORITY, DeltaApplyOutcome, DeployReceiptSummary, FLEET_PULSE_SCHEMA_V1,
    FleetPulseSnapshot, GaugeAnimator, GreenFreshnessView, HcConnectionRegisterForm, HerdrPaneMeta,
    HerdrScrollMetrics, HostPulseSummary, LatticeRunSummary, LivePolicyView,
    MANTLE_STATUS_SCHEMA_V1, MAX_ATTEMPT_PROMPT_BYTES, MAX_AUTOSCALE_POOL_ID_BYTES,
    MAX_AUTOSCALE_POOL_WORKERS, MAX_CAIRN_ARCHIVE_REASON_BYTES, MAX_CAIRN_ARTIFACT_BYTES,
    MAX_CAIRN_REQUEST_BYTES, MAX_CAS_PEERS, MAX_CONDITIONS_PER_MACHINE, MAX_DIFF_REASONS,
    MAX_FINALIZER_OR_TOKEN_ID_BYTES, MAX_FORCE_CLEAR_REASON_BYTES, MAX_HC_CONNECTION_LABEL_BYTES,
    MAX_HC_HERDR_MACHINE_BYTES, MAX_HC_SOCKET_PATH_BYTES, MAX_MACHINE_REASON_BYTES,
    MAX_MACHINE_SLOT_CAP, MAX_MERGE_TRAIN_ENTRIES, MAX_MERGE_TRAIN_IDENT_BYTES,
    MAX_MERGE_TRAIN_REASON_LEN, MAX_PANE_CAPTURE_LINES, MAX_PROJECT_CHECKOUT_BYTES,
    MAX_PROJECT_SLUG_CHARS, MAX_PULSE_ACTIVE_AGENTS, MAX_PULSE_DEPLOY_RECEIPTS, MAX_PULSE_HOSTS,
    MAX_PULSE_LATTICE_RUNS, MAX_PULSE_SWARM_NEWS, MAX_PULSE_TOUCHED_SAMPLE, MAX_RECENT_BUILDS,
    MAX_SESSION_ID_BYTES, MAX_SLURM_ARG_BYTES, MAX_SLURM_CAIRN_DAG_CPUS,
    MAX_SLURM_CANCEL_REASON_BYTES, MAX_SLURM_COMMAND_ARGS, MAX_SLURM_DAG_ROOT_CHIPS,
    MAX_SLURM_JOB_ID_BYTES, MAX_SLURM_PARTITION_BYTES, MAX_TOP_CAIRN_REPOS, MAX_TOP_WORK_REPOS,
    MAX_USER_HC_CONNECTIONS, MAX_WATCH_EVENTS_PER_BATCH, MAX_WINDOW_KEYS, MAX_WINDOW_SEND_BYTES,
    MAX_WORK_CANCEL_REASON_BYTES, MAX_WORK_PERMITTED_PATHS, MAX_WORK_PRIORITY,
    MERGE_TRAIN_GREEN_DANGER_MS, MERGE_TRAIN_GREEN_WARN_MS, MIN_SLURM_MEM_MB,
    MachineConditionSummary, MachineRow, MantleBuilderNode, MantleCacheDiffSummary,
    MantleCasPeerHealth, MantleLastBuildSummary, MantleProvenanceChain, MantleReproducibilityState,
    MantleStatusSnapshot, MergeQueueFilter, MergeQueueRowKind, MergeQueueUnifiedRow,
    MergeTrainActiveBatchView, MergeTrainAllowlistRuleView, MergeTrainBisectPhaseView,
    MergeTrainBisectView, MergeTrainConflictLocationView, MergeTrainEnqueueForm,
    MergeTrainEnqueueSpec, MergeTrainEntryView, MergeTrainEventView, MergeTrainMetricsView,
    MergeTrainNextBatchPreviewView, MergeTrainPathMatchRuleView, MergeTrainPolicySummaryView,
    MergeTrainSkippedPrPreviewView, MergeTrainStatusView, PANE_LEASE_WARNING_MS,
    PROJECTS_PREVIEW_LIMIT, PathOverlapInfo, PendingMutation, PrApprovalView, ProjectEnrollForm,
    ProjectRecordView, ReconcilePlanSummary, RemediateApplySpec, RemediationPreview,
    SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW, SLURM_CAIRN_DAG_AGENTS,
    SLURM_CAIRN_DAG_PARTITIONS, SlurmCairnDagForm, SlurmSubmitForm, SwarmNewsSummary,
    TARGET_FRAME_SECS, VALID_FINALIZER_KEYS, VerifiedEgglogRemoteProof, WORK_PAGE_SIZE,
    WatchEventFrame, WatchPollBatch, WorkAdmitForm, WorkFilterQuery, WorkItemMeta, WorkQueueCounts,
    WorkQueueSummary, WorkSortMode, WorkStatusFilter, WorkloadIdentityView,
    attempt_effective_state, build_compute_scale_payload, cairn_active_graph,
    cairn_detail_structural_gates_pass, cairn_launch_candidates, cairn_structural_gates_pass,
    check_freshness, claim_renew_minutes_for_scope, compute_provider_label,
    compute_provider_wire_str, default_compute_scale_provider, derive_hc_connection_id_from_label,
    extract_origin, finalizer_key_wire_str, machine_is_degraded, module_spec, normalize_base_url,
    pane_meta_key, parse_cli_args, parse_fleet_pulse_json, parse_mantle_status_json,
    project_has_checkout, project_is_dispatchable, prove_egglog_remote_proof,
    resolve_launch_modules, resolve_module_config_path, sanitize_bearer_token,
    slurm_readiness_from_status, snapshot_is_connected, tab_label, unavailable_machine_names,
    validate_compute_scale_input, work_meta_key,
};
#[cfg(test)]
pub use data::{CLAIM_WHOLE_MACHINE_RENEW_MINUTES, LaunchArgs, parse_compute_provider_kind};
pub use logic::{AnsiRgb, StyledSpan};
pub use logic::{
    HerdrPaneGroup, LinkedPaneItem, PanesViewModel, WindowKeyOrText, api_prefix, apply_watch_batch,
    build_admit_work_request, build_attempt_interrupt_request, build_attempt_prompt_payload,
    build_attempt_prompt_request, build_cancel_work_typed, build_decide_pr_approval_request,
    build_drain_machine_request, build_force_clear_request, build_merge_train_dequeue_request,
    build_merge_train_enqueue_payload, build_merge_train_flush_request,
    build_merge_train_pause_request, build_merge_train_resume_request,
    build_pane_capture_ansi_subpath, build_pane_capture_subpath, build_panes_view_model,
    build_pause_machine_request, build_promote_work_fleet_typed, build_release_claim_request,
    build_reload_config_payload, build_remediate_apply_payload, build_renew_claim_request,
    build_reprioritize_work_typed_cas, build_reset_work_budget_typed, build_resume_machine_request,
    build_revoke_token_request, build_window_interrupt_request, build_window_keys_typed,
    build_window_send_typed, check_claim_mutation_outcome, classify_attempt_phase_tone,
    classify_egglog_output, classify_herdr_pane_badge, classify_work_badge, condition_signal_tone,
    filter_and_sort_work, finalizer_clearable_keys, format_condition_badge_label,
    format_endpoint_label, format_herdr_elapsed_age, format_herdr_pane_subtitle,
    format_herdr_status_badge, format_http_status_error, format_machine_conditions_summary,
    format_transport_error_message, format_work_secondary_meta, herdr_attention_rank,
    herdr_status_filter_token, is_attempt_active, is_valid_finalizer_key, machine_matches_filter,
    map_vt_bytes_to_window_op, matches_filter, normalize_merge_train_dequeue_reason,
    parse_machines_json, parse_snapshot_json, parse_watch_poll_batch, resolve_actor_label,
    resolve_egglog_url, resolve_hc_target_address, short_status_kind_tag, summarize_work_queue,
    validate_merge_train_enqueue_form, validate_work_admit_form,
};
#[cfg(test)]
pub use logic::{
    attach_tenant_to_work_request, build_admit_work_payload, build_cancel_work_request,
    build_promote_work_fleet_request, build_reprioritize_work_request,
    build_reprioritize_work_typed, build_reset_work_budget_request, build_window_keys_request,
    build_window_send_request, extract_server_error_detail, format_pane_subtitle,
    work_matches_filter,
};
pub use rising_tide_matrix::{
    ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1, CANONICAL_FLEET_REPOS,
    ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1, RISING_TIDE_EVIDENCE_SCHEMA_V1,
    RISING_TIDE_MATRIX_ROUTE, RisingTideCellEvidence, RisingTideCellStatus, RisingTideColumn,
    RisingTideColumnSchema, RisingTideMatrixError, RisingTideMatrixRow, RisingTideMatrixSnapshot,
    RisingTideMatrixSource, RisingTideMatrixSummary, SSE_EVENT_RISING_TIDE_MATRIX,
    abbreviate_digest, compute_matrix_summary, is_valid_blake3_ref, parse_rising_tide_matrix_json,
    parse_rising_tide_matrix_str,
};
pub use rules::{
    CairnPromoteSpec, CairnPromoteValidationSpec, CallerPermissions, ConflictBanner,
    CoordinatorStreamEvent, DEFAULT_STREAM_HISTORY_LINES, EtagCache, FetchOutcome,
    PaneControlUiState, SlurmJobDetailView, SlurmJobFilter, SlurmLogStream, WorkQueueSubView,
    build_cairn_archive_request, build_cairn_artifact_request_cas, build_cairn_create_request,
    build_cairn_depend_request, build_cairn_detail_subpath, build_cairn_promote_request,
    build_cairn_validate_request, build_enroll_project_request_cas,
    build_hc_connection_register_request, build_hc_connection_remove_request,
    build_machine_windows_subpath, build_pane_capture_ansi_subpath_for_connection,
    build_pane_capture_subpath_for_connection, build_pane_control_acquire_request,
    build_pane_control_release_request, build_pane_control_subpath,
    build_pane_stream_subpath_for_connection, build_presence_heartbeat_request,
    build_projects_sync_cairns_request, build_remove_project_request_cas,
    build_renew_session_request, build_slurm_cairn_dag_launch_request, build_slurm_cancel_request,
    build_slurm_job_detail_subpath, build_slurm_submit_request,
    build_window_interrupt_request_for_connection, build_window_keys_typed_for_connection,
    build_window_send_typed_for_connection, build_windows_list_subpath,
    cairn_change_tasks_complete, classify_cairn_stage_tone, classify_claim_ttl_badge,
    classify_conflict_response, classify_slurm_partition_tone, classify_slurm_phase_tone,
    compute_artifact_blake3, derive_pane_control_ui_at, effective_hc_connections,
    evaluate_cairn_dag_launchability, extract_cairn_change_id_from_work,
    filter_and_sort_work_scoped, filter_cairn_changes, find_hc_connection_profile,
    format_hc_connection_chip_label, format_hc_connection_header_badge,
    format_projects_sync_cairns_notice, format_renew_claim_notice, format_renew_session_notice,
    format_slurm_cairn_dag_launch_notice, format_slurm_elapsed_limit, format_slurm_job_log_text,
    format_slurm_max_time, format_viewing_indicator, format_whoami_badge,
    is_removable_hc_connection, merge_active_and_archived_cairn_changes, parse_bulk_windows_json,
    parse_claim_meta_json, parse_coordinator_stream_event, parse_fairness_status_json,
    parse_hc_connection_profile_json, parse_hc_connections_json, parse_pane_control_state_json,
    parse_presence_list_json, parse_projects_sync_cairns_response_json,
    parse_renew_claim_bumped_fence, parse_renew_session_response_json,
    parse_slurm_cairn_dag_launch_response_json, parse_slurm_job_detail_json,
    parse_slurm_job_summary_json, parse_slurm_status_json, parse_whoami_json,
    project_matches_filter, resolve_active_hc_connection, should_auto_renew_pane_control,
    slurm_cairn_dag_candidate_changes, slurm_cairn_dag_candidate_repos, slurm_job_matches_filter,
    summarize_cairn_stages, summarize_fairness_strip, synthetic_all_hc_connections_response,
    validate_cairn_create_form, validate_cairn_promote_inputs, validate_project_enroll_form,
    validate_slurm_job_id, viewers_for_cairn_change, viewers_for_pane, work_matches_mine,
};
#[cfg(test)]
pub use rules::{
    ConflictKind, MAX_ETAG_CACHE_ENTRIES, build_cairn_archive_payload,
    build_cairn_artifact_payload, build_cairn_artifact_request, build_cairn_depend_payload,
    build_cairn_promote_payload, build_cairn_validate_payload, build_enroll_project_payload,
    build_enroll_project_request, build_pane_stream_subpath, build_remove_project_payload,
    build_remove_project_request, decode_base64_standard, derive_pane_control_ui,
    format_pane_lease_remaining, slurm_mutation_allowed, synthetic_all_hc_connection_profile,
};

#[must_use]
pub(crate) fn abbreviate_id(raw: &str, max_chars: usize) -> String {
    logic::alpha::portal::abbreviate_id(raw, max_chars)
}

#[must_use]
pub(crate) fn active_attempt_count(attempts: &[AttemptRow]) -> usize {
    logic::alpha::glyph::active_attempt_count(attempts)
}

#[must_use]
pub(crate) fn parse_ansi_styled_lines(raw: &str, max_lines: usize) -> Vec<Vec<StyledSpan>> {
    logic::beta::tablet::parse_ansi_styled_lines(raw, max_lines)
}

#[must_use]
pub(crate) fn summarize_work_repos(work: &[WorkRow]) -> Vec<(String, usize)> {
    logic::gamma::sieve::summarize_work_repos(work)
}

pub(crate) fn build_merge_train_reorder_payload(
    pr_number: u64,
    new_position: usize,
    actor: Option<&str>,
) -> Result<serde_json::Value, String> {
    logic::zeta::quorum::build_merge_train_reorder_payload(pr_number, new_position, actor)
}

#[must_use]
pub(crate) fn merge_train_in_flight_count(mt: &MergeTrainStatusView) -> usize {
    codec::beryl::zeta::merge_train_in_flight_count(mt)
}

#[must_use]
pub(crate) fn summarize_cairn_repos(changes: &[CairnChangeSummaryView]) -> Vec<(String, usize)> {
    rules::jade::alpha::summarize_cairn_repos(changes)
}

#[must_use]
pub(crate) fn active_claim_sessions(
    claims: &[ClaimRow],
    claim_meta: &std::collections::BTreeMap<String, ClaimItemMeta>,
) -> Vec<(String, usize)> {
    rules::topaz::alpha::active_claim_sessions(claims, claim_meta)
}

#[must_use]
pub(crate) fn count_slurm_active_jobs(
    status: Option<&kiln_fleet_core::wire_types::SlurmClusterStatusDto>,
) -> (usize, usize) {
    rules::opal::alpha::count_slurm_active_jobs(status)
}

#[must_use]
pub(crate) fn slurm_cairn_dag_planned_count(
    resp: &kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
) -> usize {
    rules::opal::zeta::slurm_cairn_dag_planned_count(resp)
}

#[cfg(test)]
#[must_use]
pub(crate) fn slurm_cairn_dag_launchable_count(
    changes: &[CairnChangeSummaryView],
    repository: &str,
    root_change_id: Option<&str>,
) -> usize {
    rules::opal::eta::slurm_cairn_dag_launchable_count(changes, repository, root_change_id)
}
