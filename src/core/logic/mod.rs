//! Core pure logic: URL/HTTP/VT, panes/ANSI, work/merge/window/machine requests, snapshot & watch.

pub(crate) mod alpha;
pub(crate) mod beta;
mod eta;
pub(crate) mod gamma;
pub(crate) mod zeta;

pub use alpha::{
    HerdrPaneGroup, LinkedPaneItem, PanesViewModel, WindowKeyOrText, api_prefix,
    build_attempt_prompt_payload, build_pane_capture_ansi_subpath, build_pane_capture_subpath,
    classify_attempt_phase_tone, classify_herdr_pane_badge, format_endpoint_label,
    format_herdr_elapsed_age, format_herdr_pane_subtitle, format_herdr_status_badge,
    format_http_status_error, format_transport_error_message, herdr_attention_rank,
    herdr_status_filter_token, is_attempt_active, map_vt_bytes_to_window_op, resolve_egglog_url,
    short_status_kind_tag,
};
#[cfg(test)]
pub use alpha::{extract_server_error_detail, format_pane_subtitle};
pub use beta::build_panes_view_model;
pub use beta::{AnsiRgb, StyledSpan};
pub use eta::{
    apply_watch_batch, condition_signal_tone, format_condition_badge_label,
    format_machine_conditions_summary, machine_matches_filter, parse_machines_json,
    parse_snapshot_json, parse_watch_poll_batch,
};
#[cfg(test)]
pub use gamma::work_matches_filter;
#[cfg(test)]
pub use gamma::{
    attach_tenant_to_work_request, build_admit_work_payload, build_cancel_work_request,
    build_promote_work_fleet_request, build_reprioritize_work_request,
    build_reprioritize_work_typed, build_reset_work_budget_request, build_window_keys_request,
    build_window_send_request,
};
pub use gamma::{
    build_admit_work_request, build_cancel_work_typed, build_merge_train_dequeue_request,
    build_merge_train_flush_request, build_merge_train_pause_request,
    build_merge_train_resume_request, build_promote_work_fleet_typed,
    build_reprioritize_work_typed_cas, build_reset_work_budget_typed,
    build_window_interrupt_request, build_window_keys_typed, build_window_send_typed,
    classify_work_badge, filter_and_sort_work, format_work_secondary_meta, summarize_work_queue,
    validate_work_admit_form,
};
pub use zeta::{
    build_attempt_interrupt_request, build_attempt_prompt_request,
    build_decide_pr_approval_request, build_drain_machine_request, build_force_clear_request,
    build_merge_train_enqueue_payload, build_pause_machine_request, build_release_claim_request,
    build_reload_config_payload, build_remediate_apply_payload, build_renew_claim_request,
    build_resume_machine_request, build_revoke_token_request, check_claim_mutation_outcome,
    classify_egglog_output, finalizer_clearable_keys, is_valid_finalizer_key, matches_filter,
    normalize_merge_train_dequeue_reason, resolve_actor_label, resolve_hc_target_address,
    validate_merge_train_enqueue_form,
};
