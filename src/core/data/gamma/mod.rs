//! Cairn/project views, cockpit snapshot, watch frames, readiness, and structural gates.

mod nexus;
mod quorum;
mod relay;

pub use nexus::{
    CairnArtifactTab, CairnChangeDetailView, CairnChangeSummaryView, CairnCreateForm,
    CairnPromoteForm, CairnStageCounts, CairnStageFilter, CairnTaskItemView,
    CairnValidationResultView, ProjectEnrollForm, ProjectRecordView,
};
pub use quorum::{
    attempt_effective_state, cairn_active_graph, cairn_detail_structural_gates_pass,
    cairn_launch_candidates, cairn_structural_gates_pass, derive_hc_connection_id_from_label,
    finalizer_key_wire_str, machine_is_degraded, project_has_checkout, project_is_dispatchable,
    slurm_readiness_from_status, snapshot_is_connected, unavailable_machine_names,
};
pub use relay::{
    ClaimItemMeta, CockpitSnapshot, DeltaApplyOutcome, HcConnectionRegisterForm,
    MAX_MERGE_TRAIN_ENTRIES, MAX_USER_HC_CONNECTIONS, SlurmCairnDagForm, SlurmSubmitForm,
    VerifiedEgglogRemoteProof, WatchEventFrame, WatchPollBatch, prove_egglog_remote_proof,
};
