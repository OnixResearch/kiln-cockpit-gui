//! Pending mutation enum holding proof-carrying witnesses for Tier-2/3 actions.

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PendingMutation {
    DrainMachine {
        witness: kiln_fleet_core::action_witnesses::VerifiedMachineDrain,
    },
    PauseMachine {
        witness: kiln_fleet_core::action_witnesses::VerifiedMachinePause,
        reason: String,
    },
    ResumeMachine {
        witness: kiln_fleet_core::action_witnesses::VerifiedMachineResume,
    },
    DispatchPause {
        witness: kiln_fleet_core::action_witnesses::VerifiedDispatchToggle,
    },
    RenewClaim {
        witness: kiln_fleet_core::action_witnesses::VerifiedClaimRenew,
        scope: String,
    },
    ReleaseClaim {
        witness: kiln_fleet_core::action_witnesses::VerifiedClaimRelease,
        scope: String,
    },
    ForceClearFinalizer {
        witness: kiln_fleet_core::action_witnesses::VerifiedFinalizerForceClear,
    },
    PromptAttempt {
        witness: kiln_fleet_core::action_witnesses::VerifiedAttemptPrompt,
        agent_name: String,
    },
    InterruptAttempt {
        witness: kiln_fleet_core::action_witnesses::VerifiedAttemptInterrupt,
        agent_name: String,
    },
    RevokeToken {
        witness: kiln_fleet_core::action_witnesses::VerifiedTokenRevoke,
    },
    DecidePrApproval {
        witness: kiln_fleet_core::action_witnesses::VerifiedPrApprovalDecision,
    },
    ReloadConfig {
        witness: kiln_fleet_core::action_witnesses::VerifiedLivePolicyReload,
        machine_slot: Option<(String, u32)>,
        autonomous_reconcile: Option<bool>,
        auto_remediate: Option<bool>,
        reload_from_disk: bool,
    },
    ApplyRemediation {
        witness: kiln_fleet_core::action_witnesses::VerifiedRemediationApply,
        repository: String,
        branch: String,
        revision: String,
        candidate_id: String,
        gate_name: String,
        error_summary: String,
    },
    ApplyComputeScale {
        witness: kiln_fleet_core::action_witnesses::VerifiedComputeScaleApply,
        min_workers: u32,
        max_workers: u32,
        queue_depth: u32,
        active_workers: u32,
        idle_workers: u32,
        pressure_permille: u16,
    },
    MergeTrainPause {
        witness: kiln_fleet_core::action_witnesses::VerifiedMergeTrainPause,
        reason: Option<String>,
    },
    MergeTrainResume {
        witness: kiln_fleet_core::action_witnesses::VerifiedMergeTrainResume,
    },
    MergeTrainDequeue {
        witness: kiln_fleet_core::action_witnesses::VerifiedMergeTrainDequeue,
        reason: String,
        cancels_in_flight: bool,
        active_batch_id: Option<String>,
    },
    MergeTrainFlush {
        witness: kiln_fleet_core::action_witnesses::VerifiedMergeTrainFlush,
        actor: Option<String>,
    },
    MergeTrainReorder {
        witness: kiln_fleet_core::action_witnesses::VerifiedMergeTrainReorder,
    },
    MergeTrainEnqueue {
        witness: kiln_fleet_core::action_witnesses::VerifiedMergeTrainEnqueue,
        change_id: Option<String>,
        author: String,
        last_green_ms: Option<u64>,
        touched_paths: Vec<String>,
    },
    AdmitWork {
        witness: kiln_fleet_core::action_witnesses::VerifiedWorkAdmit,
        requested_outcome: String,
        permitted_paths: Vec<String>,
        interactive: bool,
    },
    ReprioritizeWork {
        witness: kiln_fleet_core::action_witnesses::VerifiedWorkReprioritize,
        title: String,
        expected_rv: Option<u64>,
    },
    ResetWorkBudget {
        witness: kiln_fleet_core::action_witnesses::VerifiedWorkBudgetReset,
        title: String,
        add_attempts: u32,
    },
    PromoteWorkFleet {
        witness: kiln_fleet_core::action_witnesses::VerifiedWorkPromoteFleet,
        title: String,
        interactive: bool,
    },
    CancelWork {
        witness: kiln_fleet_core::action_witnesses::VerifiedWorkCancel,
        title: String,
        reason: String,
    },
    SendWindowText {
        witness: kiln_fleet_core::action_witnesses::VerifiedPaneWindowInput,
    },
    SendWindowKeys {
        witness: kiln_fleet_core::action_witnesses::VerifiedPaneWindowInput,
        keys: Vec<String>,
    },
    InterruptWindow {
        witness: kiln_fleet_core::action_witnesses::VerifiedPaneWindowInput,
    },
    EnrollProject {
        witness: kiln_fleet_core::action_witnesses::VerifiedProjectEnroll,
        mode: String,
        expected_rv: Option<u64>,
    },
    RemoveProject {
        witness: kiln_fleet_core::action_witnesses::VerifiedProjectRemove,
        cancel_queued_work: bool,
        expected_rv: Option<u64>,
    },
    CairnCreate {
        witness: kiln_fleet_core::action_witnesses::VerifiedCairnCreate,
        request: String,
        domain: Option<String>,
    },
    CairnUpdateArtifact {
        witness: kiln_fleet_core::action_witnesses::VerifiedCairnArtifactUpdate,
        expected_blake3: Option<String>,
    },
    CairnValidate {
        witness: kiln_fleet_core::action_witnesses::VerifiedCairnValidate,
    },
    CairnDepend {
        witness: kiln_fleet_core::action_witnesses::VerifiedCairnDepend,
    },
    CairnPromote {
        witness: kiln_fleet_core::action_witnesses::VerifiedCairnPromote,
        interactive: bool,
        permitted_paths: Vec<String>,
    },
    CairnArchive {
        witness: kiln_fleet_core::action_witnesses::VerifiedCairnArchive,
        reason: Option<String>,
    },
    RenewSession {
        witness: kiln_fleet_core::action_witnesses::VerifiedSessionRenew,
        tool: Option<String>,
        lease_minutes: Option<u64>,
    },
    SubmitSlurmJob {
        witness: kiln_fleet_core::action_witnesses::VerifiedSlurmSubmit,
        expected_rv: Option<u64>,
    },
    LaunchSlurmCairnDag {
        witness: kiln_fleet_core::action_witnesses::VerifiedSlurmCairnDagLaunch,
    },
    CancelSlurmJob {
        witness: kiln_fleet_core::action_witnesses::VerifiedSlurmCancel,
        external_ref: String,
        reason: String,
    },
    RegisterHcConnection {
        witness: kiln_fleet_core::action_witnesses::VerifiedHcConnectionRegister,
        request: kiln_fleet_core::wire_types::HcConnectionRegisterRequest,
    },
    RemoveHcConnection {
        witness: kiln_fleet_core::action_witnesses::VerifiedHcConnectionRemove,
        request: kiln_fleet_core::wire_types::HcConnectionRemoveRequest,
        label: String,
    },
    AnswerDecision {
        witness: crate::core::upgrade::VerifiedDecisionAnswer,
    },
}
