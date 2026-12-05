//! Thin imperative HTTP + SSE client shell for `kiln-cockpit-gui`.

mod act;
mod base;
mod inbox;
#[cfg(not(target_arch = "wasm32"))]
mod nativewire;
mod query;
mod webstream;
#[cfg(target_arch = "wasm32")]
mod webwire;
mod wire;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod suite;

pub use act::{
    EnqueueMergeTrainMeta, MutationOutcome, acquire_pane_control, cancel_slurm_job,
    enqueue_merge_train, execute_mutation_for_connection, flush_merge_train, force_clear_finalizer,
    launch_slurm_cairn_dag, pause_machine, plan_slurm_cairn_dag, register_hc_connection,
    release_pane_control, remove_hc_connection, renew_session_claims, reorder_merge_train,
    resume_machine, send_presence_heartbeat, submit_slurm_job, sync_project_cairns,
    trigger_mantle_canary, trigger_mantle_project_build, verify_egglog,
};
pub use base::{
    MutationError, auth_header_value, clear_etag_cache, has_bearer_token, resolve_default_url,
    unix_now_ms,
};
pub use inbox::answer_decision;
pub use query::{
    PaneCaptureResult, WatchStepOutcome, WindowsBatch, WorkScopeBatch, build_pane_stream_url,
    capture_pane, fetch_archived_cairn_changes, fetch_cairn_detail, fetch_compute_scale_plan,
    fetch_fleet_pulse, fetch_hc_connections, fetch_pane_control, fetch_panes_for_connection_fresh,
    fetch_reconcile_plan, fetch_remediation_plan, fetch_slurm_job_detail, fetch_slurm_status,
    fetch_slurm_status_live, fetch_snapshot, fetch_snapshot_cached_for_connection,
    fetch_snapshot_for_connection, fetch_windows_for_connection, fetch_work_scoped, poll_watch,
    poll_watch_or_resync_for_connection, wait_next_sse_event,
};
pub use webstream::{
    StreamPhase, build_pane_ws_url, extract_cockpit_sse_frame_bytes, extract_stream_payload,
    stream_cockpit_events_chunk, stream_watch_sse_line,
};
