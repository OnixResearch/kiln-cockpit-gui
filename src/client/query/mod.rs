//! Read-only fleet, snapshot, watch, and pane query endpoints.

pub(crate) mod aux;
pub(crate) mod fallback;
pub(crate) mod nodes;
pub(crate) mod queue;
pub(crate) mod state;
pub(crate) mod view;

pub use aux::{fetch_archived_cairn_changes, fetch_cairn_detail, fetch_fleet_pulse};
pub use nodes::{
    WindowsBatch, fetch_hc_connections, fetch_panes_for_connection_fresh,
    fetch_windows_for_connection,
};
pub use queue::{
    WorkScopeBatch, fetch_compute_scale_plan, fetch_reconcile_plan, fetch_remediation_plan,
    fetch_slurm_job_detail, fetch_slurm_status, fetch_slurm_status_live, fetch_work_scoped,
};
pub use state::{
    fetch_snapshot, fetch_snapshot_cached_for_connection, fetch_snapshot_for_connection,
};
pub use view::{
    PaneCaptureResult, WatchStepOutcome, build_pane_stream_url, capture_pane, fetch_pane_control,
    poll_watch, poll_watch_or_resync_for_connection, wait_next_sse_event,
};
