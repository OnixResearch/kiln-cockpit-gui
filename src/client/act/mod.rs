//! Witness-gated mutation endpoints and mutation execution dispatch.

pub(crate) mod direct;
pub(crate) mod extra;
pub(crate) mod fleet;
pub(crate) mod ops;
pub(crate) mod run;
pub(crate) mod track;

pub use direct::{
    acquire_pane_control, cancel_slurm_job, launch_slurm_cairn_dag, plan_slurm_cairn_dag,
    register_hc_connection, release_pane_control, remove_hc_connection, renew_session_claims,
    send_presence_heartbeat, submit_slurm_job, sync_project_cairns, trigger_mantle_canary,
    trigger_mantle_project_build,
};
pub use ops::{
    EnqueueMergeTrainMeta, MutationOutcome, enqueue_merge_train, flush_merge_train,
    force_clear_finalizer, pause_machine, reorder_merge_train, resume_machine, verify_egglog,
};
pub use run::execute_mutation_for_connection;
