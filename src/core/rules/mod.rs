//! Domain rules: Cairn/project forms, multi-user floor control, claims, Slurm, and HC connections.

pub(crate) mod jade;
pub(crate) mod onyx;
pub(crate) mod opal;
pub(crate) mod quartz;
pub(crate) mod slate;
pub(crate) mod topaz;

pub use jade::{
    CairnPromoteSpec, CairnPromoteValidationSpec, build_cairn_archive_request,
    build_cairn_artifact_request_cas, build_cairn_create_request, build_cairn_depend_request,
    build_cairn_detail_subpath, build_cairn_promote_request, build_cairn_validate_request,
    build_enroll_project_request_cas, build_remove_project_request_cas, classify_cairn_stage_tone,
    filter_cairn_changes, merge_active_and_archived_cairn_changes, project_matches_filter,
    summarize_cairn_stages, validate_cairn_create_form, validate_cairn_promote_inputs,
    validate_project_enroll_form,
};
#[cfg(test)]
pub use jade::{
    build_cairn_archive_payload, build_cairn_artifact_payload, build_cairn_artifact_request,
    build_cairn_depend_payload, build_cairn_promote_payload, build_cairn_validate_payload,
    build_enroll_project_payload, build_enroll_project_request, build_remove_project_payload,
    build_remove_project_request,
};
#[cfg(test)]
pub use onyx::synthetic_all_hc_connection_profile;
pub use onyx::{
    build_hc_connection_register_request, build_hc_connection_remove_request,
    build_machine_windows_subpath, build_pane_capture_ansi_subpath_for_connection,
    build_pane_capture_subpath_for_connection, build_pane_stream_subpath_for_connection,
    build_window_interrupt_request_for_connection, build_window_keys_typed_for_connection,
    build_window_send_typed_for_connection, build_windows_list_subpath, effective_hc_connections,
    find_hc_connection_profile, format_hc_connection_chip_label, format_hc_connection_header_badge,
    is_removable_hc_connection, parse_hc_connection_profile_json, parse_hc_connections_json,
    resolve_active_hc_connection, synthetic_all_hc_connections_response,
};
#[cfg(test)]
pub use opal::slurm_mutation_allowed;
pub use opal::{
    SlurmJobDetailView, SlurmJobFilter, SlurmLogStream, WorkQueueSubView,
    build_projects_sync_cairns_request, build_slurm_cairn_dag_launch_request,
    build_slurm_cancel_request, build_slurm_job_detail_subpath, build_slurm_submit_request,
    cairn_change_tasks_complete, classify_slurm_partition_tone, classify_slurm_phase_tone,
    evaluate_cairn_dag_launchability, extract_cairn_change_id_from_work,
    format_projects_sync_cairns_notice, format_slurm_cairn_dag_launch_notice,
    format_slurm_elapsed_limit, format_slurm_job_log_text, format_slurm_max_time,
    parse_projects_sync_cairns_response_json, parse_slurm_cairn_dag_launch_response_json,
    parse_slurm_job_detail_json, parse_slurm_job_summary_json, parse_slurm_status_json,
    slurm_cairn_dag_candidate_changes, slurm_cairn_dag_candidate_repos, slurm_job_matches_filter,
    validate_slurm_job_id,
};
pub use quartz::{
    CallerPermissions, CoordinatorStreamEvent, DEFAULT_STREAM_HISTORY_LINES, EtagCache,
    FetchOutcome, format_whoami_badge, parse_bulk_windows_json, parse_coordinator_stream_event,
    parse_whoami_json,
};
#[cfg(test)]
pub use quartz::{MAX_ETAG_CACHE_ENTRIES, build_pane_stream_subpath, decode_base64_standard};
#[cfg(test)]
pub use slate::derive_pane_control_ui;
pub use slate::{
    ConflictBanner, PaneControlUiState, build_pane_control_acquire_request,
    build_pane_control_release_request, build_pane_control_subpath,
    build_presence_heartbeat_request, classify_conflict_response, compute_artifact_blake3,
    derive_pane_control_ui_at, filter_and_sort_work_scoped, format_viewing_indicator,
    parse_fairness_status_json, parse_pane_control_state_json, parse_presence_list_json,
    should_auto_renew_pane_control, summarize_fairness_strip, viewers_for_cairn_change,
    viewers_for_pane, work_matches_mine,
};
#[cfg(test)]
pub use slate::{ConflictKind, format_pane_lease_remaining};
pub use topaz::{
    build_renew_session_request, classify_claim_ttl_badge, format_renew_claim_notice,
    format_renew_session_notice, parse_claim_meta_json, parse_renew_claim_bumped_fence,
    parse_renew_session_response_json,
};
