//! Pure functional core for `kiln-cockpit-gui`.
//!
//! Zero I/O, zero `iced` coupling. Delegates snapshot parsing, filter predicates,
//! freshness constants, and Rex OSC 7501 parsing to `kiln-ui-core` while owning
//! desktop-specific 60 FPS gauge interpolation and offline Egglog verification.

use std::collections::{BTreeMap, BTreeSet};

pub use kiln_fleet_core::action_witnesses::{
    ActionBlock, CairnDependInput, CairnPromoteInput, CallerAuthContext, LivePolicyReloadMode,
    MergeTrainEnqueueInput, PaneControlHolder, PaneInputKind, SlurmCairnDagInput, SlurmReadiness,
    SlurmSubmitInput, VerifiedAttemptInterrupt, VerifiedAttemptPrompt, VerifiedCairnArchive,
    VerifiedCairnArtifactUpdate, VerifiedCairnCreate, VerifiedCairnDepend, VerifiedCairnPromote,
    VerifiedCairnValidate, VerifiedClaimRelease, VerifiedClaimRenew, VerifiedComputeScaleApply,
    VerifiedDispatchToggle, VerifiedFinalizerForceClear, VerifiedHcConnectionRegister,
    VerifiedHcConnectionRemove, VerifiedLivePolicyReload, VerifiedMachineDrain,
    VerifiedMachinePause, VerifiedMachineResume, VerifiedMergeTrainDequeue,
    VerifiedMergeTrainEnqueue, VerifiedMergeTrainFlush, VerifiedMergeTrainPause,
    VerifiedMergeTrainReorder, VerifiedMergeTrainResume, VerifiedPaneControlAcquire,
    VerifiedPaneControlRelease, VerifiedPaneWindowInput, VerifiedPrApprovalDecision,
    VerifiedProjectEnroll, VerifiedProjectRemove, VerifiedProjectsSyncCairns,
    VerifiedRemediationApply, VerifiedSessionRenew, VerifiedSlurmCairnDagLaunch,
    VerifiedSlurmCairnDagPlan, VerifiedSlurmCancel, VerifiedSlurmSubmit, VerifiedTokenRevoke,
    VerifiedWorkAdmit, VerifiedWorkBudgetReset, VerifiedWorkCancel, VerifiedWorkPromoteFleet,
    VerifiedWorkReprioritize, prove_attempt_interrupt, prove_attempt_prompt, prove_cairn_archive,
    prove_cairn_artifact_update, prove_cairn_create, prove_cairn_depend, prove_cairn_promote,
    prove_cairn_validate, prove_claim_release, prove_claim_renew, prove_compute_scale_apply,
    prove_dispatch_toggle, prove_finalizer_force_clear, prove_hc_connection_register,
    prove_hc_connection_remove, prove_live_policy_reload, prove_machine_drain, prove_machine_pause,
    prove_machine_resume, prove_merge_train_dequeue, prove_merge_train_enqueue,
    prove_merge_train_flush, prove_merge_train_pause, prove_merge_train_reorder,
    prove_merge_train_resume, prove_pane_control_acquire, prove_pane_control_release,
    prove_pane_window_input, prove_pr_approval_decision, prove_project_enroll,
    prove_project_remove, prove_projects_sync_cairns, prove_remediation_apply, prove_session_renew,
    prove_slurm_cairn_dag_launch, prove_slurm_cairn_dag_plan, prove_slurm_cancel,
    prove_slurm_submit, prove_token_revoke, prove_work_admit, prove_work_budget_reset,
    prove_work_cancel, prove_work_promote_fleet, prove_work_reprioritize,
    slurm_job_state_is_terminal,
};
use kiln_fleet_core::autoscaler::ComputeProviderKind;
pub use kiln_fleet_core::cairn_dag::{CairnDagLaunchability, CairnLaunchCandidate};
use kiln_fleet_core::multi_user::DEFAULT_PANE_LEASE_MS;
use kiln_fleet_core::renewal::{LeaseUrgency, classify_lease_urgency, should_renew_pane_lease};
pub use kiln_fleet_core::tokens::{ApiTokenAction, TokenRole};
#[cfg(test)]
use kiln_fleet_core::wire_types::TenantId;
use kiln_fleet_core::wire_types::{
    AttemptBudget, AttemptLifecycleState, BulkWindowsResponse, CairnArchiveRequest,
    CairnArtifactKind, CairnArtifactRequest, CairnChangeDetailDto, CairnChangeId,
    CairnChangeSummaryDto, CairnCreateRequest, CairnDependAction, CairnDependRequest,
    CairnPromoteRequest, CairnStage, CairnValidateRequest, CairnValidationResultDto,
    CallerWhoamiDto, FairnessStatusDto, HC_CONNECTION_ALL_ID, HcConnectionId,
    HcConnectionProfileDto, HcConnectionRegisterRequest, HcConnectionRemoveRequest,
    HcConnectionScope, HcConnectionsListResponse, HexIdentity, MachineLabel,
    MergeTrainAllowlistRuleDto, MergeTrainConflictLocationDto, MergeTrainDequeueRequest,
    MergeTrainEventDto, MergeTrainFlushRequest, MergeTrainMetricsDto,
    MergeTrainNextBatchPreviewDto, MergeTrainPathMatchRuleDto, MergeTrainPauseRequest,
    MergeTrainPolicySummaryDto, MergeTrainQueuedEntryDto, MergeTrainResumeRequest,
    MergeTrainSkippedPrPreviewDto, MergeTrainStatusDto, PaneControlAcquireRequest,
    PaneControlReleaseRequest, PaneControlStateDto, PaneHandle, PresenceEntryDto,
    PresenceHeartbeatRequest, ProjectEnrollRequest, ProjectMode, ProjectRecordDto,
    ProjectRemoveRequest, ProjectSource, ProjectsSyncCairnsRequest, ProjectsSyncCairnsResponse,
    RenewSessionRequest, RenewSessionResponse, RepoSlug, SlurmCairnDagLaunchRequest,
    SlurmCairnDagLaunchResponse, SlurmCancelRequest, SlurmClusterStatusDto, SlurmJobSummaryDto,
    SlurmSubmitRequest, WindowSendKeysRequest, WindowSendTextRequest, WireHerdrPane,
    WorkAdmitRequest, WorkCancelRequest, WorkPriority, WorkPriorityRequest,
    WorkPromoteFleetRequest, WorkResetBudgetRequest,
};
use kiln_ui_core::fleet_snapshot;
use kiln_ui_core::terminal_protocol::{ProgramStatusStore, extract_osc7501_sequences};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use kiln_fleet_core::autoscaler::ComputeProviderKind as AutoscaleProviderKind;
pub use kiln_fleet_core::wire_types::HC_CONNECTION_ALL_ID as HC_ALL_CONNECTION_ID;
pub use kiln_ui_core::DEFAULT_NUDGE_TEMPLATE;
pub use kiln_ui_core::fleet_snapshot::{
    ClaimSnapshot as ClaimRow, FinalizerSnapshot as FinalizerRow, PaneSnapshot as PaneRow,
    WorkSnapshot as WorkRow,
};
pub use kiln_ui_core::identity::SignalTone;
/// Kiln's authoritative 30-second snapshot freshness window for state mutations.
pub use kiln_ui_core::safety::CONTROL_FRESHNESS_MS;

/// Lease extension duration used by Claim Renew actions (matches hardened 60m default).
pub const CLAIM_RENEW_MINUTES: u64 = 60;
/// Hardened whole-machine `<host> system` claim lease cap (30m).
pub const CLAIM_WHOLE_MACHINE_RENEW_MINUTES: u64 = 30;

/// Compute the valid per-scope renewal duration in minutes: whole-machine `<host> system`
/// (as well as `<host> .`, `<host> whole`, or bare `<host>`) claims are capped at 30m
/// (`CLAIM_WHOLE_MACHINE_RENEW_MINUTES`), whereas repository and narrow machine-path claims
/// use the 60m default (`CLAIM_RENEW_MINUTES`).
#[must_use]
pub fn claim_renew_minutes_for_scope(scope: &str) -> u64 {
    let mut parts = scope.split_whitespace();
    let is_whole_machine = match (parts.next(), parts.next(), parts.next()) {
        (Some(target), None, None) => !target.contains('/'),
        (Some(target), Some(sub), None) => {
            !target.contains('/')
                && (sub.eq_ignore_ascii_case("system")
                    || sub == "."
                    || sub.eq_ignore_ascii_case("whole"))
        }
        _ => false,
    };
    if is_whole_machine {
        CLAIM_WHOLE_MACHINE_RENEW_MINUTES
    } else {
        CLAIM_RENEW_MINUTES
    }
}
/// Remaining pane-control lease threshold (1 minute) below which the Rio pill turns amber.
pub const PANE_LEASE_WARNING_MS: u64 = 60_000;
/// Default CPU cores pre-filled in the inline Slurm batch submit form.
pub const DEFAULT_SLURM_CPUS: u32 = 4;
/// Default memory in MiB pre-filled in the inline Slurm batch submit form.
pub const DEFAULT_SLURM_MEM_MB: u64 = 8_192;
/// Default GPU count pre-filled in the inline Slurm batch submit form.
pub const DEFAULT_SLURM_GPUS: u32 = 0;
/// Default wall-clock time limit (minutes) pre-filled in the inline Slurm batch submit form.
pub const DEFAULT_SLURM_TIME_MIN: u32 = 60;
/// Default 8-hour CI green freshness window for merge-train entries (28,800,000 ms).
pub const DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS: u64 = 8 * 60 * 60 * 1_000;
/// Default 30-minute partial-batch auto-flush wait window (1,800,000 ms).
pub const DEFAULT_MERGE_TRAIN_BATCH_WAIT_MS: u64 = 30 * 60 * 1_000;
/// Default anti-starvation cap for conflict-aware FIFO skips.
pub const DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS: u32 = 3;
/// Default mechanical conflict regeneration iteration cap per batch.
pub const DEFAULT_MERGE_TRAIN_MAX_CONFLICT_ITERS: u32 = 3;
/// Remaining green-CI freshness below which an entry enters Warning tone (`< 2h`).
pub const MERGE_TRAIN_GREEN_WARN_MS: u64 = 2 * 60 * 60 * 1_000;
/// Remaining green-CI freshness below which an entry enters Danger tone (`< 30m`).
pub const MERGE_TRAIN_GREEN_DANGER_MS: u64 = 30 * 60 * 1_000;
/// Maximum permitted characters in a merge-train Tier-3 dequeue/eject reason.
pub const MAX_MERGE_TRAIN_REASON_LEN: usize = 240;
/// Minimum memory (MiB) accepted by the Slurm submit form validator.
pub const MIN_SLURM_MEM_MB: u64 = 128;
/// Maximum UTF-8 byte length for a Slurm partition identifier.
pub const MAX_SLURM_PARTITION_BYTES: usize = 64;
/// Maximum UTF-8 byte length for a Slurm job / correlation identifier path segment.
pub const MAX_SLURM_JOB_ID_BYTES: usize = 128;
/// Maximum UTF-8 byte length for a Slurm job cancellation reason.
pub const MAX_SLURM_CANCEL_REASON_BYTES: usize = 256;
/// Maximum number of command arguments in one `SlurmSubmitRequest`.
pub const MAX_SLURM_COMMAND_ARGS: usize = 64;
/// Maximum UTF-8 byte length of a single command argument in `SlurmSubmitRequest`.
pub const MAX_SLURM_ARG_BYTES: usize = 4_096;
/// Maximum UTF-8 byte length for a machine pause/drain reason.
pub const MAX_MACHINE_REASON_BYTES: usize = 256;
/// Maximum UTF-8 byte length for merge-train identifiers (`author`, `target_branch`, `actor`, `change_id`).
pub const MAX_MERGE_TRAIN_IDENT_BYTES: usize = 128;
/// Maximum UTF-8 byte length for a finalizer/token/approval path identifier.
pub const MAX_FINALIZER_OR_TOKEN_ID_BYTES: usize = 128;
/// Maximum workers permitted in any autoscaled compute pool.
pub const MAX_AUTOSCALE_POOL_WORKERS: u32 = 256;
/// Maximum ASCII byte length for a compute pool identifier.
pub const MAX_AUTOSCALE_POOL_ID_BYTES: usize = 128;
/// Default cancellation reason sent on `POST /v1/slurm/jobs/{id}/cancel`.
pub const DEFAULT_SLURM_CANCEL_REASON: &str = "cancelled via kiln-cockpit-gui";
/// Maximum UTF-8 byte length for a per-user `hc` connection display label.
pub const MAX_HC_CONNECTION_LABEL_BYTES: usize = 128;
/// Maximum UTF-8 byte length for a local per-user `HERDR_SOCKET` path.
pub const MAX_HC_SOCKET_PATH_BYTES: usize = 512;
/// Maximum UTF-8 byte length for a per-user `herdr_machine` alias.
pub const MAX_HC_HERDR_MACHINE_BYTES: usize = 64;
/// Maximum UTF-8 byte length for a session identifier in `POST /v1/claims/renew-session`.
pub const MAX_SESSION_ID_BYTES: usize = 128;
/// Hard upper bound on `max_slots` for any single machine live policy override.
pub const MAX_MACHINE_SLOT_CAP: u32 = 128;
/// Maximum UTF-8 byte length for an operator finalizer force-clear reason.
pub const MAX_FORCE_CLEAR_REASON_BYTES: usize = 256;
/// Default operator reason pre-filled for finalizer force-clear actions.
pub const DEFAULT_FORCE_CLEAR_REASON: &str = "operator verified cleanup via kiln-cockpit-gui";
/// Canonical wire keys accepted by `POST /v1/finalizers/{id}/force-clear`.
pub const VALID_FINALIZER_KEYS: [&str; 5] = [
    "worktree_pruned",
    "claim_released",
    "herdr_pane_closed",
    "guest_stopped",
    "artifact_flushed",
];
/// Maximum number of status conditions parsed per machine.
pub const MAX_CONDITIONS_PER_MACHINE: usize = 16;
/// Maximum number of watch events accepted in a single `/v1/watch` batch.
pub const MAX_WATCH_EVENTS_PER_BATCH: usize = 4_096;
/// Maximum characters displayed for abbreviated revisions in drift detail strings.
const SHORT_REV_CHARS: usize = 8;
/// Default compute pool identifier used by cockpit autoscaling actions.
pub const DEFAULT_AUTOSCALE_POOL_ID: &str = "nix-builders";
/// Default compute provisioner provider used by cockpit autoscaling actions.
pub const DEFAULT_AUTOSCALE_PROVIDER: &str = "micro_vm_pool";
/// Default minimum worker floor for cockpit compute autoscaling.
pub const DEFAULT_AUTOSCALE_MIN_WORKERS: u32 = 1;
/// Default maximum worker ceiling for cockpit compute autoscaling.
pub const DEFAULT_AUTOSCALE_MAX_WORKERS: u32 = 8;
/// Default target queued items per worker for cockpit compute autoscaling.
pub const DEFAULT_AUTOSCALE_TARGET_QUEUE_PER_WORKER: u32 = 2;
/// Default scale-up cooldown window in milliseconds.
pub const DEFAULT_AUTOSCALE_UP_COOLDOWN_MS: u64 = 30_000;
/// Default scale-down cooldown window in milliseconds.
pub const DEFAULT_AUTOSCALE_DOWN_COOLDOWN_MS: u64 = 60_000;
/// Default maximum workers added or removed in a single scaling step.
pub const DEFAULT_AUTOSCALE_MAX_STEP: u32 = 4;
/// Default estimated worker unit cost in US cents per hour.
pub const DEFAULT_AUTOSCALE_UNIT_COST_CENTS_HR: u64 = 100;
/// Default hourly budget ceiling in US cents.
pub const DEFAULT_AUTOSCALE_MAX_BUDGET_CENTS_HR: u64 = 2_000;
/// Default fallback pressure reading in permille when hosts have no CPU samples.
pub const DEFAULT_AUTOSCALE_PRESSURE_PERMILLE: u16 = 500;
/// Default local loopback `kiln-fleet` endpoint.
pub const DEFAULT_LOCAL_URL: &str = "http://127.0.0.1:8095";
/// Default tailnet/production Kiln Factory console endpoint.
pub const DEFAULT_REMOTE_URL: &str = "https://kiln.blr.dev";
/// Number of queued work items shown per page in View 3 by default.
pub const WORK_PAGE_SIZE: usize = 50;
/// Maximum number of top repository filter chips rendered in View 3.
pub const MAX_TOP_WORK_REPOS: usize = 6;
/// Default priority pre-filled in the View 3 `+ ADMIT WORK` form.
pub const DEFAULT_WORK_PRIORITY: u64 = 80;
/// Maximum priority accepted for `/v1/work/admit` and `/v1/work/{id}/priority`
/// (single source of truth with `kiln_fleet_core::wire_types::WorkPriority`).
pub const MAX_WORK_PRIORITY: u64 = WorkPriority::MAX as u64;
/// Default attempt budget pre-filled in the View 3 `+ ADMIT WORK` form.
pub const DEFAULT_WORK_BUDGET_ATTEMPTS: u32 = 3;
/// Maximum attempt budget accepted for `/v1/work/admit` and budget resets
/// (single source of truth with `kiln_fleet_core::wire_types::AttemptBudget`).
pub const MAX_WORK_BUDGET_ATTEMPTS: u32 = AttemptBudget::MAX;
/// Maximum permitted paths attached to a single admitted work item.
pub const MAX_WORK_PERMITTED_PATHS: usize = 32;
/// Maximum UTF-8 byte length for a work cancellation reason.
pub const MAX_WORK_CANCEL_REASON_BYTES: usize = 256;
/// Default cancellation reason sent on `POST /v1/work/{id}/cancel`.
pub const DEFAULT_WORK_CANCEL_REASON: &str = "cancelled via kiln-cockpit-gui";
/// Maximum UTF-8 byte length for `POST /v1/machines/{host}/windows/{pane}/send`.
pub const MAX_WINDOW_SEND_BYTES: usize = 4_096;
/// Maximum number of key tokens sent in one `POST /v1/machines/{host}/windows/{pane}/keys` call.
pub const MAX_WINDOW_KEYS: usize = 32;
/// Default priority pre-filled for Cairn promote-to-work-queue actions.
pub const DEFAULT_CAIRN_PROMOTE_PRIORITY: u8 = 80;
/// Default attempt budget pre-filled for Cairn promote-to-work-queue actions.
pub const DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS: u32 = 3;
/// Maximum character length for a Cairn kebab-case `change_id`
/// (single source of truth with `kiln_fleet_core::wire_types::CairnChangeId`).
pub const MAX_CAIRN_CHANGE_ID_CHARS: usize = CairnChangeId::MAX_BYTES;
/// Maximum UTF-8 byte length for a Cairn create problem/request description.
pub const MAX_CAIRN_REQUEST_BYTES: usize = 4_096;
/// Maximum UTF-8 byte length for a Cairn artifact markdown save (`proposal`, `design`, `tasks`).
pub const MAX_CAIRN_ARTIFACT_BYTES: usize = 262_144;
/// Maximum UTF-8 byte length for a Cairn archive reason.
pub const MAX_CAIRN_ARCHIVE_REASON_BYTES: usize = 256;
/// Default archive reason sent on `POST /v1/cairn/archive`.
pub const DEFAULT_CAIRN_ARCHIVE_REASON: &str = "archived via kiln-cockpit-gui";
/// Maximum character length for a dynamic project slug.
pub const MAX_PROJECT_SLUG_CHARS: usize = 64;
/// Maximum UTF-8 byte length for a dynamic project checkout path.
pub const MAX_PROJECT_CHECKOUT_BYTES: usize = 512;
/// Maximum number of top repository filter chips rendered in View 5 Cairn Lifecycle.
pub const MAX_TOP_CAIRN_REPOS: usize = 6;
/// Number of Cairn lifecycle cards shown per page in View 5 by default.
pub const CAIRN_PAGE_SIZE: usize = 25;
/// Number of enrolled projects shown by default in View 5 before expanding.
pub const PROJECTS_PREVIEW_LIMIT: usize = 4;
/// Maximum number of quick-pick root change chips shown in the Slurm Cairn DAG panel.
pub const MAX_SLURM_DAG_ROOT_CHIPS: usize = 10;
/// Supported coding-agent backends selectable in the View 5 Slurm Cairn DAG launcher.
pub const SLURM_CAIRN_DAG_AGENTS: [&str; 4] = ["omp", "claude", "codex", "agy"];
/// Default Slurm partitions selectable in the View 5 Slurm Cairn DAG launcher.
pub const SLURM_CAIRN_DAG_PARTITIONS: [&str; 2] = ["batch", "compute"];
/// Default coding-agent backend pre-selected in [`SlurmCairnDagForm`].
pub const DEFAULT_SLURM_CAIRN_DAG_AGENT: &str = "omp";
/// Default Slurm partition pre-selected in [`SlurmCairnDagForm`].
pub const DEFAULT_SLURM_CAIRN_DAG_PARTITION: &str = "batch";
/// Default CPU cores pre-filled in [`SlurmCairnDagForm`].
pub const DEFAULT_SLURM_CAIRN_DAG_CPUS: u32 = 4;
/// Hard upper bound on CPU cores requested per node in [`SlurmCairnDagForm`].
pub const MAX_SLURM_CAIRN_DAG_CPUS: u32 = 128;

const _: () = {
    assert!(DEFAULT_WORK_PRIORITY >= WorkPriority::MIN as u64);
    assert!(DEFAULT_WORK_PRIORITY <= WorkPriority::MAX as u64);
    assert!(DEFAULT_WORK_BUDGET_ATTEMPTS >= AttemptBudget::MIN);
    assert!(DEFAULT_WORK_BUDGET_ATTEMPTS <= AttemptBudget::MAX);
    assert!(DEFAULT_CAIRN_PROMOTE_PRIORITY >= WorkPriority::MIN);
    assert!(DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS >= AttemptBudget::MIN);
    assert!(DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS <= AttemptBudget::MAX);
    assert!(MAX_WORK_PRIORITY == WorkPriority::MAX as u64);
    assert!(MAX_WORK_BUDGET_ATTEMPTS == AttemptBudget::MAX);
    assert!(MAX_CAIRN_CHANGE_ID_CHARS == CairnChangeId::MAX_BYTES);
    assert!(CLAIM_RENEW_MINUTES == 60);
    assert!(PANE_LEASE_WARNING_MS == 60_000);
    assert!(PANE_LEASE_WARNING_MS < DEFAULT_PANE_LEASE_MS);
    assert!(DEFAULT_SLURM_CPUS >= 1);
    assert!(DEFAULT_SLURM_MEM_MB >= MIN_SLURM_MEM_MB);
    assert!(DEFAULT_SLURM_TIME_MIN >= 1);
    assert!(DEFAULT_SLURM_CAIRN_DAG_CPUS >= 1);
    assert!(DEFAULT_SLURM_CAIRN_DAG_CPUS <= MAX_SLURM_CAIRN_DAG_CPUS);
};

/// Active section / view inside the Kiln Steering Cockpit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CockpitTab {
    Machines,
    Claims,
    Work,
    MergeQueue,
    Panes,
    Cairn,
    Editor,
    Egglog,
}

impl CockpitTab {
    /// Canonical lowercase CLI/wire identifier for this section.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Machines => "machines",
            Self::Claims => "claims",
            Self::Work => "work",
            Self::MergeQueue => "merge_queue",
            Self::Panes => "panes",
            Self::Cairn => "cairn",
            Self::Editor => "editor",
            Self::Egglog => "egglog",
        }
    }

    /// Parse a CLI, env, or config module/view identifier into a [`CockpitTab`].
    pub fn parse(raw: &str) -> Result<Self, String> {
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "machines" => Ok(Self::Machines),
            "claims" => Ok(Self::Claims),
            "work" => Ok(Self::Work),
            "merge_queue" | "merge-queue" | "mergequeue" | "merge" => Ok(Self::MergeQueue),
            "panes" => Ok(Self::Panes),
            "cairn" => Ok(Self::Cairn),
            "editor" => Ok(Self::Editor),
            "egglog" => Ok(Self::Egglog),
            other => Err(format!(
                "unknown view '{other}' (expected machines, claims, work, merge_queue, panes, cairn, editor, or egglog)"
            )),
        }
    }

    /// Advance to the next section in tab order.
    #[cfg(test)]
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Machines => Self::Claims,
            Self::Claims => Self::Work,
            Self::Work => Self::MergeQueue,
            Self::MergeQueue => Self::Panes,
            Self::Panes => Self::Cairn,
            Self::Cairn => Self::Editor,
            Self::Editor => Self::Egglog,
            Self::Egglog => Self::Machines,
        }
    }
}

/// Static descriptor for a modular cockpit view.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CockpitModuleSpec {
    pub tab: CockpitTab,
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub kicker: &'static str,
    pub title: &'static str,
    pub default_enabled: bool,
}

/// Canonical ordered registry of all cockpit UI modules.
///
/// `Egglog` is opt-in (`default_enabled: false`) so the default cockpit loads
/// the 7 core Factory views (`Machines`, `Claims`, `Work`, `MergeQueue`, `Panes`, `Cairn`, `Editor`).
pub const COCKPIT_MODULES: [CockpitModuleSpec; 8] = [
    CockpitModuleSpec {
        tab: CockpitTab::Machines,
        id: "machines",
        label: "Machines",
        short_label: "MACHINES",
        kicker: "FLEET TELEMETRY · PRESSURE & OIDC",
        title: "Enrolled Machines",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Claims,
        id: "claims",
        label: "Claims",
        short_label: "CLAIMS",
        kicker: "COORDINATOR AUTHORITY · FENCES & API TOKENS",
        title: "Active Claims & Tokens",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Work,
        id: "work",
        label: "Work Queue",
        short_label: "WORK",
        kicker: "WORK QUEUE · PR GATES · FAIRNESS",
        title: "Work Queue & PR Gates",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::MergeQueue,
        id: "merge_queue",
        label: "Merge Queue",
        short_label: "MERGE",
        kicker: "SPECULATIVE MERGE TRAIN · DEV-ONLY",
        title: "Merge Queue",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Panes,
        id: "panes",
        label: "Live Panes",
        short_label: "PANES",
        kicker: "LIVE HERDR CORE (HC) · OSC 7501",
        title: "Active Attempts & Panes",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Cairn,
        id: "cairn",
        label: "Cairn & Projects",
        short_label: "CAIRN",
        kicker: "CAIRN LIFECYCLE · DYNAMIC PROJECTS",
        title: "Cairn & Projects",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Editor,
        id: "editor",
        label: "Visual Editor",
        short_label: "EDT",
        kicker: "CAIRN & LATTICE · RAT-NODEGRAPH",
        title: "Cairn & Lattice Visual Editor",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Egglog,
        id: "egglog",
        label: "Egglog Verifier",
        short_label: "EGGLOG",
        kicker: "FORMAL VERIFICATION · E-GRAPHS",
        title: "Egglog Proof Runner",
        default_enabled: false,
    },
];

/// Return the static [`CockpitModuleSpec`] for a [`CockpitTab`].
#[must_use]
pub const fn module_spec(tab: CockpitTab) -> &'static CockpitModuleSpec {
    let [
        machines,
        claims,
        work,
        merge_queue,
        panes,
        cairn,
        editor,
        egglog,
    ] = &COCKPIT_MODULES;
    match tab {
        CockpitTab::Machines => machines,
        CockpitTab::Claims => claims,
        CockpitTab::Work => work,
        CockpitTab::MergeQueue => merge_queue,
        CockpitTab::Panes => panes,
        CockpitTab::Cairn => cairn,
        CockpitTab::Editor => editor,
        CockpitTab::Egglog => egglog,
    }
}

/// Runtime-configurable set of enabled cockpit views.
///
/// Invariants:
/// - Always ordered according to [`COCKPIT_MODULES`].
/// - Always deduplicated.
/// - Guaranteed non-empty (refuses to disable the last remaining module).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CockpitModuleConfig {
    enabled: Vec<CockpitTab>,
}

impl Default for CockpitModuleConfig {
    fn default() -> Self {
        Self {
            enabled: COCKPIT_MODULES
                .iter()
                .filter(|spec| spec.default_enabled)
                .map(|spec| spec.tab)
                .collect(),
        }
    }
}

impl CockpitModuleConfig {
    fn canonicalize(tabs: &[CockpitTab]) -> Vec<CockpitTab> {
        COCKPIT_MODULES
            .iter()
            .map(|spec| spec.tab)
            .filter(|tab| tabs.contains(tab))
            .collect()
    }

    /// Whether `tab` is currently enabled.
    #[must_use]
    pub fn is_enabled(&self, tab: CockpitTab) -> bool {
        self.enabled.contains(&tab)
    }

    /// Enabled tabs in canonical navigation order.
    #[must_use]
    pub fn enabled_tabs(&self) -> &[CockpitTab] {
        &self.enabled
    }

    /// Enable `tab`, maintaining canonical order and deduplication.
    pub fn enable(&mut self, tab: CockpitTab) {
        if !self.is_enabled(tab) {
            self.enabled.push(tab);
            self.enabled = Self::canonicalize(&self.enabled);
        }
    }

    /// Disable `tab`. Refuses to disable the last remaining enabled module,
    /// returning `false` when refused or when `tab` was already disabled.
    pub fn disable(&mut self, tab: CockpitTab) -> bool {
        if !self.is_enabled(tab) || self.enabled.len() <= 1 {
            return false;
        }
        self.enabled.retain(|candidate| *candidate != tab);
        true
    }

    /// Toggle `tab` on or off. Returns `true` if the enabled module set changed,
    /// or `false` if disabling the last remaining enabled module was refused.
    pub fn toggle(&mut self, tab: CockpitTab) -> bool {
        if self.is_enabled(tab) {
            self.disable(tab)
        } else {
            self.enable(tab);
            true
        }
    }

    /// Return `current` if it is enabled, otherwise fall back to the first enabled tab.
    #[must_use]
    pub fn ensure_active_tab(&self, current: CockpitTab) -> CockpitTab {
        if self.is_enabled(current) {
            current
        } else {
            self.enabled
                .first()
                .copied()
                .unwrap_or(CockpitTab::Machines)
        }
    }

    /// Cycle to the next enabled tab in canonical order, skipping disabled modules.
    #[must_use]
    pub fn next_enabled(&self, current: CockpitTab) -> CockpitTab {
        if let Some(pos) = self.enabled.iter().position(|tab| *tab == current) {
            return self
                .enabled
                .get(pos + 1)
                .or_else(|| self.enabled.first())
                .copied()
                .unwrap_or(CockpitTab::Machines);
        }
        if let Some(cur_canonical) = COCKPIT_MODULES.iter().position(|spec| spec.tab == current) {
            for offset in 1..=COCKPIT_MODULES.len() {
                let idx = (cur_canonical + offset) % COCKPIT_MODULES.len();
                if let Some(spec) = COCKPIT_MODULES.get(idx)
                    && self.is_enabled(spec.tab)
                {
                    return spec.tab;
                }
            }
        }
        self.enabled
            .first()
            .copied()
            .unwrap_or(CockpitTab::Machines)
    }

    /// Map a 1-based hotkey (`1..=enabled.len()`) dynamically to the enabled tab.
    #[must_use]
    pub fn tab_for_hotkey(&self, one_based_index: usize) -> Option<CockpitTab> {
        let zero_based = one_based_index.checked_sub(1)?;
        self.enabled.get(zero_based).copied()
    }

    /// Parse a comma-separated module list (e.g. `"machines,panes,work"`).
    /// Rejects empty lists, empty entries, and unknown module identifiers.
    pub fn from_csv(spec: &str) -> Result<Self, String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("module list cannot be empty".to_owned());
        }
        let mut parsed = Vec::new();
        for part in trimmed.split(',') {
            let token = part.trim();
            if token.is_empty() {
                return Err(format!("empty module identifier in '{spec}'"));
            }
            parsed.push(CockpitTab::parse(token)?);
        }
        let canonical = Self::canonicalize(&parsed);
        if canonical.is_empty() {
            return Err("module list must enable at least one module".to_owned());
        }
        Ok(Self { enabled: canonical })
    }

    /// Apply explicit enable and disable overrides while preserving the non-empty invariant.
    pub fn apply_overrides(&mut self, enable: &[CockpitTab], disable: &[CockpitTab]) {
        for &tab in enable {
            self.enable(tab);
        }
        for &tab in disable {
            let _ = self.disable(tab);
        }
    }

    /// Parse a persisted JSON module configuration, normalizing order and rejecting empty sets.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self =
            serde_json::from_str(raw).map_err(|err| format!("invalid modules.json: {err}"))?;
        let canonical = Self::canonicalize(&parsed.enabled);
        if canonical.is_empty() {
            return Err("modules.json must enable at least one module".to_owned());
        }
        Ok(Self { enabled: canonical })
    }

    /// Serialize this module configuration as pretty-printed JSON for persistence.
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|err| format!("failed to serialize modules.json: {err}"))
    }
}

/// Parsed command-line launch arguments for `kiln-cockpit-gui`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LaunchArgs {
    pub url_override: Option<String>,
    pub once: bool,
    pub show_help: bool,
    pub initial_view: Option<CockpitTab>,
    pub modules_override: Option<CockpitModuleConfig>,
    pub enable_modules: Vec<CockpitTab>,
    pub disable_modules: Vec<CockpitTab>,
}

/// Pure CLI argument parser for `kiln-cockpit-gui`.
pub fn parse_cli_args<I, S>(args: I) -> Result<LaunchArgs, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out = LaunchArgs::default();
    let mut iter = args.into_iter().map(|s| s.as_ref().to_owned());
    while let Some(arg) = iter.next() {
        if let Some(val) = arg.strip_prefix("--url=") {
            let trimmed = val.trim().trim_end_matches('/');
            if trimmed.is_empty() {
                return Err("--url requires a non-empty URL".to_owned());
            }
            out.url_override = Some(trimmed.to_owned());
            continue;
        }
        if let Some(val) = arg.strip_prefix("--view=") {
            out.initial_view = Some(CockpitTab::parse(val)?);
            continue;
        }
        if let Some(val) = arg.strip_prefix("--modules=") {
            out.modules_override = Some(CockpitModuleConfig::from_csv(val)?);
            continue;
        }
        if let Some(val) = arg.strip_prefix("--enable-module=") {
            out.enable_modules.push(CockpitTab::parse(val)?);
            continue;
        }
        if let Some(val) = arg.strip_prefix("--disable-module=") {
            out.disable_modules.push(CockpitTab::parse(val)?);
            continue;
        }
        match arg.as_str() {
            "--once" => out.once = true,
            "--help" | "-h" => out.show_help = true,
            "--url" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--url requires a URL argument".to_owned())?;
                let trimmed = raw.trim().trim_end_matches('/');
                if trimmed.is_empty() {
                    return Err("--url requires a non-empty URL".to_owned());
                }
                out.url_override = Some(trimmed.to_owned());
            }
            "--view" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--view requires a module name".to_owned())?;
                out.initial_view = Some(CockpitTab::parse(&raw)?);
            }
            "--modules" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--modules requires a comma-separated module list".to_owned())?;
                out.modules_override = Some(CockpitModuleConfig::from_csv(&raw)?);
            }
            "--enable-module" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--enable-module requires a module name".to_owned())?;
                out.enable_modules.push(CockpitTab::parse(&raw)?);
            }
            "--disable-module" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--disable-module requires a module name".to_owned())?;
                out.disable_modules.push(CockpitTab::parse(&raw)?);
            }
            other => {
                return Err(format!("unknown argument '{other}' (run with --help)"));
            }
        }
    }
    Ok(out)
}

/// Resolve the startup [`CockpitModuleConfig`] and initial active [`CockpitTab`]
/// from persisted user config, `KILN_COCKPIT_MODULES`, and CLI flags.
///
/// Explicit `--view <tab>` automatically enables `<tab>` (so `--view egglog`
/// works seamlessly even though Egglog is disabled by default).
pub fn resolve_launch_modules(
    persisted: Option<CockpitModuleConfig>,
    env_modules: Option<&str>,
    cli: &LaunchArgs,
) -> Result<(CockpitModuleConfig, CockpitTab), String> {
    let mut modules = persisted.unwrap_or_default();
    if let Some(raw_env) = env_modules
        && !raw_env.trim().is_empty()
    {
        modules = CockpitModuleConfig::from_csv(raw_env)?;
    }
    if let Some(ref override_cfg) = cli.modules_override {
        modules = override_cfg.clone();
    }
    modules.apply_overrides(&cli.enable_modules, &cli.disable_modules);

    let initial_tab = if let Some(view) = cli.initial_view {
        modules.enable(view);
        modules.ensure_active_tab(view)
    } else {
        modules.ensure_active_tab(CockpitTab::Machines)
    };
    Ok((modules, initial_tab))
}

/// Compute the persistent `modules.json` path from `XDG_CONFIG_HOME` or `HOME`.
#[must_use]
pub fn resolve_module_config_path(
    xdg_config_home: Option<&str>,
    home: Option<&str>,
) -> Option<std::path::PathBuf> {
    if let Some(xdg) = xdg_config_home.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(
            std::path::PathBuf::from(xdg)
                .join("kiln-cockpit")
                .join("modules.json"),
        );
    }
    home.map(str::trim).filter(|s| !s.is_empty()).map(|h| {
        std::path::PathBuf::from(h)
            .join(".config")
            .join("kiln-cockpit")
            .join("modules.json")
    })
}

/// Sample Egglog workflow-equivalence request pre-loaded into the Verifier tab.
pub const SAMPLE_EGGLOG_WORKFLOW: &str = r#"{
  "mode": "workflow_equivalence",
  "old": {
    "nodes": {
      "gate": { "kind": "test", "depends_on": ["fmt", "lint"] }
    }
  },
  "new": {
    "nodes": {
      "gate": { "depends_on": ["lint", "fmt", "fmt"], "kind": "test" }
    }
  }
}"#;

/// Sample Egglog 4-version `(O, A, B, M)` semantic-merge request.
pub const SAMPLE_EGGLOG_MERGE: &str = r#"{
  "mode": "semantic_merge",
  "base": { "a": 1, "b": 2 },
  "variant_a": { "a": 10, "b": 2 },
  "variant_b": { "a": 1, "b": 20 },
  "candidate": { "a": 10, "b": 20 }
}"#;

/// Return the display label for a [`CockpitTab`].
#[must_use]
pub fn tab_label(tab: CockpitTab) -> &'static str {
    module_spec(tab).label
}

/// One typed Kubernetes-style machine condition parsed from `/status/conditions`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct MachineConditionSummary {
    pub kind: String,
    pub status: String,
    #[serde(default)]
    pub observed_generation: Option<u64>,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct MachineRow {
    pub name: String,
    pub health: String,
    pub draining: bool,
    pub cpu_pct: Option<u64>,
    pub mem_pct: Option<u64>,
    pub gpu_pct: Option<u64>,
    pub overloaded: bool,
    pub free_slots: u64,
    pub cap_slots: u64,
    pub drift_state: Option<String>,
    #[serde(default)]
    pub drift_detail: Option<String>,
    #[serde(default)]
    pub conditions: Vec<MachineConditionSummary>,
    pub pause_reason: Option<String>,
    pub taint_count: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct AttemptRow {
    pub attempt_id: String,
    pub repository: String,
    pub phase: String,
    #[serde(default)]
    pub state: String,
    pub machine: String,
    pub agent_name: String,
    pub kind: String,
    pub fence: u64,
    #[serde(default)]
    pub pane_id: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
}

/// Herdr pane scrollback viewport metrics returned by `GET /v1/machines/{host}/windows`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct HerdrScrollMetrics {
    pub offset_from_bottom: u64,
    pub max_offset_from_bottom: u64,
    pub viewport_rows: u64,
}

/// Rich additive Herdr pane metadata parsed from `GET /v1/machines/{host}/windows`
/// alongside the base `kiln_ui_core::PaneSnapshot` (`PaneRow`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct HerdrPaneMeta {
    pub machine: String,
    pub pane_id: String,
    pub workspace_id: String,
    pub tab_id: String,
    pub agent_status: Option<String>,
    pub agent: Option<String>,
    pub name: Option<String>,
    pub pane_label: Option<String>,
    pub cwd: Option<String>,
    pub foreground_cwd: Option<String>,
    pub focused: bool,
    pub seen: bool,
    pub terminal_title: Option<String>,
    pub terminal_title_stripped: Option<String>,
    pub scroll: Option<HerdrScrollMetrics>,
    pub revision: Option<u64>,
    pub terminal_id: Option<String>,
}

/// Canonical lookup key for [`HerdrPaneMeta`] in [`CockpitSnapshot::pane_meta`].
#[must_use]
pub fn pane_meta_key(machine: &str, pane_id: &str) -> String {
    format!("{machine}\0{pane_id}")
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReconcilePlanSummary {
    pub dry_run: bool,
    pub drift_action_count: usize,
    pub halted: bool,
    pub halt_reason: Option<String>,
    pub finalizer_action_count: usize,
    pub terminating_attempts: usize,
    pub stuck_attempts: usize,
    pub in_sync_count: usize,
    pub drifted_count: usize,
    pub degraded_count: usize,
}

/// Redacted API token metadata view (never stores plaintext secrets or digests).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ApiTokenView {
    pub token_id: String,
    pub label: String,
    pub owner: String,
    pub role: String,
    #[serde(default)]
    pub allowed_repos: Vec<String>,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub expires_ms: u64,
    #[serde(default)]
    pub revoked_at_ms: Option<u64>,
}

/// Candidate-bound contributor pull-request approval view.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct PrApprovalView {
    pub approval_id: String,
    pub repository: String,
    #[serde(default)]
    pub pull_request_number: u64,
    pub candidate_id: String,
    pub revision: String,
    pub author: String,
    pub status: String,
    #[serde(default)]
    pub decided_by: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Cumulative counters returned inside `GET /v1/merge-train/status`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainMetricsView {
    pub enqueued_total: u64,
    pub landed_total: u64,
    pub auto_dequeued_sync_total: u64,
    pub mechanical_autofix_total: u64,
    pub logic_kickback_total: u64,
    pub batch_ci_runs_total: u64,
    pub bisect_ejected_total: u64,
    pub interacting_pair_ejected_total: u64,
    pub target_drift_invalidations_total: u64,
    pub total_wait_ms: u64,
    pub conflict_iterations_total: u64,
    #[serde(default)]
    pub conflict_aware_reorders_total: u64,
}

/// One pull request inside the merge train (`GET /v1/merge-train/status`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainEntryView {
    pub position: usize,
    pub pr_number: u64,
    pub repository: String,
    pub target_branch: String,
    pub head_sha: String,
    pub change_id: Option<String>,
    pub author: String,
    pub reviewed: bool,
    pub status: String,
    pub last_green_ms: u64,
    pub enqueued_at_ms: u64,
    #[serde(default)]
    pub touched_paths: Vec<String>,
    #[serde(default)]
    pub fifo_skips: u32,
}

/// Active speculative batch in flight on the merge train.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainActiveBatchView {
    pub batch_id: String,
    pub repository: String,
    pub target_branch: String,
    pub base_sha: String,
    pub entries: Vec<MergeTrainEntryView>,
    pub planned_at_ms: u64,
    pub is_bisect_probe: bool,
    pub conflict_iterations: u32,
}

/// Structured binary-split / pair-probe bisection phase.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MergeTrainBisectPhaseView {
    ProbingLeft {
        left: Vec<MergeTrainEntryView>,
        right: Vec<MergeTrainEntryView>,
    },
    ProbingRight {
        right: Vec<MergeTrainEntryView>,
    },
    PairProbeFirst {
        first: MergeTrainEntryView,
        second: MergeTrainEntryView,
    },
    PairProbeSecond {
        first: MergeTrainEntryView,
        first_landed_sha: String,
        first_completed_at_ms: u64,
        first_conflict_iterations: u32,
        second: MergeTrainEntryView,
    },
    Unknown {
        label: String,
    },
}

/// Active binary-split bisection state parsed from `GET /v1/merge-train/status`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MergeTrainBisectView {
    pub root_batch_id: String,
    pub base_sha: String,
    pub phase: MergeTrainBisectPhaseView,
    #[serde(default)]
    pub deferred: Vec<MergeTrainEntryView>,
}

/// Path matcher for deterministic allowlisting of mechanically regenerable files.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(tag = "kind", content = "pattern", rename_all = "snake_case")]
pub enum MergeTrainPathMatchRuleView {
    Exact(String),
    GlobSuffix(String),
    Prefix(String),
}

impl MergeTrainPathMatchRuleView {
    /// Evaluate whether `path` matches this allowlist rule (mirrors `kiln-review-core`).
    #[must_use]
    pub fn matches_path(&self, path: &str) -> bool {
        match self {
            Self::Exact(exact) => path == exact,
            Self::GlobSuffix(pattern) => {
                let suffix = pattern.strip_prefix('*').unwrap_or(pattern);
                !suffix.is_empty() && path.ends_with(suffix)
            }
            Self::Prefix(prefix) => {
                if prefix.ends_with('/') {
                    path.starts_with(prefix)
                } else {
                    path == prefix
                        || (path.starts_with(prefix)
                            && path.as_bytes().get(prefix.len()) == Some(&b'/'))
                }
            }
        }
    }
}

/// One allowlisted mechanical regenerator rule.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct MergeTrainAllowlistRuleView {
    pub matcher: MergeTrainPathMatchRuleView,
    pub regenerator_id: String,
}

/// Read-only merge train policy summary parsed from `GET /v1/merge-train/status`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainPolicySummaryView {
    pub grouping_mode: String,
    pub max_batch_size: usize,
    pub batch_wait_ms: u64,
    pub green_window_ms: u64,
    pub max_conflict_iterations: u32,
    pub max_fifo_skips: u32,
    pub allowlist_rules_count: usize,
    pub allowlist_rules: Vec<MergeTrainAllowlistRuleView>,
}

/// One queued PR skipped during conflict-aware next-batch selection preview.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainSkippedPrPreviewView {
    pub pr_number: u64,
    pub overlapping_paths: Vec<String>,
    pub overlapping_prs: Vec<u64>,
    pub fifo_skips: u32,
    pub is_barrier: bool,
}

/// Pure preview of the next speculative batch selected from the queue.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainNextBatchPreviewView {
    pub planned_prs: Vec<u64>,
    pub skipped_prs: Vec<MergeTrainSkippedPrPreviewView>,
    pub barrier_pr: Option<u64>,
    pub wait_remaining_ms: u64,
    pub flush_ready: bool,
}

/// One conflicted file location reported inside a merge train lifecycle event.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct MergeTrainConflictLocationView {
    pub path: String,
    #[serde(default)]
    pub line: Option<u32>,
}

/// One structured merge train lifecycle event for the audit feed.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainEventView {
    pub schema_version: u16,
    pub kind: String,
    pub repository: String,
    pub target_branch: String,
    pub timestamp_ms: u64,
    pub batch_id: Option<String>,
    pub pr_numbers: Vec<u64>,
    pub landed_sha: Option<String>,
    pub base_sha: Option<String>,
    pub conflicts: Vec<MergeTrainConflictLocationView>,
    pub actor: Option<String>,
    pub details: Option<String>,
}

/// Filter chip selection on the Merge Queue page.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MergeQueueFilter {
    #[default]
    All,
    InFlight,
    Queued,
    Skipped,
    GreenUnder2h,
}

/// Visual state classification for one unified Merge Queue table row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MergeQueueRowKind {
    Testing,
    Bisecting,
    Deferred,
    Queued,
    Skipped,
    Barrier,
}

impl MergeQueueRowKind {
    /// Short square badge token rendered in the Merge Queue table.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Testing => "TEST",
            Self::Bisecting => "BISECT",
            Self::Deferred => "DEFER",
            Self::Queued => "QUEU",
            Self::Skipped => "SKIP",
            Self::Barrier => "BARR",
        }
    }

    /// Semantic signal tone for this row state.
    #[must_use]
    pub const fn tone(self) -> SignalTone {
        match self {
            Self::Testing => SignalTone::Info,
            Self::Bisecting | Self::Skipped => SignalTone::Warning,
            Self::Deferred | Self::Queued => SignalTone::Queued,
            Self::Barrier => SignalTone::Danger,
        }
    }

    /// True when the PR is part of an in-flight batch or active bisection/deferred tail.
    #[must_use]
    pub const fn is_in_flight(self) -> bool {
        matches!(self, Self::Testing | Self::Bisecting | Self::Deferred)
    }
}

/// One unified row projected from `active_batch`, `bisect` / `deferred`, and `queue`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MergeQueueUnifiedRow {
    pub kind: MergeQueueRowKind,
    pub position: Option<usize>,
    pub entry: MergeTrainEntryView,
    pub overlapping_paths: Vec<String>,
    pub overlapping_prs: Vec<u64>,
    pub is_barrier: bool,
    pub will_unwind_on_eject: bool,
    pub batch_id: Option<String>,
}

/// Computed 8-hour CI green freshness metrics for one merge-train PR.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GreenFreshnessView {
    pub age_ms: u64,
    pub window_ms: u64,
    pub remaining_ms: u64,
    pub used_pct: f32,
    pub bar_pct: f32,
    pub tone: SignalTone,
    pub expired: bool,
}

/// Classification of one touched path on a selected merge-train PR.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PathOverlapInfo {
    pub path: String,
    pub autofix_regenerator: Option<String>,
    pub overlapping_prs: Vec<u64>,
}

/// Editable form state for the inline `+ ENQUEUE PR` drawer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MergeTrainEnqueueForm {
    pub pr_number: String,
    pub repository: String,
    pub target_branch: String,
    pub head_sha: String,
    pub change_id: String,
    pub author: String,
    pub reviewed: bool,
    pub touched_paths: String,
}

impl Default for MergeTrainEnqueueForm {
    fn default() -> Self {
        Self {
            pr_number: String::new(),
            repository: String::new(),
            target_branch: "dev".to_owned(),
            head_sha: String::new(),
            change_id: String::new(),
            author: String::new(),
            reviewed: true,
            touched_paths: String::new(),
        }
    }
}

/// Read-only merge train status view parsed from `GET /v1/merge-train/status`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeTrainStatusView {
    pub schema_version: u16,
    pub repository: Option<String>,
    pub target_branch: String,
    pub target_base_sha: Option<String>,
    pub paused: bool,
    pub paused_by: Option<String>,
    pub paused_reason: Option<String>,
    pub paused_at_ms: Option<u64>,
    pub active_batch_id: Option<String>,
    pub active_batch_prs: Vec<u64>,
    pub active_batch_is_bisect: bool,
    pub active_batch: Option<MergeTrainActiveBatchView>,
    pub bisect_phase: Option<String>,
    pub bisect_root_batch_id: Option<String>,
    pub bisect: Option<MergeTrainBisectView>,
    pub queue: Vec<MergeTrainEntryView>,
    pub metrics: MergeTrainMetricsView,
    pub policy: Option<MergeTrainPolicySummaryView>,
    pub next_batch_preview: Option<MergeTrainNextBatchPreviewView>,
    pub recent_events: Vec<MergeTrainEventView>,
}

/// Public OIDC Workload Identity discovery + JWKS summary view.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorkloadIdentityView {
    pub issuer: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub key_count: usize,
    #[serde(default)]
    pub active_kid: Option<String>,
}

/// Dry-run self-healing CI remediation plan preview.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RemediationPreview {
    pub fingerprint: String,
    pub action: String,
    pub reason: String,
}

/// Live hot-reloaded fleet policy state returned by `POST /v1/config/reload`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct LivePolicyView {
    pub generation: u64,
    pub autonomous_reconcile: bool,
    pub auto_remediate: bool,
    #[serde(default)]
    pub machine_slot_overrides: BTreeMap<String, u32>,
}

/// Deterministic compute pool autoscaling decision (`POST /v1/compute/scale/{plan,apply}`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct AutoscaleDecisionView {
    pub pool_id: String,
    pub action: String,
    pub delta: u32,
    pub current_workers: u32,
    pub target_workers: u32,
    pub reason: String,
}

/// All selectable autoscaler compute providers in UI order (including Slurm).
pub const COMPUTE_SCALE_PROVIDERS: [ComputeProviderKind; 5] = [
    ComputeProviderKind::MicroVmPool,
    ComputeProviderKind::Slurm,
    ComputeProviderKind::CloudApi,
    ComputeProviderKind::BareMetalWake,
    ComputeProviderKind::DryRun,
];

/// Canonical wire identifier (`snake_case`) for a [`ComputeProviderKind`].
#[must_use]
pub const fn compute_provider_wire_str(kind: ComputeProviderKind) -> &'static str {
    match kind {
        ComputeProviderKind::MicroVmPool => "micro_vm_pool",
        ComputeProviderKind::CloudApi => "cloud_api",
        ComputeProviderKind::BareMetalWake => "bare_metal_wake",
        ComputeProviderKind::Slurm => "slurm",
        ComputeProviderKind::DryRun => "dry_run",
    }
}

/// Compact uppercase label rendered on Compute Scale provider selector chips.
#[must_use]
pub const fn compute_provider_label(kind: ComputeProviderKind) -> &'static str {
    match kind {
        ComputeProviderKind::MicroVmPool => "MICRO_VM",
        ComputeProviderKind::CloudApi => "CLOUD_API",
        ComputeProviderKind::BareMetalWake => "BARE_METAL",
        ComputeProviderKind::Slurm => "SLURM",
        ComputeProviderKind::DryRun => "DRY_RUN",
    }
}

/// Parse a wire provider name (`micro_vm_pool`, `slurm`, `cloud_api`, `bare_metal_wake`, `dry_run`).
pub fn parse_compute_provider_kind(raw: &str) -> Result<ComputeProviderKind, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "micro_vm_pool" => Ok(ComputeProviderKind::MicroVmPool),
        "cloud_api" => Ok(ComputeProviderKind::CloudApi),
        "bare_metal_wake" => Ok(ComputeProviderKind::BareMetalWake),
        "slurm" => Ok(ComputeProviderKind::Slurm),
        "dry_run" => Ok(ComputeProviderKind::DryRun),
        other => Err(format!(
            "unknown compute provider '{other}' (expected micro_vm_pool, slurm, cloud_api, bare_metal_wake, or dry_run)"
        )),
    }
}

/// Default autoscaler provider resolved from [`DEFAULT_AUTOSCALE_PROVIDER`].
#[must_use]
pub fn default_compute_scale_provider() -> ComputeProviderKind {
    parse_compute_provider_kind(DEFAULT_AUTOSCALE_PROVIDER)
        .unwrap_or(ComputeProviderKind::MicroVmPool)
}

/// Input parameters for building a `POST /v1/compute/scale/{plan,apply}` payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ComputeScaleInput<'a> {
    pub pool_id: &'a str,
    pub provider: &'a str,
    pub min_workers: u32,
    pub max_workers: u32,
    pub queue_depth: u32,
    pub active_workers: u32,
    pub idle_workers: u32,
    pub pressure_permille: u16,
}

/// Validate a compute autoscaling input against `kiln-fleet-core` bounds before
/// submitting `POST /v1/compute/scale/{plan,apply}`.
pub fn validate_compute_scale_input(input: &ComputeScaleInput<'_>) -> Result<(), String> {
    let pool = input.pool_id.trim();
    if pool.is_empty()
        || pool.len() > MAX_AUTOSCALE_POOL_ID_BYTES
        || pool.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(format!(
            "Compute pool ID must be 1..={MAX_AUTOSCALE_POOL_ID_BYTES} non-whitespace ASCII characters."
        ));
    }
    let _ = parse_compute_provider_kind(input.provider)?;
    if input.max_workers == 0 || input.max_workers > MAX_AUTOSCALE_POOL_WORKERS {
        return Err(format!(
            "Compute pool max_workers must be within 1..={MAX_AUTOSCALE_POOL_WORKERS}."
        ));
    }
    if input.min_workers > input.max_workers {
        return Err("Compute pool min_workers cannot exceed max_workers.".to_owned());
    }
    Ok(())
}

/// Build a validated JSON request body for `POST /v1/compute/scale/{plan,apply}`.
#[must_use]
pub fn build_compute_scale_payload(input: &ComputeScaleInput<'_>) -> Value {
    let clamped_min = input.min_workers.min(input.max_workers);
    let clamped_pressure = input.pressure_permille.min(1_000);
    serde_json::json!({
        "spec": {
            "pool_id": input.pool_id,
            "provider": input.provider,
            "min_workers": clamped_min,
            "max_workers": input.max_workers,
            "target_queue_per_worker": DEFAULT_AUTOSCALE_TARGET_QUEUE_PER_WORKER,
            "scale_up_cooldown_ms": DEFAULT_AUTOSCALE_UP_COOLDOWN_MS,
            "scale_down_cooldown_ms": DEFAULT_AUTOSCALE_DOWN_COOLDOWN_MS,
            "max_scale_step": DEFAULT_AUTOSCALE_MAX_STEP,
            "unit_cost_cents_per_hour": DEFAULT_AUTOSCALE_UNIT_COST_CENTS_HR,
            "max_hourly_budget_cents": DEFAULT_AUTOSCALE_MAX_BUDGET_CENTS_HR,
        },
        "observation": {
            "queue_depth": input.queue_depth,
            "active_workers": input.active_workers,
            "idle_workers": input.idle_workers,
            "pressure_permille": clamped_pressure,
        }
    })
}

/// Side-map metadata for a queued work item parsed from `/v1/work` or `/v1/snapshot`
/// (with fallback inference from `/v1/attempts` and `/v1/dispatch/status`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorkItemMeta {
    #[serde(default)]
    pub identity: String,
    #[serde(default)]
    pub work_id: String,
    #[serde(default)]
    pub requested_outcome: Option<String>,
    #[serde(default)]
    pub revision: Option<u64>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub exhausted: bool,
    #[serde(default)]
    pub attempt_count: u32,
    #[serde(default)]
    pub budget_attempts: Option<u32>,
    #[serde(default)]
    pub dispatch_target: String,
    #[serde(default)]
    pub deferral_reason: Option<String>,
    #[serde(default)]
    pub permitted_paths: Vec<String>,
    #[serde(default)]
    pub source_kind: String,
    #[serde(default)]
    pub blocked_reasons: Vec<String>,
    #[serde(default)]
    pub has_server_budget: bool,
    #[serde(default)]
    pub tenant: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
}

/// View 3 Work Queue status filter pill selection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkStatusFilter {
    #[default]
    All,
    FleetReady,
    Exhausted,
    Blocked,
    Lattice,
}

/// View 3 Work Queue sort ordering mode.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkSortMode {
    #[default]
    Priority,
    Repository,
    State,
}

impl WorkSortMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Priority => "SORT: PRIO",
            Self::Repository => "SORT: REPO",
            Self::State => "SORT: STATE",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Priority => Self::Repository,
            Self::Repository => Self::State,
            Self::State => Self::Priority,
        }
    }
}

/// Editable View 3 `+ ADMIT WORK` form state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkAdmitForm {
    pub repository: String,
    pub title: String,
    pub requested_outcome: String,
    pub permitted_paths: String,
    pub priority: String,
    pub interactive: bool,
    pub budget_attempts: String,
}

impl Default for WorkAdmitForm {
    fn default() -> Self {
        Self {
            repository: String::new(),
            title: String::new(),
            requested_outcome: String::new(),
            permitted_paths: String::new(),
            priority: DEFAULT_WORK_PRIORITY.to_string(),
            interactive: true,
            budget_attempts: DEFAULT_WORK_BUDGET_ATTEMPTS.to_string(),
        }
    }
}

/// Queue-level summary counters returned by `/v1/work` and `/v1/snapshot`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorkQueueSummary {
    #[serde(default)]
    pub ready_unclaimed: u32,
    #[serde(default)]
    pub total_ranked: u32,
    #[serde(default)]
    pub total_blocked: u32,
    #[serde(default)]
    pub truncated: bool,
}

/// Aggregated badge counts rendered in the View 3 Work Queue summary strip.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WorkQueueCounts {
    pub total: usize,
    pub fleet_ready: usize,
    pub lattice: usize,
    pub exhausted: usize,
    pub blocked: usize,
    pub truncated: bool,
}

/// Canonical lookup key for [`WorkItemMeta`] in [`CockpitSnapshot::work_meta`].
#[must_use]
pub fn work_meta_key(repository: &str, title: &str) -> String {
    format!("{repository}\0{title}")
}

/// Enrolled project record returned by `GET {prefix}/projects`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectRecordView {
    pub repository: String,
    pub project: String,
    pub checkout: Option<String>,
    pub mode: String,
    pub source: String,
    pub enabled: bool,
    pub cairn_detected: bool,
    pub added_at_ms: u64,
}

/// Summary row for one Cairn lifecycle change returned by `GET {prefix}/cairn/changes`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CairnChangeSummaryView {
    pub repository: String,
    pub change_id: String,
    pub stage: String,
    pub archived: bool,
    pub has_proposal: bool,
    pub has_design: bool,
    pub has_tasks: bool,
    pub task_done: u32,
    pub task_total: u32,
    pub depends_on: Vec<String>,
    pub summary: String,
    pub updated_ms: u64,
}

/// Single task checklist entry inside a Cairn change detail view.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CairnTaskItemView {
    pub index: usize,
    pub done: bool,
    pub text: String,
}

/// Full Cairn change artifacts and task checklist returned by `GET {prefix}/cairn/detail`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CairnChangeDetailView {
    pub repository: String,
    pub change_id: String,
    pub stage: String,
    pub archived: bool,
    pub proposal: String,
    pub design: String,
    pub tasks: String,
    pub proposal_blake3: Option<String>,
    pub design_blake3: Option<String>,
    pub tasks_blake3: Option<String>,
    pub task_items: Vec<CairnTaskItemView>,
    pub depends_on: Vec<String>,
    pub specs: Vec<String>,
}

impl CairnChangeDetailView {
    /// Return the BLAKE3 digest captured when this detail was loaded for `tab`.
    #[must_use]
    pub fn artifact_blake3(&self, tab: CairnArtifactTab) -> Option<String> {
        let digest = match tab {
            CairnArtifactTab::Proposal => self.proposal_blake3.as_deref(),
            CairnArtifactTab::Design => self.design_blake3.as_deref(),
            CairnArtifactTab::Tasks => self.tasks_blake3.as_deref(),
        };
        digest.map(ToOwned::to_owned)
    }
}

/// Gate validation result returned by `POST {prefix}/cairn/validate`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CairnValidationResultView {
    pub repository: String,
    pub change_id: String,
    pub passed: bool,
    pub stage: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub task_done: u32,
    pub task_total: u32,
}

/// View 5 stage filter pill selection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CairnStageFilter {
    #[default]
    All,
    Proposal,
    Design,
    Tasks,
    Ready,
    Archived,
}

/// Active artifact editor tab inside the View 5 Cairn Inspector.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CairnArtifactTab {
    #[default]
    Proposal,
    Design,
    Tasks,
}

impl CairnArtifactTab {
    /// Wire artifact identifier expected by `POST {prefix}/cairn/artifact`.
    #[must_use]
    pub const fn as_wire_str(self) -> &'static str {
        match self {
            Self::Proposal => "proposal",
            Self::Design => "design",
            Self::Tasks => "tasks",
        }
    }

    /// Uppercase markdown tab label rendered in the inspector header.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Proposal => "PROPOSAL.MD",
            Self::Design => "DESIGN.MD",
            Self::Tasks => "TASKS.MD",
        }
    }
}

/// Aggregated stage counts across listed Cairn changes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CairnStageCounts {
    pub total: usize,
    pub total_active: usize,
    pub proposal: usize,
    pub design: usize,
    pub tasks: usize,
    pub ready: usize,
    pub archived: usize,
}

/// Editable View 5 `+ ENROLL PROJECT` form state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectEnrollForm {
    pub repository: String,
    pub project: String,
    pub checkout: String,
    pub dispatchable: bool,
}

impl Default for ProjectEnrollForm {
    fn default() -> Self {
        Self {
            repository: String::new(),
            project: String::new(),
            checkout: String::new(),
            dispatchable: true,
        }
    }
}

/// Editable View 5 `+ NEW CAIRN CHANGE` form state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CairnCreateForm {
    pub repository: String,
    pub change_id: String,
    pub request: String,
    pub domain: String,
}

/// Editable View 5 Cairn promote-to-work-queue controls.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CairnPromoteForm {
    pub priority: String,
    pub interactive: bool,
    pub permitted_paths: String,
    pub budget_attempts: String,
}

impl Default for CairnPromoteForm {
    fn default() -> Self {
        Self {
            priority: DEFAULT_CAIRN_PROMOTE_PRIORITY.to_string(),
            interactive: true,
            permitted_paths: String::new(),
            budget_attempts: DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS.to_string(),
        }
    }
}

/// Side-map metadata for an active fleet claim parsed from `/v1/claims` or `/v1/snapshot`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ClaimItemMeta {
    #[serde(default)]
    pub expires_ms: Option<u64>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
}

/// Editable form state for the inline `SUBMIT BATCH JOB` Slurm panel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlurmSubmitForm {
    pub partition: String,
    pub cpus: String,
    pub mem_mb: String,
    pub gpus: String,
    pub time_min: String,
    pub command: String,
}

impl Default for SlurmSubmitForm {
    fn default() -> Self {
        Self {
            partition: String::new(),
            cpus: DEFAULT_SLURM_CPUS.to_string(),
            mem_mb: DEFAULT_SLURM_MEM_MB.to_string(),
            gpus: DEFAULT_SLURM_GPUS.to_string(),
            time_min: DEFAULT_SLURM_TIME_MIN.to_string(),
            command: String::new(),
        }
    }
}

/// Editable form state and last wave receipt for the View 5 `SLURM AGENT DAG` launcher.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlurmCairnDagForm {
    pub repository: String,
    pub root_change_id: Option<String>,
    pub agent_kind: String,
    pub partition: String,
    pub cpus: String,
    pub dry_run: bool,
    pub last_wave: Option<SlurmCairnDagLaunchResponse>,
}

impl Default for SlurmCairnDagForm {
    fn default() -> Self {
        Self {
            repository: String::new(),
            root_change_id: None,
            agent_kind: DEFAULT_SLURM_CAIRN_DAG_AGENT.to_owned(),
            partition: DEFAULT_SLURM_CAIRN_DAG_PARTITION.to_owned(),
            cpus: DEFAULT_SLURM_CAIRN_DAG_CPUS.to_string(),
            dry_run: false,
            last_wave: None,
        }
    }
}

/// Editable form state for the inline View 2 `+ CONNECT HC` per-user registration form.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HcConnectionRegisterForm {
    pub label: String,
    pub socket_path: String,
    pub herdr_machine: String,
    pub machine: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CockpitSnapshot {
    pub machines: Vec<MachineRow>,
    pub claims: Vec<ClaimRow>,
    #[serde(default)]
    pub claim_meta: BTreeMap<String, ClaimItemMeta>,
    pub work: Vec<WorkRow>,
    #[serde(default)]
    pub work_meta: BTreeMap<String, WorkItemMeta>,
    #[serde(default)]
    pub work_summary: WorkQueueSummary,
    pub attempts: Vec<AttemptRow>,
    pub panes: Vec<PaneRow>,
    #[serde(default)]
    pub pane_meta: BTreeMap<String, HerdrPaneMeta>,
    pub dispatch_state: String,
    pub error: Option<String>,
    pub observed_at_ms: u64,
    pub head_rv: u64,
    pub finalizers: Vec<FinalizerRow>,
    #[serde(default)]
    pub finalizer_pending_keys: BTreeMap<String, Vec<String>>,
    pub reconcile_plan: Option<ReconcilePlanSummary>,
    #[serde(default)]
    pub tokens: Vec<ApiTokenView>,
    #[serde(default)]
    pub approvals: Vec<PrApprovalView>,
    #[serde(default)]
    pub merge_train: Option<MergeTrainStatusView>,
    #[serde(default)]
    pub workload_identity: Option<WorkloadIdentityView>,
    #[serde(default)]
    pub projects: Vec<ProjectRecordView>,
    #[serde(default)]
    pub cairn_changes: Vec<CairnChangeSummaryView>,
    #[serde(default)]
    pub whoami: Option<CallerWhoamiDto>,
    #[serde(default)]
    pub fairness: Option<FairnessStatusDto>,
    #[serde(default)]
    pub presence: Vec<PresenceEntryDto>,
    #[serde(default)]
    pub slurm_status: Option<SlurmClusterStatusDto>,
    #[serde(default)]
    pub hc_connections: Vec<HcConnectionProfileDto>,
    #[serde(default)]
    pub hc_connections_rv: u64,
}

/// One typed watch delta frame parsed from `GET /v1/watch?since=<rv>`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WatchEventFrame {
    pub rv: u64,
    pub kind: String,
    pub resource: String,
    pub key: String,
    #[serde(default)]
    pub payload_json: Option<String>,
}

/// Parsed response from `GET /v1/watch?since=<rv>`, preserving `Bookmark` `rv`
/// cursors, incremental `payload_json` deltas, and `410 Gone` (`resync_required`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WatchPollBatch {
    pub head_rv: u64,
    pub bookmark_rv: u64,
    pub events: Vec<WatchEventFrame>,
    pub resync_required: bool,
}

/// Outcome of applying a [`WatchPollBatch`] incrementally to [`CockpitSnapshot`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeltaApplyOutcome {
    /// Every event (and any `Bookmark` cursor update) was applied in-place;
    /// callers advance `last_rv` to `cursor_rv` without re-fetching `/v1/snapshot`.
    Applied {
        cursor_rv: u64,
        deltas_applied: usize,
        bookmark_updated: bool,
    },
    /// Watch cursor expired (`410 Gone`), regressed, or an event requires a full
    /// `/v1/snapshot` reload. Snapshot state is left untouched.
    FullResyncRequired { reason: String },
}

/// Maximum active entries permitted in a merge train (`kiln_review_core::merge_train::MAX_TRAIN_ENTRIES`).
pub const MAX_MERGE_TRAIN_ENTRIES: usize = 128;
/// Maximum dynamic user `hc` connections (`kiln_fleet::config::MAX_USER_HC_CONNECTIONS`).
pub const MAX_USER_HC_CONNECTIONS: usize = 64;
/// Maximum byte length for remote Egglog proof payloads (64 KiB).
pub const MAX_EGGLOG_PAYLOAD_BYTES: usize = 64 * 1_024;

/// Sealed proof-carrying witness for a remote `/api/verify/egglog` proof request.
///
/// The inner `payload` is private and constructible only via
/// [`prove_egglog_remote_proof`], preventing View 08 or `client::verify_egglog`
/// from firing doomed POSTs against local `/v1` fleet endpoints or empty payloads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedEgglogRemoteProof {
    payload: String,
}

impl VerifiedEgglogRemoteProof {
    /// Borrow the verified Egglog JSON payload.
    #[must_use]
    pub fn payload(&self) -> &str {
        &self.payload
    }
}

/// Prove that a remote `/api/verify/egglog` proof request is supported and non-empty.
pub fn prove_egglog_remote_proof(
    base_url: &str,
    payload: &str,
    inflight: bool,
) -> Result<VerifiedEgglogRemoteProof, ActionBlock> {
    if api_prefix(base_url) == "/v1" {
        return Err(ActionBlock::EndpointUnsupported);
    }
    if inflight {
        return Err(ActionBlock::InvalidInput {
            field: "egglog",
            detail: "remote proof request already in flight".to_owned(),
        });
    }
    if payload.trim().is_empty() {
        return Err(ActionBlock::InvalidInput {
            field: "payload",
            detail: "Egglog payload must not be empty".to_owned(),
        });
    }
    if payload.len() > MAX_EGGLOG_PAYLOAD_BYTES {
        return Err(ActionBlock::InvalidInput {
            field: "payload",
            detail: format!("Egglog payload exceeds {MAX_EGGLOG_PAYLOAD_BYTES} bytes"),
        });
    }
    Ok(VerifiedEgglogRemoteProof {
        payload: payload.to_owned(),
    })
}

/// Returns `true` when the snapshot represents a live, reachable fleet connection.
#[must_use]
pub fn snapshot_is_connected(snapshot: &CockpitSnapshot) -> bool {
    snapshot.error.is_none()
        && !matches!(
            snapshot.dispatch_state.trim().to_ascii_lowercase().as_str(),
            "" | "connecting" | "unreachable"
        )
}

/// Returns `true` when a machine is degraded (via `drift_state` or active `Degraded` condition).
#[must_use]
pub fn machine_is_degraded(machine: &MachineRow) -> bool {
    machine
        .drift_state
        .as_deref()
        .is_some_and(|d| d.trim().eq_ignore_ascii_case("degraded"))
        || machine.conditions.iter().any(|c| {
            c.kind.trim().eq_ignore_ascii_case("degraded")
                && c.status.trim().eq_ignore_ascii_case("true")
        })
}

/// Collect currently unavailable (paused, draining, or non-available health) machine names.
#[must_use]
pub fn unavailable_machine_names(machines: &[MachineRow]) -> BTreeSet<String> {
    machines
        .iter()
        .filter(|m| {
            m.pause_reason.is_some()
                || m.draining
                || !m.health.trim().eq_ignore_ascii_case("available")
        })
        .map(|m| m.name.clone())
        .collect()
}

/// Derive a [`SlurmReadiness`] snapshot from optional coordinator `GET /v1/slurm/status`.
#[must_use]
pub fn slurm_readiness_from_status(
    status: Option<&SlurmClusterStatusDto>,
) -> Option<SlurmReadiness> {
    let s = status?;
    let allowed_partitions = if !s.allowed_partitions.is_empty() {
        s.allowed_partitions.clone()
    } else if !s.partitions.is_empty() {
        s.partitions
            .iter()
            .filter(|part| {
                let st = part.state.trim().to_ascii_lowercase();
                !st.contains("down") && !st.contains("inact")
            })
            .map(|part| part.name.clone())
            .collect()
    } else {
        Vec::new()
    };
    Some(SlurmReadiness {
        configured: s.configured,
        enabled: s.enabled,
        active_jobs: s.active_jobs,
        max_in_flight: s.max_in_flight,
        default_partition: s.default_partition.clone().unwrap_or_default(),
        allowed_partitions,
        max_cpus: 0,
        max_gpus: 0,
        max_memory_mb: 0,
        max_time_limit_minutes: 0,
    })
}

/// Project `CairnChangeSummaryView` rows into `kiln-fleet-core` [`CairnLaunchCandidate`]s.
#[must_use]
pub fn cairn_launch_candidates(
    changes: &[CairnChangeSummaryView],
) -> Vec<CairnLaunchCandidate<'_>> {
    changes
        .iter()
        .map(|c| CairnLaunchCandidate {
            repository: c.repository.as_str(),
            change_id: c.change_id.as_str(),
            archived: c.archived || c.stage.eq_ignore_ascii_case("archived"),
            task_done: c.task_done,
            task_total: c.task_total,
            depends_on: c.depends_on.as_slice(),
        })
        .collect()
}

/// Build the active (non-archived) dependency graph for `repository`.
#[must_use]
pub fn cairn_active_graph(
    changes: &[CairnChangeSummaryView],
    repository: &str,
) -> BTreeMap<String, Vec<String>> {
    let repo = repository.trim();
    let mut graph = BTreeMap::new();
    for c in changes {
        if !c.archived
            && !c.stage.eq_ignore_ascii_case("archived")
            && c.repository.trim().eq_ignore_ascii_case(repo)
        {
            graph.insert(c.change_id.clone(), c.depends_on.clone());
        }
    }
    graph
}

/// Returns `true` when an enrolled project for `repository` has a non-empty local checkout path.
#[must_use]
pub fn project_has_checkout(projects: &[ProjectRecordView], repository: &str) -> bool {
    let repo = repository.trim();
    projects.iter().any(|p| {
        p.repository.trim().eq_ignore_ascii_case(repo)
            && p.checkout.as_deref().is_some_and(|c| !c.trim().is_empty())
    })
}

/// Returns `true` when `repository` is enrolled, enabled, and in `dispatchable` mode.
#[must_use]
pub fn project_is_dispatchable(projects: &[ProjectRecordView], repository: &str) -> bool {
    let repo = repository.trim();
    projects.iter().any(|p| {
        p.repository.trim().eq_ignore_ascii_case(repo)
            && p.enabled
            && p.mode.trim().eq_ignore_ascii_case("dispatchable")
    })
}

/// Check structural Cairn promotion gates on a summary row (proposal, design, tasks,
/// non-empty task checklist, `ready` stage, no missing active deps, no cycles).
#[must_use]
pub fn cairn_structural_gates_pass(
    change: &CairnChangeSummaryView,
    all_changes: &[CairnChangeSummaryView],
) -> bool {
    if change.archived
        || change.stage.eq_ignore_ascii_case("archived")
        || !change.stage.eq_ignore_ascii_case("ready")
        || !change.has_proposal
        || !change.has_design
        || !change.has_tasks
        || change.task_total == 0
    {
        return false;
    }
    let graph = cairn_active_graph(all_changes, &change.repository);
    if change
        .depends_on
        .iter()
        .any(|dep| !graph.contains_key(dep.as_str()))
    {
        return false;
    }
    !matches!(
        evaluate_cairn_dag_launchability(all_changes, &change.repository, Some(&change.change_id),),
        CairnDagLaunchability::DependencyCycle
    )
}

/// Check structural Cairn promotion gates on a loaded inspector detail view.
#[must_use]
pub fn cairn_detail_structural_gates_pass(
    detail: &CairnChangeDetailView,
    validation: Option<&CairnValidationResultView>,
    all_changes: &[CairnChangeSummaryView],
) -> bool {
    if detail.archived || detail.stage.eq_ignore_ascii_case("archived") {
        return false;
    }
    if let Some(val) =
        validation.filter(|v| v.repository == detail.repository && v.change_id == detail.change_id)
        && !val.passed
    {
        return false;
    }
    if !detail.stage.eq_ignore_ascii_case("ready")
        || detail.proposal.trim().is_empty()
        || detail.design.trim().is_empty()
        || detail.tasks.trim().is_empty()
        || detail.task_items.is_empty()
    {
        return false;
    }
    let mut graph = cairn_active_graph(all_changes, &detail.repository);
    graph.insert(detail.change_id.clone(), detail.depends_on.clone());
    if detail
        .depends_on
        .iter()
        .any(|dep| !graph.contains_key(dep.as_str()))
    {
        return false;
    }
    !matches!(
        evaluate_cairn_dag_launchability(all_changes, &detail.repository, Some(&detail.change_id),),
        CairnDagLaunchability::DependencyCycle
    )
}

/// Resolve the effective lifecycle state string for an [`AttemptRow`], preferring
/// ended or `handoff_received` signals from either `state` or `phase`.
#[must_use]
pub fn attempt_effective_state(attempt: &AttemptRow) -> &str {
    let state = attempt.state.trim();
    let phase = attempt.phase.trim();
    let is_terminal = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "succeeded"
                | "failed"
                | "cancelled"
                | "canceled"
                | "ended"
                | "terminal"
                | "expired"
                | "abandoned"
        )
    };
    if is_terminal(state) {
        return state;
    }
    if is_terminal(phase) {
        return phase;
    }
    if state.eq_ignore_ascii_case("handoff_received") {
        return state;
    }
    if phase.eq_ignore_ascii_case("handoff_received") {
        return phase;
    }
    if !state.is_empty() { state } else { phase }
}

/// Map a canonical [`kiln_fleet_core::finalizers::FinalizerKey`] to its snake_case
/// HTTP wire key (`worktree_pruned`, `claim_released`, etc.).
#[must_use]
pub const fn finalizer_key_wire_str(
    key: kiln_fleet_core::finalizers::FinalizerKey,
) -> &'static str {
    use kiln_fleet_core::finalizers::FinalizerKey;
    match key {
        FinalizerKey::WorktreePruned => "worktree_pruned",
        FinalizerKey::ClaimReleased => "claim_released",
        FinalizerKey::HerdrPaneClosed => "herdr_pane_closed",
        FinalizerKey::GuestStopped => "guest_stopped",
        FinalizerKey::ArtifactFlushed => "artifact_flushed",
    }
}

/// Derive a safe `hc` connection ID slug from a user-provided label.
#[must_use]
pub fn derive_hc_connection_id_from_label(label: &str) -> String {
    let trimmed = label.trim();
    if trimmed.eq_ignore_ascii_case(HC_ALL_CONNECTION_ID) {
        return HC_ALL_CONNECTION_ID.to_owned();
    }
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.') {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch == '-' || ch.is_whitespace()) && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PendingMutation {
    DrainMachine {
        witness: VerifiedMachineDrain,
    },
    PauseMachine {
        witness: VerifiedMachinePause,
        reason: String,
    },
    ResumeMachine {
        witness: VerifiedMachineResume,
    },
    DispatchPause {
        witness: VerifiedDispatchToggle,
    },
    RenewClaim {
        witness: VerifiedClaimRenew,
        scope: String,
    },
    ReleaseClaim {
        witness: VerifiedClaimRelease,
        scope: String,
    },
    ForceClearFinalizer {
        witness: VerifiedFinalizerForceClear,
    },
    PromptAttempt {
        witness: VerifiedAttemptPrompt,
        agent_name: String,
    },
    InterruptAttempt {
        witness: VerifiedAttemptInterrupt,
        agent_name: String,
    },
    RevokeToken {
        witness: VerifiedTokenRevoke,
    },
    DecidePrApproval {
        witness: VerifiedPrApprovalDecision,
    },
    ReloadConfig {
        witness: VerifiedLivePolicyReload,
        machine_slot: Option<(String, u32)>,
        autonomous_reconcile: Option<bool>,
        auto_remediate: Option<bool>,
        reload_from_disk: bool,
    },
    ApplyRemediation {
        witness: VerifiedRemediationApply,
        repository: String,
        branch: String,
        revision: String,
        candidate_id: String,
        gate_name: String,
        error_summary: String,
    },
    ApplyComputeScale {
        witness: VerifiedComputeScaleApply,
        min_workers: u32,
        max_workers: u32,
        queue_depth: u32,
        active_workers: u32,
        idle_workers: u32,
        pressure_permille: u16,
    },
    MergeTrainPause {
        witness: VerifiedMergeTrainPause,
        reason: Option<String>,
    },
    MergeTrainResume {
        witness: VerifiedMergeTrainResume,
    },
    MergeTrainDequeue {
        witness: VerifiedMergeTrainDequeue,
        reason: String,
        cancels_in_flight: bool,
        active_batch_id: Option<String>,
    },
    MergeTrainFlush {
        witness: VerifiedMergeTrainFlush,
        actor: Option<String>,
    },
    MergeTrainReorder {
        witness: VerifiedMergeTrainReorder,
    },
    MergeTrainEnqueue {
        witness: VerifiedMergeTrainEnqueue,
        change_id: Option<String>,
        author: String,
        last_green_ms: Option<u64>,
        touched_paths: Vec<String>,
    },
    AdmitWork {
        witness: VerifiedWorkAdmit,
        requested_outcome: String,
        permitted_paths: Vec<String>,
        interactive: bool,
    },
    ReprioritizeWork {
        witness: VerifiedWorkReprioritize,
        title: String,
        expected_rv: Option<u64>,
    },
    ResetWorkBudget {
        witness: VerifiedWorkBudgetReset,
        title: String,
        add_attempts: u32,
    },
    PromoteWorkFleet {
        witness: VerifiedWorkPromoteFleet,
        title: String,
        interactive: bool,
    },
    CancelWork {
        witness: VerifiedWorkCancel,
        title: String,
        reason: String,
    },
    SendWindowText {
        witness: VerifiedPaneWindowInput,
    },
    SendWindowKeys {
        witness: VerifiedPaneWindowInput,
        keys: Vec<String>,
    },
    InterruptWindow {
        witness: VerifiedPaneWindowInput,
    },
    EnrollProject {
        witness: VerifiedProjectEnroll,
        mode: String,
        expected_rv: Option<u64>,
    },
    RemoveProject {
        witness: VerifiedProjectRemove,
        cancel_queued_work: bool,
        expected_rv: Option<u64>,
    },
    CairnCreate {
        witness: VerifiedCairnCreate,
        request: String,
        domain: Option<String>,
    },
    CairnUpdateArtifact {
        witness: VerifiedCairnArtifactUpdate,
        expected_blake3: Option<String>,
    },
    CairnValidate {
        witness: VerifiedCairnValidate,
    },
    CairnDepend {
        witness: VerifiedCairnDepend,
    },
    CairnPromote {
        witness: VerifiedCairnPromote,
        interactive: bool,
        permitted_paths: Vec<String>,
    },
    CairnArchive {
        witness: VerifiedCairnArchive,
        reason: Option<String>,
    },
    RenewSession {
        witness: VerifiedSessionRenew,
        tool: Option<String>,
        lease_minutes: Option<u64>,
    },
    SubmitSlurmJob {
        witness: VerifiedSlurmSubmit,
        expected_rv: Option<u64>,
    },
    LaunchSlurmCairnDag {
        witness: VerifiedSlurmCairnDagLaunch,
    },
    CancelSlurmJob {
        witness: VerifiedSlurmCancel,
        external_ref: String,
        reason: String,
    },
    RegisterHcConnection {
        witness: VerifiedHcConnectionRegister,
        request: HcConnectionRegisterRequest,
    },
    RemoveHcConnection {
        witness: VerifiedHcConnectionRemove,
        request: HcConnectionRemoveRequest,
        label: String,
    },
}

impl PendingMutation {
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::DrainMachine { witness } => {
                let p = witness.as_inner();
                if p.draining {
                    format!("DRAIN host '{}' (stops new dispatches to it)?", p.machine)
                } else {
                    format!("UNDRAIN host '{}' (re-admits dispatches)?", p.machine)
                }
            }
            Self::PauseMachine { witness, .. } => {
                let machine = &witness.as_inner().machine;
                format!("PAUSE host '{machine}' (blocks new scheduling; checks FDB quorum)?")
            }
            Self::ResumeMachine { witness } => {
                let machine = &witness.as_inner().machine;
                format!("RESUME host '{machine}' (re-admits scheduling if not degraded)?")
            }
            Self::DispatchPause { witness } => {
                if witness.as_inner().pause {
                    "PAUSE global fleet dispatch?".to_owned()
                } else {
                    "RESUME global fleet dispatch?".to_owned()
                }
            }
            Self::RenewClaim { witness, scope } => {
                let mins = claim_renew_minutes_for_scope(scope);
                format!(
                    "RENEW claim '{scope}' (fence {}) by +{mins}m?",
                    witness.as_inner().fence
                )
            }
            Self::ReleaseClaim { witness, scope } => {
                format!(
                    "RELEASE claim '{scope}' (fence {}) immediately?",
                    witness.as_inner().fence
                )
            }
            Self::ForceClearFinalizer { witness } => {
                let p = witness.as_inner();
                format!(
                    "FORCE-CLEAR finalizer '{}' on attempt '{}' (reason: \"{}\")?",
                    finalizer_key_wire_str(p.key),
                    p.attempt_id,
                    p.reason
                )
            }
            Self::PromptAttempt {
                witness,
                agent_name,
            } => {
                let preview: String = witness.as_inner().text.chars().take(60).collect();
                format!("SEND PROMPT to '{agent_name}': \"{preview}\"?")
            }
            Self::InterruptAttempt { agent_name, .. } => {
                format!("INTERRUPT active agent '{agent_name}' (sends Ctrl-C)?")
            }
            Self::RevokeToken { witness } => {
                format!(
                    "REVOKE API token '{}' permanently?",
                    witness.as_inner().token_id
                )
            }
            Self::DecidePrApproval { witness } => {
                let p = witness.as_inner();
                if p.approve {
                    format!(
                        "APPROVE PR gate '{}' (candidate '{}')?",
                        p.approval_id, p.candidate_id
                    )
                } else {
                    format!(
                        "REJECT PR gate '{}' (candidate '{}')?",
                        p.approval_id, p.candidate_id
                    )
                }
            }
            Self::ReloadConfig {
                machine_slot,
                autonomous_reconcile,
                auto_remediate,
                reload_from_disk,
                ..
            } => {
                let mut parts = Vec::new();
                if *reload_from_disk {
                    parts.push("reload from disk".to_owned());
                }
                if let Some((machine, max_slots)) = machine_slot {
                    parts.push(format!("machine '{machine}' max_slots={max_slots}"));
                }
                if let Some(enabled) = autonomous_reconcile {
                    parts.push(format!("autonomous_reconcile={enabled}"));
                }
                if let Some(enabled) = auto_remediate {
                    parts.push(format!("auto_remediate={enabled}"));
                }
                if parts.is_empty() {
                    "RELOAD live fleet config (no-op patch)?".to_owned()
                } else {
                    format!("RELOAD live fleet config ({})?", parts.join(", "))
                }
            }
            Self::ApplyRemediation {
                repository,
                branch,
                revision,
                candidate_id,
                gate_name,
                error_summary,
                ..
            } => {
                let rev_short: String = revision.chars().take(12).collect();
                let err_preview: String = error_summary.chars().take(48).collect();
                format!(
                    "APPLY REMEDIATION for '{repository}'@{branch} ({rev_short}, candidate '{candidate_id}', gate '{gate_name}'): \"{err_preview}\"?"
                )
            }
            Self::ApplyComputeScale {
                witness,
                min_workers,
                max_workers,
                queue_depth,
                active_workers,
                idle_workers,
                pressure_permille,
            } => {
                let p = witness.as_inner();
                let provider = compute_provider_wire_str(p.provider);
                format!(
                    "APPLY COMPUTE SCALE on pool '{}' ({provider}, bounds {min_workers}..={max_workers}, queue={queue_depth}, active={active_workers}, idle={idle_workers}, pressure={}% )?",
                    p.pool_id,
                    (*pressure_permille).min(1_000) / 10,
                )
                .replace("% )", "%)")
            }
            Self::MergeTrainPause { reason, .. } => {
                match reason.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(r) => format!(
                        "PAUSE merge train (reason: \"{r}\"; stops launching new merge batches)?"
                    ),
                    None => "PAUSE merge train (stops launching new merge batches)?".to_owned(),
                }
            }
            Self::MergeTrainResume { .. } => {
                "RESUME merge train (re-enables automatic merge batches)?".to_owned()
            }
            Self::MergeTrainDequeue {
                witness,
                reason,
                cancels_in_flight,
                active_batch_id,
            } => {
                let pr_number = witness.as_inner().pr_number;
                if *cancels_in_flight {
                    let batch_note = active_batch_id
                        .as_deref()
                        .map(|id| format!(" {}", abbreviate_id(id, 12)))
                        .unwrap_or_default();
                    format!(
                        "EJECT IN-FLIGHT PR #{pr_number} (CANCELS active batch{batch_note} CI & unwinds train! reason: \"{reason}\")?"
                    )
                } else {
                    format!("DEQUEUE PR #{pr_number} from merge train (reason: \"{reason}\")?")
                }
            }
            Self::MergeTrainFlush { .. } => {
                "FLUSH merge train now (force-plan next speculative batch without waiting for partial-batch timer)?".to_owned()
            }
            Self::MergeTrainReorder { witness } => {
                let p = witness.as_inner();
                format!(
                    "REORDER PR #{} to merge queue position #{}?",
                    p.pr_number, p.new_position
                )
            }
            Self::MergeTrainEnqueue { witness, .. } => {
                let p = witness.as_inner();
                let short_sha: String = p.head_sha.chars().take(8).collect();
                format!(
                    "ENQUEUE PR #{} ({} -> {} @ {short_sha}) onto merge train?",
                    p.pr_number, p.repository, p.target_branch
                )
            }
            Self::AdmitWork {
                witness,
                interactive,
                ..
            } => {
                let p = witness.as_inner();
                let target = if *interactive { "FLEET" } else { "LATTICE" };
                format!(
                    "ADMIT WORK '{}' on '{}' (P{}, {target}, budget {})?",
                    p.title,
                    p.repository,
                    p.priority.get(),
                    p.budget_attempts.get()
                )
            }
            Self::ReprioritizeWork { witness, title, .. } => {
                format!(
                    "REPRIORITIZE work '{title}' to P{}?",
                    witness.as_inner().target_priority.get()
                )
            }
            Self::ResetWorkBudget {
                title,
                add_attempts,
                ..
            } => {
                format!("ADD +{add_attempts} attempts to work '{title}' budget?")
            }
            Self::PromoteWorkFleet {
                title, interactive, ..
            } => {
                if *interactive {
                    format!("PROMOTE work '{title}' to Fleet interactive dispatch?")
                } else {
                    format!("DEMOTE work '{title}' to Lattice batch dispatch?")
                }
            }
            Self::CancelWork { title, reason, .. } => {
                format!("CANCEL work '{title}' (reason: \"{reason}\")?")
            }
            Self::SendWindowText { witness } => {
                let p = witness.as_inner();
                let preview: String = p
                    .text
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .take(48)
                    .collect();
                format!("SEND TEXT to {}:{}: \"{preview}\"?", p.machine, p.pane_id)
            }
            Self::SendWindowKeys { witness, keys } => {
                let p = witness.as_inner();
                format!(
                    "SEND KEYS [{}] to {}:{}?",
                    keys.join(" "),
                    p.machine,
                    p.pane_id
                )
            }
            Self::InterruptWindow { witness } => {
                let p = witness.as_inner();
                format!("INTERRUPT pane {}:{} (Ctrl-C)?", p.machine, p.pane_id)
            }
            Self::EnrollProject { witness, mode, .. } => {
                let p = witness.as_inner();
                format!(
                    "ENROLL project '{}' ({}, mode={mode})?",
                    p.project, p.repository
                )
            }
            Self::RemoveProject {
                witness,
                cancel_queued_work,
                ..
            } => {
                let repo = &witness.as_inner().repository;
                if *cancel_queued_work {
                    format!("REMOVE project '{repo}' and cancel its queued work?")
                } else {
                    format!("REMOVE project '{repo}' from dynamic registry?")
                }
            }
            Self::CairnCreate { witness, .. } => {
                let p = witness.as_inner();
                format!("CREATE Cairn change '{}' on '{}'?", p.change_id, p.repository)
            }
            Self::CairnUpdateArtifact { witness, .. } => {
                let p = witness.as_inner();
                format!(
                    "SAVE Cairn '{}.md' on '{}' ({})?",
                    p.artifact, p.repository, p.change_id
                )
            }
            Self::CairnValidate { witness } => {
                let p = witness.as_inner();
                format!(
                    "VALIDATE Cairn gates for '{}' on '{}'?",
                    p.change_id, p.repository
                )
            }
            Self::CairnDepend { witness } => {
                let p = witness.as_inner();
                let action = if p.add { "ADD" } else { "REMOVE" };
                format!(
                    "{action} Cairn dependency '{}' on '{}' ({})?",
                    p.dependency, p.repository, p.change_id
                )
            }
            Self::CairnPromote {
                witness,
                interactive,
                ..
            } => {
                let p = witness.as_inner();
                let target = if *interactive { "FLEET" } else { "LATTICE" };
                format!(
                    "PROMOTE Cairn change '{}' on '{}' to work queue (P{}, {target}, budget {})?",
                    p.change_id,
                    p.repository,
                    p.priority.get(),
                    p.budget_attempts.get()
                )
            }
            Self::CairnArchive { witness, .. } => {
                let p = witness.as_inner();
                format!(
                    "ARCHIVE Cairn change '{}' on '{}'?",
                    p.change_id, p.repository
                )
            }
            Self::RenewSession {
                witness,
                tool,
                lease_minutes,
            } => {
                let session = &witness.as_inner().session;
                let mins = lease_minutes.unwrap_or(CLAIM_RENEW_MINUTES);
                match tool.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(t) => format!(
                        "RENEW all live claims for session '{session}' (tool '{t}') by +{mins}m?"
                    ),
                    None => format!("RENEW all live claims for session '{session}' by +{mins}m?"),
                }
            }
            Self::SubmitSlurmJob { witness, .. } => {
                let p = witness.as_inner();
                let cmd_preview: String = p.command.join(" ").chars().take(48).collect();
                format!(
                    "SUBMIT SLURM JOB on '{}' ({} CPU, {} MiB, {} GPU, {}m): \"{cmd_preview}\"?",
                    p.partition, p.cpus, p.memory_mb, p.gpus, p.time_limit_minutes,
                )
            }
            Self::LaunchSlurmCairnDag { witness } => {
                let p = witness.as_inner();
                let root = p
                    .root_change_id
                    .as_ref()
                    .map_or("ALL READY", CairnChangeId::as_str);
                let cpus = p.cpus.unwrap_or(DEFAULT_SLURM_CAIRN_DAG_CPUS);
                format!(
                    "LAUNCH SLURM AGENT DAG on '{}' (root={root}, agent={}, partition={}, {cpus} CPU)?",
                    p.repository, p.agent_kind, p.partition,
                )
            }
            Self::CancelSlurmJob {
                witness,
                external_ref,
                reason,
            } => format!(
                "CANCEL SLURM JOB {} ({external_ref}, reason: \"{reason}\")?",
                abbreviate_id(&witness.as_inner().job_id, 12),
            ),
            Self::RegisterHcConnection { request, .. } => {
                let mut details = Vec::new();
                if let Some(sock) = request.socket_path.as_deref() {
                    details.push(format!("socket={sock}"));
                }
                if let Some(hm) = request.herdr_machine.as_deref() {
                    details.push(format!("herdr={hm}"));
                }
                if let Some(m) = request.machine.as_ref() {
                    details.push(format!("machine={m}"));
                }
                if details.is_empty() {
                    format!("REGISTER per-user hc connection '{}'?", request.label)
                } else {
                    format!(
                        "REGISTER per-user hc connection '{}' ({})?",
                        request.label,
                        details.join(", ")
                    )
                }
            }
            Self::RemoveHcConnection {
                witness,
                label,
                ..
            } => {
                format!(
                    "REMOVE per-user hc connection '{}' ({})?",
                    label,
                    witness.as_inner().connection_id
                )
            }
        }
    }
}

/// Target frame interval for 60 FPS demand-driven gauge interpolation (`16.67 ms`).
pub const TARGET_FRAME_SECS: f32 = 1.0 / 60.0;
/// Convergence threshold (in percentage points) below which 60 FPS animation
/// snaps to target and yields back to 0% idle CPU.
pub const GAUGE_SETTLE_EPSILON: f32 = 0.15;

/// Pure 60 FPS exponential-ease gauge interpolator for smooth host telemetry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GaugeAnimator {
    current: BTreeMap<String, f32>,
    target: BTreeMap<String, f32>,
}

impl GaugeAnimator {
    /// Update target percentages from the latest observed machine rows, pruning
    /// metrics for removed hosts or hosts whose telemetry became unavailable (`None`).
    pub fn set_targets(&mut self, machines: &[MachineRow]) {
        let mut live_keys = std::collections::BTreeSet::new();
        for m in machines {
            if let Some(cpu) = m.cpu_pct {
                let key = format!("{}:cpu", m.name);
                self.set_metric(&key, cpu as f32);
                live_keys.insert(key);
            }
            if let Some(mem) = m.mem_pct {
                let key = format!("{}:mem", m.name);
                self.set_metric(&key, mem as f32);
                live_keys.insert(key);
            }
            if let Some(gpu) = m.gpu_pct {
                let key = format!("{}:gpu", m.name);
                self.set_metric(&key, gpu as f32);
                live_keys.insert(key);
            }
        }
        self.target.retain(|k, _| live_keys.contains(k));
        self.current.retain(|k, _| live_keys.contains(k));
    }

    fn set_metric(&mut self, key: &str, value: f32) {
        let clamped = if value.is_finite() {
            value.clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.target.insert(key.to_owned(), clamped);
        self.current.entry(key.to_owned()).or_insert(clamped);
    }

    /// Return the smoothed display percentage for `(machine, metric)`.
    #[must_use]
    pub fn display(&self, machine: &str, metric: &str, fallback: u64) -> f32 {
        self.current
            .get(&format!("{machine}:{metric}"))
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or((fallback as f32).clamp(0.0, 100.0))
    }

    /// Returns `true` only while at least one gauge is actively easing toward
    /// its target (so the 60 FPS frame subscription turns off completely at rest).
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.target.iter().any(|(k, tgt)| {
            let cur = self.current.get(k).copied().unwrap_or(*tgt);
            (tgt - cur).abs() > GAUGE_SETTLE_EPSILON
        })
    }

    /// Advance all active gauges by `dt_secs` (clamped to `[1ms, 50ms]`; non-finite
    /// deltas fall back safely to [`TARGET_FRAME_SECS`] without poisoning state).
    pub fn step(&mut self, dt_secs: f32) {
        let dt = if dt_secs.is_finite() {
            dt_secs.clamp(0.001, 0.05)
        } else {
            TARGET_FRAME_SECS
        };
        // Smooth critically damped-feel exponential ease (~180ms settle at 60fps).
        let alpha = 1.0 - (-14.0 * dt).exp();
        for (k, tgt) in &self.target {
            let cur = self
                .current
                .get(k)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(*tgt);
            let diff = tgt - cur;
            let next = if diff.abs() <= GAUGE_SETTLE_EPSILON {
                *tgt
            } else {
                (cur + diff * alpha).clamp(0.0, 100.0)
            };
            self.current.insert(k.clone(), next);
        }
    }
}

/// Fail-closed snapshot freshness check (`<= 30_000 ms`).
pub fn check_freshness(observed_at_ms: u64, now_ms: u64) -> Result<u64, String> {
    if observed_at_ms == 0 {
        return Err("BLOCKED: no live snapshot observed yet; click Refresh first.".to_owned());
    }
    let age_ms = now_ms.saturating_sub(observed_at_ms);
    if age_ms > CONTROL_FRESHNESS_MS {
        return Err(format!(
            "BLOCKED (safety ladder): snapshot is stale ({}s > {}s); click Refresh before mutating.",
            age_ms / 1_000,
            CONTROL_FRESHNESS_MS / 1_000
        ));
    }
    Ok(age_ms)
}

/// Validate and trim an optional Bearer token from `KILN_FLEET_TOKEN`.
/// Rejects empty values, CR/LF, ASCII control characters, or internal whitespace.
#[must_use]
pub fn sanitize_bearer_token(raw: &str) -> Option<String> {
    if raw.chars().any(|ch| ch == '\r' || ch == '\n') {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Maximum UTF-8 byte length for an operator prompt message sent to an attempt.
pub const MAX_ATTEMPT_PROMPT_BYTES: usize = 4_096;
/// Default number of terminal lines requested when capturing a Herdr pane (legacy plain text).
pub const DEFAULT_PANE_CAPTURE_LINES: u16 = 40;
/// Default number of terminal lines requested for ANSI visible pane capture.
pub const DEFAULT_ANSI_CAPTURE_LINES: u16 = 500;
/// Maximum number of terminal lines requested when capturing a Herdr pane.
pub const MAX_PANE_CAPTURE_LINES: u16 = 500;

/// Trim surrounding whitespace and trailing slashes from a coordinator base URL
/// so path joining never emits double slashes (`//v1/...` or `//api/fleet/...`).
#[must_use]
pub fn normalize_base_url(base_url: &str) -> &str {
    base_url.trim().trim_end_matches('/')
}

/// Extract the RFC 6454 `scheme://authority` origin from `base_url` (stripping
/// any path, query, fragment, or trailing slash) for strict `Origin` header checks.
#[must_use]
pub fn extract_origin(base_url: &str) -> String {
    let normalized = normalize_base_url(base_url);
    if let Some((scheme, rest)) = normalized.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        format!("{scheme}://{authority}")
    } else {
        normalized.to_owned()
    }
}

fn url_host_authority(base_url: &str) -> &str {
    let trimmed = normalize_base_url(base_url);
    let after_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(after_scheme);
    let without_userinfo = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if without_userinfo.starts_with('[') {
        without_userinfo
            .split_once(']')
            .and_then(|(inner, _)| without_userinfo.get(..inner.len().saturating_add(1)))
            .unwrap_or(without_userinfo)
    } else {
        without_userinfo
            .split_once(':')
            .map_or(without_userinfo, |(host, _)| host)
    }
}

/// Determine whether a base URL speaks direct `kiln-fleet` `/v1` or `kiln-web-service` `/api/fleet`.
///
/// Inspects only the URL host authority so loopback addresses (`127.0.0.1`, `localhost`, `[::1]`)
/// select `/v1` while remote hosts (including subdomains like `localhost.example.com` or query
/// strings mentioning `127.0.0.1`) select `/api/fleet`.
#[must_use]
pub fn api_prefix(base_url: &str) -> &'static str {
    let host = url_host_authority(base_url);
    if host.eq_ignore_ascii_case("127.0.0.1")
        || host.eq_ignore_ascii_case("localhost")
        || host.eq_ignore_ascii_case("[::1]")
    {
        "/v1"
    } else {
        "/api/fleet"
    }
}

/// Resolve the remote `/api/verify/egglog` URL for the currently selected endpoint.
/// Direct loopback `kiln-fleet` (`/v1`) does not serve `/api/verify/egglog`, so it
/// routes to [`DEFAULT_REMOTE_URL`]; any web-service URL uses its own host.
#[must_use]
pub fn resolve_egglog_url(base_url: &str) -> String {
    let trimmed = normalize_base_url(base_url);
    if api_prefix(trimmed) == "/api/fleet" && !trimmed.is_empty() {
        format!("{trimmed}/api/verify/egglog")
    } else {
        format!("{DEFAULT_REMOTE_URL}/api/verify/egglog")
    }
}

/// Extract a concise, control-char-sanitized operator error detail from a `kiln-fleet`
/// or `kiln-web-service` JSON error body (`{"error": "...", "code": "..."}` or
/// `{"message": "...", "code": "..."}`), falling back to bounded plain text.
#[must_use]
pub fn extract_server_error_detail(body: &str) -> Option<String> {
    const MAX_PLAIN_ERROR_CHARS: usize = 240;
    if let Ok(val) = serde_json::from_str::<Value>(body) {
        let msg = val
            .get("error")
            .or_else(|| val.get("message"))
            .and_then(Value::as_str)
            .map(clean_inline_text)
            .filter(|s| !s.is_empty());
        let code = val
            .get("code")
            .or_else(|| val.get("error_code"))
            .and_then(Value::as_str)
            .map(clean_inline_text)
            .filter(|s| !s.is_empty());
        match (msg, code) {
            (Some(m), Some(c)) if !m.eq_ignore_ascii_case(&c) => {
                return Some(format!("{m} [{c}]"));
            }
            (Some(m), _) => return Some(m),
            (None, Some(c)) => return Some(c),
            (None, None) => {}
        }
    }
    let cleaned = clean_inline_text(body);
    if cleaned.is_empty() {
        None
    } else {
        Some(abbreviate_id(&cleaned, MAX_PLAIN_ERROR_CHARS))
    }
}

/// Format an HTTP non-2xx status error with server JSON diagnostic extraction and
/// actionable `401`/`403` authentication guidance.
#[must_use]
pub fn format_http_status_error(method: &str, url: &str, code: u16, body: &str) -> String {
    let detail = extract_server_error_detail(body);
    match code {
        401 => match detail {
            Some(d) => format!(
                "{method} {url} (HTTP 401): {d} — set KILN_FLEET_TOKEN for authenticated endpoints"
            ),
            None => format!(
                "{method} {url}: HTTP 401 Unauthorized — set KILN_FLEET_TOKEN for authenticated endpoints"
            ),
        },
        403 => match detail {
            Some(d) => format!(
                "{method} {url} (HTTP 403): {d} — caller role or KILN_FLEET_TOKEN lacks permission"
            ),
            None => format!(
                "{method} {url}: HTTP 403 Forbidden — caller role or KILN_FLEET_TOKEN lacks permission"
            ),
        },
        _ => match detail {
            Some(d) => format!("{method} {url} (HTTP {code}): {d}"),
            None => format!("{method} {url}: HTTP {code}"),
        },
    }
}

/// Format a concise, operator-actionable diagnostic message for HTTP/TLS transport errors,
/// turning opaque TLS `UnknownIssuer` / auth failures into clear guidance.
#[must_use]
pub fn format_transport_error_message(method: &str, url: &str, raw_err: &str) -> String {
    let lower = raw_err.to_ascii_lowercase();
    if lower.contains("unknownissuer")
        || lower.contains("unknown issuer")
        || lower.contains("invalidcertificate")
        || lower.contains("certificate")
        || lower.contains("handshake")
    {
        return format!(
            "{method} {url}: TLS certificate not trusted by default roots (local/tailnet CA). Use {DEFAULT_REMOTE_URL} or {DEFAULT_LOCAL_URL} ({raw_err})"
        );
    }
    if lower.contains("status code 401") || lower.contains("http 401") {
        return format!(
            "{method} {url}: HTTP 401 Unauthorized — set KILN_FLEET_TOKEN for authenticated endpoints"
        );
    }
    if lower.contains("status code 403") || lower.contains("http 403") {
        return format!(
            "{method} {url}: HTTP 403 Forbidden — caller role or KILN_FLEET_TOKEN lacks permission"
        );
    }
    format!("{method} {url}: {raw_err}")
}

/// Target HTTP window operation derived from raw VT/ANSI terminal key bytes
/// when forwarding interactive keystrokes over CoordinatorStream or HttpSnapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WindowKeyOrText {
    Interrupt,
    Keys(Vec<String>),
    SendText(String),
}

/// Map VT/ANSI keystroke bytes produced by `encode_iced_key_to_vt` into a
/// validated Herdr HTTP window operation (supporting Space, Ctrl+A..Z, navigation,
/// function keys, and printable UTF-8 text without failing empty-text trimming).
#[must_use]
pub fn map_vt_bytes_to_window_op(bytes: &[u8]) -> Option<WindowKeyOrText> {
    if bytes == b"\x03" {
        return Some(WindowKeyOrText::Interrupt);
    }
    if bytes == b" " {
        return Some(WindowKeyOrText::Keys(vec!["Space".to_owned()]));
    }
    if bytes.len() == 1
        && let Some(&b) = bytes.first()
        && (0x01..=0x1a).contains(&b)
    {
        let key_token = match b {
            0x08 => "BSpace".to_owned(),
            0x09 => "Tab".to_owned(),
            0x0a | 0x0d => "Enter".to_owned(),
            other => {
                let letter = char::from(b'a'.saturating_add(other.saturating_sub(1)));
                format!("C-{letter}")
            }
        };
        return Some(WindowKeyOrText::Keys(vec![key_token]));
    }
    let named = match bytes {
        b"\r" | b"\n" => Some("Enter"),
        b"\x7f" | b"\x08" => Some("BSpace"),
        b"\t" => Some("Tab"),
        b"\x1b[Z" => Some("BTab"),
        b"\x1b" => Some("Escape"),
        b"\x1b[A" => Some("Up"),
        b"\x1b[B" => Some("Down"),
        b"\x1b[C" => Some("Right"),
        b"\x1b[D" => Some("Left"),
        b"\x1b[H" => Some("Home"),
        b"\x1b[F" => Some("End"),
        b"\x1b[2~" => Some("IC"),
        b"\x1b[3~" => Some("DC"),
        b"\x1b[5~" => Some("PPage"),
        b"\x1b[6~" => Some("NPage"),
        _ => None,
    };
    if let Some(token) = named {
        return Some(WindowKeyOrText::Keys(vec![token.to_owned()]));
    }
    if let Ok(text_str) = std::str::from_utf8(bytes)
        && !text_str.is_empty()
        && !text_str.chars().any(char::is_control)
    {
        return Some(WindowKeyOrText::SendText(text_str.to_owned()));
    }
    None
}

/// Format a compact, truthful sidebar endpoint label for local, default remote, or custom `--url`.
#[must_use]
pub fn format_endpoint_label(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed == DEFAULT_LOCAL_URL {
        return "LOCAL :8095".to_owned();
    }
    if trimmed == DEFAULT_REMOTE_URL {
        return "KILN.BLR.DEV".to_owned();
    }
    let stripped = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let authority = stripped.split('/').next().unwrap_or(stripped);
    abbreviate_id(&authority.to_uppercase(), 20)
}

/// Abbreviate a long hex/slug identifier cleanly for single-line badges and headers.
#[must_use]
pub fn abbreviate_id(raw: &str, max_chars: usize) -> String {
    let clean = clean_inline_text(raw);
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = clean.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// Validate and normalize an operator attempt prompt (`POST /v1/attempts/{id}/prompt`).
pub fn normalize_attempt_prompt(raw: &str) -> Result<String, String> {
    if raw
        .chars()
        .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
    {
        return Err("prompt message contains disallowed control characters".to_owned());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("prompt message must not be empty".to_owned());
    }
    if trimmed.len() > MAX_ATTEMPT_PROMPT_BYTES {
        return Err(format!(
            "prompt message exceeds {MAX_ATTEMPT_PROMPT_BYTES} bytes"
        ));
    }
    Ok(trimmed.to_owned())
}

/// Build the exact wire JSON payload for `POST /v1/attempts/{id}/prompt` (`{"text": ...}`).
pub fn build_attempt_prompt_payload(raw: &str) -> Result<Value, String> {
    let text = normalize_attempt_prompt(raw)?;
    Ok(serde_json::json!({ "text": text }))
}

/// Build the validated subpath + query for `POST {prefix}/machines/{machine}/windows/{pane}/capture?lines=<n>`.
/// `kiln-fleet` requires an empty `{}` JSON body and reads `lines` strictly from the query string.
pub fn build_pane_capture_subpath(
    machine: &str,
    pane_id: &str,
    lines: u16,
) -> Result<String, String> {
    let (m, p, clamped_lines) = validate_pane_capture_args(machine, pane_id, lines)?;
    Ok(format!(
        "/machines/{m}/windows/{p}/capture?lines={clamped_lines}"
    ))
}

/// Build the validated subpath + query for ANSI visible capture:
/// `POST {prefix}/machines/{machine}/windows/{pane}/capture?lines=<n>&format=ansi&source=visible`.
pub fn build_pane_capture_ansi_subpath(
    machine: &str,
    pane_id: &str,
    lines: u16,
) -> Result<String, String> {
    let (m, p, clamped_lines) = validate_pane_capture_args(machine, pane_id, lines)?;
    Ok(format!(
        "/machines/{m}/windows/{p}/capture?lines={clamped_lines}&format=ansi&source=visible"
    ))
}

fn validate_pane_capture_args(
    machine: &str,
    pane_id: &str,
    lines: u16,
) -> Result<(MachineLabel, PaneHandle, u16), String> {
    let m = MachineLabel::parse(machine.trim())?;
    let p = PaneHandle::parse(pane_id.trim())?;
    Ok((m, p, lines.clamp(1, MAX_PANE_CAPTURE_LINES)))
}

/// Format a clean subtitle for a Herdr pane row without emitting empty `" — "` separators.
#[must_use]
pub fn format_pane_subtitle(command: &str, title: &str) -> String {
    let cmd = clean_inline_text(command);
    let ttl = clean_inline_text(title);
    let cmd_opt = (!cmd.is_empty() && cmd != "?").then_some(cmd);
    let ttl_opt = (!ttl.is_empty() && ttl != "?").then_some(ttl);
    match (cmd_opt, ttl_opt) {
        (Some(c), Some(t)) if c == t => c,
        (Some(c), Some(t)) => format!("{c}  —  {t}"),
        (Some(c), None) => c,
        (None, Some(t)) => t,
        (None, None) => "Observed Herdr pane (click CAPTURE for live output)".to_owned(),
    }
}

/// Classify a Herdr pane's `(agent_status, seen)` pair into Herdr app's exact 5-state
/// status dot/label and semantic tone:
/// - `Blocked` -> `BLOCKED` (`SignalTone::Danger`)
/// - `Working` -> `WORKING` (`SignalTone::Warning`)
/// - `Idle` + `seen == false` (or `Done`) -> `DONE` (`SignalTone::Info`)
/// - `Idle` + `seen == true` -> `IDLE` (`SignalTone::Success`)
/// - `Unknown` / shell -> `· SHELL` (`SignalTone::Queued`)
#[must_use]
pub fn classify_herdr_pane_badge(status: Option<&str>, seen: bool) -> (&'static str, SignalTone) {
    match normalized_herdr_status(status, seen) {
        HerdrStatusKind::Blocked => ("BLOCKED", SignalTone::Danger),
        HerdrStatusKind::Working => ("WORKING", SignalTone::Warning),
        HerdrStatusKind::Done => ("DONE", SignalTone::Info),
        HerdrStatusKind::Idle => ("IDLE", SignalTone::Success),
        HerdrStatusKind::Shell => ("SHELL", SignalTone::Queued),
    }
}

/// Attention-priority sort rank matching Herdr's agent sidebar:
/// `blocked (0) -> working (1) -> done (2) -> idle (3) -> shell (4)`.
#[must_use]
pub fn herdr_attention_rank(status: Option<&str>, seen: bool) -> u8 {
    match normalized_herdr_status(status, seen) {
        HerdrStatusKind::Blocked => 0,
        HerdrStatusKind::Working => 1,
        HerdrStatusKind::Done => 2,
        HerdrStatusKind::Idle => 3,
        HerdrStatusKind::Shell => 4,
    }
}

/// Lowercase canonical filter keyword for a Herdr pane's 5-state status.
#[must_use]
pub fn herdr_status_filter_token(status: Option<&str>, seen: bool) -> &'static str {
    match normalized_herdr_status(status, seen) {
        HerdrStatusKind::Blocked => "blocked",
        HerdrStatusKind::Working => "working",
        HerdrStatusKind::Done => "done",
        HerdrStatusKind::Idle => "idle",
        HerdrStatusKind::Shell => "shell",
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HerdrStatusKind {
    Blocked,
    Working,
    Done,
    Idle,
    Shell,
}

fn normalized_herdr_status(status: Option<&str>, seen: bool) -> HerdrStatusKind {
    let Some(raw) = status else {
        return HerdrStatusKind::Shell;
    };
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("blocked") || trimmed.eq_ignore_ascii_case("needs_attention") {
        HerdrStatusKind::Blocked
    } else if trimmed.eq_ignore_ascii_case("working") || trimmed.eq_ignore_ascii_case("running") {
        HerdrStatusKind::Working
    } else if trimmed.eq_ignore_ascii_case("done") {
        HerdrStatusKind::Done
    } else if trimmed.eq_ignore_ascii_case("idle") {
        if seen {
            HerdrStatusKind::Idle
        } else {
            HerdrStatusKind::Done
        }
    } else {
        HerdrStatusKind::Shell
    }
}

/// Shorten a filesystem path for compact Herdr pane subtitles (`/home/user/...` -> `~/...`).
#[must_use]
pub fn shorten_display_path(raw: &str) -> String {
    let clean = clean_inline_text(raw);
    if clean.is_empty() {
        return String::new();
    }
    let home_short = if let Some(rest) = clean.strip_prefix("/home/") {
        if let Some((_, tail)) = rest.split_once('/') {
            format!("~/{tail}")
        } else {
            "~".to_owned()
        }
    } else if let Some(rest) = clean.strip_prefix("/Users/") {
        if let Some((_, tail)) = rest.split_once('/') {
            format!("~/{tail}")
        } else {
            "~".to_owned()
        }
    } else {
        clean
    };
    let segments: Vec<&str> = home_short.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() <= 3 {
        return home_short;
    }
    let lead = if home_short.starts_with("~/") {
        "~/…"
    } else {
        "…"
    };
    let tail: Vec<&str> = segments
        .iter()
        .rev()
        .take(2)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{lead}/{}", tail.join("/"))
}

/// Classify an attempt's lifecycle phase string into its semantic [`SignalTone`].
#[must_use]
pub fn classify_attempt_phase_tone(phase: &str) -> SignalTone {
    match phase.trim().to_ascii_lowercase().as_str() {
        "blocked" | "failed" | "error" => SignalTone::Danger,
        "working" | "running" | "executing" => SignalTone::Warning,
        "done" | "completed" | "succeeded" => SignalTone::Success,
        _ => SignalTone::Info,
    }
}

/// Returns `true` when an [`AttemptRow`] is still active according to
/// `kiln_fleet_core::wire_types::AttemptLifecycleState` (i.e. not terminal).
/// Preserves backward compatibility when `state` is empty or omitted by older servers.
#[must_use]
pub fn is_attempt_active(attempt: &AttemptRow) -> bool {
    !AttemptLifecycleState::from_wire_state(&attempt.state).is_terminal()
}

/// Count active (non-terminal) attempts in a snapshot.
#[must_use]
pub fn active_attempt_count(attempts: &[AttemptRow]) -> usize {
    attempts.iter().filter(|a| is_attempt_active(a)).count()
}

/// Format a rich Herdr pane subtitle combining `terminal_title_stripped` / `pane_label`,
/// shortened `foreground_cwd` / `cwd` (deduplicated against the title/label), `agent`
/// kind, and `UP:N` scrollback indicator.
#[must_use]
pub fn format_herdr_pane_subtitle(
    meta: Option<&HerdrPaneMeta>,
    fallback_cmd: &str,
    fallback_title: &str,
) -> String {
    let Some(m) = meta else {
        return format_pane_subtitle(fallback_cmd, fallback_title);
    };

    let mut parts: Vec<String> = Vec::new();

    let title_candidate = m
        .terminal_title_stripped
        .as_deref()
        .or(m.pane_label.as_deref())
        .or(m.terminal_title.as_deref())
        .or(m.name.as_deref())
        .map(clean_inline_text)
        .filter(|s| !s.is_empty() && s != "?")
        .or_else(|| {
            let t = clean_inline_text(fallback_title);
            (!t.is_empty() && t != "?").then_some(t)
        });
    if let Some(title) = title_candidate {
        parts.push(title);
    }

    let agent_candidate = m
        .agent
        .as_deref()
        .map(clean_inline_text)
        .filter(|s| !s.is_empty() && s != "?")
        .or_else(|| {
            let c = clean_inline_text(fallback_cmd);
            (!c.is_empty() && c != "?").then_some(c)
        });
    if let Some(agent) = agent_candidate
        && !parts.iter().any(|existing| existing == &agent)
    {
        parts.push(agent);
    }

    if let Some(cwd_raw) = m.foreground_cwd.as_deref().or(m.cwd.as_deref()) {
        let short = shorten_display_path(cwd_raw);
        let cleaned_raw = clean_inline_text(cwd_raw);
        if !short.is_empty()
            && !parts
                .iter()
                .any(|existing| existing == &short || existing == &cleaned_raw)
        {
            parts.push(short);
        }
    }

    if let Some(scroll) = &m.scroll
        && scroll.offset_from_bottom > 0
    {
        parts.push(format!("UP:{}", scroll.offset_from_bottom));
    }

    if parts.is_empty() {
        format_pane_subtitle(fallback_cmd, fallback_title)
    } else {
        parts.join("  ·  ")
    }
}

/// One Herdr pane entry optionally linked to an active Kiln [`AttemptRow`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkedPaneItem<'a> {
    pub pane: &'a PaneRow,
    pub meta: Option<&'a HerdrPaneMeta>,
    pub attempt: Option<&'a AttemptRow>,
}

/// Panes grouped by `(machine, workspace_id, tab_id)` and ordered by Herdr attention priority.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HerdrPaneGroup<'a> {
    pub machine: String,
    pub workspace_id: String,
    pub tab_id: String,
    pub items: Vec<LinkedPaneItem<'a>>,
}

/// Complete View 2 model combining linked Attempt+Pane rows, standalone Herdr panes,
/// and any unlinked active attempts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PanesViewModel<'a> {
    pub groups: Vec<HerdrPaneGroup<'a>>,
    pub unlinked_attempts: Vec<&'a AttemptRow>,
}

/// Returns `true` when an [`AttemptRow`] matches the live cockpit filter query.
#[must_use]
pub fn attempt_matches_filter(filter: &str, attempt: &AttemptRow) -> bool {
    let trimmed = filter.trim();
    if trimmed.is_empty() {
        return true;
    }
    matches_filter(trimmed, &attempt.repository)
        || matches_filter(trimmed, &attempt.machine)
        || matches_filter(trimmed, &attempt.agent_name)
        || matches_filter(trimmed, &attempt.kind)
        || matches_filter(trimmed, &attempt.phase)
        || matches_filter(trimmed, &attempt.attempt_id)
        || attempt
            .pane_id
            .as_deref()
            .is_some_and(|p| matches_filter(trimmed, p))
        || attempt
            .workspace_id
            .as_deref()
            .is_some_and(|w| matches_filter(trimmed, w))
}

/// Returns `true` when a Herdr pane (plus its optional rich metadata and linked attempt)
/// matches the View 2 filter query across `workspace_id`, `tab_id`, `agent`, `agent_status`
/// (`blocked`/`working`/`done`/`idle`/`shell`), `cwd`, `terminal_title_stripped`, and attempt fields.
#[must_use]
pub fn pane_item_matches_filter(
    filter: &str,
    pane: &PaneRow,
    meta: Option<&HerdrPaneMeta>,
    attempt: Option<&AttemptRow>,
) -> bool {
    let trimmed = filter.trim();
    if trimmed.is_empty() {
        return true;
    }
    if matches_filter(trimmed, &pane.machine)
        || matches_filter(trimmed, &pane.pane_id)
        || matches_filter(trimmed, &pane.title)
        || matches_filter(trimmed, &pane.command)
    {
        return true;
    }
    if let Some(m) = meta {
        let status_tok = herdr_status_filter_token(m.agent_status.as_deref(), m.seen);
        if matches_filter(trimmed, &m.workspace_id)
            || matches_filter(trimmed, &m.tab_id)
            || matches_filter(trimmed, status_tok)
            || m.agent_status
                .as_deref()
                .is_some_and(|v| matches_filter(trimmed, v))
            || m.agent
                .as_deref()
                .is_some_and(|v| matches_filter(trimmed, v))
            || m.name
                .as_deref()
                .is_some_and(|v| matches_filter(trimmed, v))
            || m.pane_label
                .as_deref()
                .is_some_and(|v| matches_filter(trimmed, v))
            || m.cwd.as_deref().is_some_and(|v| matches_filter(trimmed, v))
            || m.foreground_cwd
                .as_deref()
                .is_some_and(|v| matches_filter(trimmed, v))
            || m.terminal_title
                .as_deref()
                .is_some_and(|v| matches_filter(trimmed, v))
            || m.terminal_title_stripped
                .as_deref()
                .is_some_and(|v| matches_filter(trimmed, v))
        {
            return true;
        }
    }
    if let Some(a) = attempt
        && attempt_matches_filter(trimmed, a)
    {
        return true;
    }
    false
}

fn pane_matches_attempt_agent_name(
    attempt: &AttemptRow,
    pane: &PaneRow,
    meta: Option<&HerdrPaneMeta>,
) -> bool {
    let name = attempt.agent_name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("agent") {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    let contains_name = |haystack: &str| haystack.to_ascii_lowercase().contains(&lower);
    if contains_name(&pane.title) || contains_name(&pane.pane_id) {
        return true;
    }
    let Some(m) = meta else {
        return false;
    };
    m.name.as_deref().is_some_and(contains_name)
        || m.pane_label.as_deref().is_some_and(contains_name)
        || m.terminal_title_stripped
            .as_deref()
            .is_some_and(contains_name)
        || m.terminal_title.as_deref().is_some_and(contains_name)
}

/// Purely link active [`AttemptRow`]s to Herdr panes by `(machine, pane_id)`,
/// `(machine, workspace_id)`, or unique `agent_name`, then filter and group panes
/// cleanly by `(machine, workspace_id, tab_id)` ordered by Herdr attention priority.
#[must_use]
pub fn build_panes_view_model<'a>(
    attempts: &'a [AttemptRow],
    panes: &'a [PaneRow],
    pane_meta: &'a BTreeMap<String, HerdrPaneMeta>,
    filter: &str,
) -> PanesViewModel<'a> {
    let mut linked_attempt_for_pane: Vec<Option<usize>> = vec![None; panes.len()];
    // Pre-mark terminal attempts as claimed so they neither link to panes nor show as unlinked active attempts.
    let mut attempt_claimed: Vec<bool> = attempts.iter().map(|a| !is_attempt_active(a)).collect();

    // Pass 1: exact (machine, pane_id) match.
    for (p_idx, pane) in panes.iter().enumerate() {
        if let Some((a_idx, _)) = attempts.iter().enumerate().find(|(a_idx, a)| {
            !attempt_claimed.get(*a_idx).copied().unwrap_or(true)
                && a.machine == pane.machine
                && a.pane_id.as_deref() == Some(pane.pane_id.as_str())
        }) {
            if let Some(slot) = linked_attempt_for_pane.get_mut(p_idx) {
                *slot = Some(a_idx);
            }
            if let Some(flag) = attempt_claimed.get_mut(a_idx) {
                *flag = true;
            }
        }
    }

    // Pass 2: exact (machine, workspace_id) match when pane isn't linked yet.
    for (p_idx, pane) in panes.iter().enumerate() {
        if linked_attempt_for_pane
            .get(p_idx)
            .copied()
            .flatten()
            .is_some()
        {
            continue;
        }
        let meta = pane_meta.get(&pane_meta_key(&pane.machine, &pane.pane_id));
        let Some(ws_id) = meta
            .map(|m| m.workspace_id.as_str())
            .filter(|w| !w.is_empty())
        else {
            continue;
        };
        if let Some((a_idx, _)) = attempts.iter().enumerate().find(|(a_idx, a)| {
            !attempt_claimed.get(*a_idx).copied().unwrap_or(true)
                && a.machine == pane.machine
                && a.workspace_id.as_deref() == Some(ws_id)
        }) {
            if let Some(slot) = linked_attempt_for_pane.get_mut(p_idx) {
                *slot = Some(a_idx);
            }
            if let Some(flag) = attempt_claimed.get_mut(a_idx) {
                *flag = true;
            }
        }
    }

    // Pass 3: agent_name match on the same machine.
    for (p_idx, pane) in panes.iter().enumerate() {
        if linked_attempt_for_pane
            .get(p_idx)
            .copied()
            .flatten()
            .is_some()
        {
            continue;
        }
        let meta = pane_meta.get(&pane_meta_key(&pane.machine, &pane.pane_id));
        if let Some((a_idx, _)) = attempts.iter().enumerate().find(|(a_idx, a)| {
            !attempt_claimed.get(*a_idx).copied().unwrap_or(true)
                && a.machine == pane.machine
                && pane_matches_attempt_agent_name(a, pane, meta)
        }) {
            if let Some(slot) = linked_attempt_for_pane.get_mut(p_idx) {
                *slot = Some(a_idx);
            }
            if let Some(flag) = attempt_claimed.get_mut(a_idx) {
                *flag = true;
            }
        }
    }

    let mut grouped: BTreeMap<(String, String, String), Vec<LinkedPaneItem<'a>>> = BTreeMap::new();
    for (p_idx, pane) in panes.iter().enumerate() {
        let meta = pane_meta.get(&pane_meta_key(&pane.machine, &pane.pane_id));
        let attempt = linked_attempt_for_pane
            .get(p_idx)
            .copied()
            .flatten()
            .and_then(|a_idx| attempts.get(a_idx));
        if !pane_item_matches_filter(filter, pane, meta, attempt) {
            continue;
        }
        let workspace_id = meta.map(|m| m.workspace_id.clone()).unwrap_or_default();
        let tab_id = meta.map(|m| m.tab_id.clone()).unwrap_or_default();
        grouped
            .entry((pane.machine.clone(), workspace_id, tab_id))
            .or_default()
            .push(LinkedPaneItem {
                pane,
                meta,
                attempt,
            });
    }

    let mut groups: Vec<HerdrPaneGroup<'a>> = grouped
        .into_iter()
        .map(|((machine, workspace_id, tab_id), mut items)| {
            items.sort_by(|a, b| {
                let rank_a = herdr_attention_rank(
                    a.meta.and_then(|m| m.agent_status.as_deref()),
                    a.meta.is_none_or(|m| m.seen),
                );
                let rank_b = herdr_attention_rank(
                    b.meta.and_then(|m| m.agent_status.as_deref()),
                    b.meta.is_none_or(|m| m.seen),
                );
                rank_a
                    .cmp(&rank_b)
                    .then_with(|| a.attempt.is_none().cmp(&b.attempt.is_none()))
                    .then_with(|| {
                        let fa = a.meta.is_some_and(|m| m.focused);
                        let fb = b.meta.is_some_and(|m| m.focused);
                        fb.cmp(&fa)
                    })
                    .then_with(|| a.pane.pane_id.cmp(&b.pane.pane_id))
            });
            HerdrPaneGroup {
                machine,
                workspace_id,
                tab_id,
                items,
            }
        })
        .collect();

    groups.sort_by(|a, b| {
        let best_a = a
            .items
            .iter()
            .map(|item| {
                herdr_attention_rank(
                    item.meta.and_then(|m| m.agent_status.as_deref()),
                    item.meta.is_none_or(|m| m.seen),
                )
            })
            .min()
            .unwrap_or(4);
        let best_b = b
            .items
            .iter()
            .map(|item| {
                herdr_attention_rank(
                    item.meta.and_then(|m| m.agent_status.as_deref()),
                    item.meta.is_none_or(|m| m.seen),
                )
            })
            .min()
            .unwrap_or(4);
        best_a
            .cmp(&best_b)
            .then_with(|| a.machine.cmp(&b.machine))
            .then_with(|| a.workspace_id.cmp(&b.workspace_id))
            .then_with(|| a.tab_id.cmp(&b.tab_id))
    });

    let unlinked_attempts = attempts
        .iter()
        .enumerate()
        .filter(|(idx, a)| {
            !attempt_claimed.get(*idx).copied().unwrap_or(false)
                && attempt_matches_filter(filter, a)
        })
        .map(|(_, a)| a)
        .collect();

    PanesViewModel {
        groups,
        unlinked_attempts,
    }
}

/// 24-bit sRGB color produced by the pure ANSI SGR parser.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnsiRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[cfg(test)]
impl AnsiRgb {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Catppuccin Mocha 16-color ANSI palette matching Herdr's dark terminal aesthetic.
#[cfg(test)]
const CATPPUCCIN_ANSI_16: [AnsiRgb; 16] = [
    AnsiRgb::new(69, 71, 90),    // 0: black (surface1)
    AnsiRgb::new(243, 139, 168), // 1: red
    AnsiRgb::new(166, 227, 161), // 2: green
    AnsiRgb::new(249, 226, 175), // 3: yellow
    AnsiRgb::new(137, 180, 250), // 4: blue
    AnsiRgb::new(203, 166, 247), // 5: magenta (mauve)
    AnsiRgb::new(148, 226, 213), // 6: cyan (teal)
    AnsiRgb::new(166, 173, 200), // 7: white (subtext0)
    AnsiRgb::new(108, 112, 134), // 8: bright black (overlay0)
    AnsiRgb::new(243, 119, 153), // 9: bright red
    AnsiRgb::new(137, 216, 139), // 10: bright green
    AnsiRgb::new(235, 211, 145), // 11: bright yellow
    AnsiRgb::new(116, 168, 252), // 12: bright blue
    AnsiRgb::new(245, 194, 231), // 13: bright magenta (pink)
    AnsiRgb::new(107, 215, 202), // 14: bright cyan
    AnsiRgb::new(205, 214, 244), // 15: bright white (text)
];

#[cfg(test)]
const XTERM_CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
#[cfg(test)]
const MAX_CSI_SEQUENCE_CHARS: usize = 256;
#[cfg(test)]
const MAX_OSC_SEQUENCE_CHARS: usize = 8_192;

/// One styled run of visible text parsed from an ANSI terminal capture stream.
#[cfg(test)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StyledSpan {
    pub text: String,
    pub fg: Option<AnsiRgb>,
    pub bg: Option<AnsiRgb>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct AnsiStyleState {
    fg: Option<AnsiRgb>,
    bg: Option<AnsiRgb>,
    bold: bool,
    dim: bool,
    italic: bool,
}

#[cfg(test)]
impl AnsiStyleState {
    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
#[must_use]
fn ansi_color_256(index: u8) -> AnsiRgb {
    if let Some(base) = CATPPUCCIN_ANSI_16.get(usize::from(index)) {
        return *base;
    }
    if index < 232 {
        let cube = index.saturating_sub(16);
        let r_idx = usize::from(cube / 36);
        let g_idx = usize::from((cube % 36) / 6);
        let b_idx = usize::from(cube % 6);
        return AnsiRgb::new(
            XTERM_CUBE_LEVELS.get(r_idx).copied().unwrap_or(0),
            XTERM_CUBE_LEVELS.get(g_idx).copied().unwrap_or(0),
            XTERM_CUBE_LEVELS.get(b_idx).copied().unwrap_or(0),
        );
    }
    let level = index
        .saturating_sub(232)
        .saturating_mul(10)
        .saturating_add(8);
    AnsiRgb::new(level, level, level)
}

#[cfg(test)]
fn parse_u8_param(raw: Option<&str>) -> Option<u8> {
    raw.and_then(|s| s.parse::<u16>().ok())
        .map(|v| u8::try_from(v.min(255)).unwrap_or(255))
}

#[cfg(test)]
fn apply_colon_extended_color(part: &str, style: &mut AnsiStyleState) {
    let mut sub = part.split(':');
    let Some(lead) = sub.next() else {
        return;
    };
    let is_fg = match lead {
        "38" => true,
        "48" => false,
        _ => return,
    };
    let Some(mode) = sub.next() else {
        return;
    };
    let resolved = match mode {
        "5" => parse_u8_param(sub.next()).map(ansi_color_256),
        "2" => {
            let rest: Vec<&str> = sub.collect();
            let (r, g, b) = if rest.len() >= 4 {
                // ITU T.416 optional colorspace id in slot 0: `38:2:cs:r:g:b`
                (
                    parse_u8_param(rest.get(1).copied()),
                    parse_u8_param(rest.get(2).copied()),
                    parse_u8_param(rest.get(3).copied()),
                )
            } else {
                (
                    parse_u8_param(rest.first().copied()),
                    parse_u8_param(rest.get(1).copied()),
                    parse_u8_param(rest.get(2).copied()),
                )
            };
            match (r, g, b) {
                (Some(r), Some(g), Some(b)) => Some(AnsiRgb::new(r, g, b)),
                _ => None,
            }
        }
        _ => None,
    };
    if let Some(color) = resolved {
        if is_fg {
            style.fg = Some(color);
        } else {
            style.bg = Some(color);
        }
    }
}

#[cfg(test)]
fn apply_sgr_params(params: &str, style: &mut AnsiStyleState) {
    if params.is_empty() {
        style.reset();
        return;
    }
    let mut iter = params.split(';');
    while let Some(part) = iter.next() {
        if part.contains(':') {
            apply_colon_extended_color(part, style);
            continue;
        }
        let code = if part.is_empty() {
            0u16
        } else {
            match part.parse::<u16>() {
                Ok(v) => v,
                Err(_) => continue,
            }
        };
        match code {
            0 => style.reset(),
            1 => style.bold = true,
            2 => style.dim = true,
            3 => style.italic = true,
            22 => {
                style.bold = false;
                style.dim = false;
            }
            23 => style.italic = false,
            30..=37 => {
                style.fg = CATPPUCCIN_ANSI_16.get(usize::from(code - 30)).copied();
            }
            39 => style.fg = None,
            40..=47 => {
                style.bg = CATPPUCCIN_ANSI_16.get(usize::from(code - 40)).copied();
            }
            49 => style.bg = None,
            90..=97 => {
                style.fg = CATPPUCCIN_ANSI_16.get(usize::from(code - 90 + 8)).copied();
            }
            100..=107 => {
                style.bg = CATPPUCCIN_ANSI_16.get(usize::from(code - 100 + 8)).copied();
            }
            38 | 48 => {
                let is_fg = code == 38;
                let Some(mode) = iter.next() else {
                    break;
                };
                let resolved = match mode {
                    "5" => parse_u8_param(iter.next()).map(ansi_color_256),
                    "2" => {
                        let r = parse_u8_param(iter.next());
                        let g = parse_u8_param(iter.next());
                        let b = parse_u8_param(iter.next());
                        match (r, g, b) {
                            (Some(r), Some(g), Some(b)) => Some(AnsiRgb::new(r, g, b)),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(color) = resolved {
                    if is_fg {
                        style.fg = Some(color);
                    } else {
                        style.bg = Some(color);
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
fn push_styled_char(line: &mut Vec<StyledSpan>, style: AnsiStyleState, ch: char) {
    if let Some(last) = line.last_mut()
        && last.fg == style.fg
        && last.bg == style.bg
        && last.bold == style.bold
        && last.dim == style.dim
        && last.italic == style.italic
    {
        last.text.push(ch);
        return;
    }
    let mut text = String::new();
    text.push(ch);
    line.push(StyledSpan {
        text,
        fg: style.fg,
        bg: style.bg,
        bold: style.bold,
        dim: style.dim,
        italic: style.italic,
    });
}

#[cfg(test)]
fn consume_osc_or_st_string<I: Iterator<Item = char>>(iter: &mut std::iter::Peekable<I>) {
    for _ in 0..MAX_OSC_SEQUENCE_CHARS {
        let Some(ch) = iter.next() else {
            break;
        };
        if ch == '\x07' {
            break;
        }
        if ch == '\x1b' && iter.peek().copied() == Some('\\') {
            let _ = iter.next();
            break;
        }
    }
}

/// Pure, panic-free ANSI SGR parser mapping standard 16-color, bright, 256-color,
/// and 24-bit RGB escapes plus bold/dim/italic/reset to Herdr's Catppuccin dark
/// terminal palette while safely stripping all non-SGR control and OSC sequences
/// (including OSC 7501).
#[cfg(test)]
#[must_use]
pub fn parse_ansi_styled_lines(raw: &str, max_lines: usize) -> Vec<Vec<StyledSpan>> {
    if max_lines == 0 {
        return Vec::new();
    }
    let mut lines: Vec<Vec<StyledSpan>> = Vec::new();
    let mut current_line: Vec<StyledSpan> = Vec::new();
    let mut style = AnsiStyleState::default();
    let mut chars = raw.chars().peekable();
    let mut saw_any = false;

    while let Some(ch) = chars.next() {
        match ch {
            '\n' => {
                lines.push(std::mem::take(&mut current_line));
                saw_any = false;
            }
            '\r' => {}
            '\t' => {
                saw_any = true;
                for _ in 0..4 {
                    push_styled_char(&mut current_line, style, ' ');
                }
            }
            '\x1b' => match chars.peek().copied() {
                Some('[') => {
                    let _ = chars.next();
                    let mut params = String::new();
                    let mut final_byte = None;
                    for _ in 0..MAX_CSI_SEQUENCE_CHARS {
                        let Some(c) = chars.next() else {
                            break;
                        };
                        let code = c as u32;
                        if (0x40..=0x7E).contains(&code) {
                            final_byte = Some(c);
                            break;
                        }
                        params.push(c);
                    }
                    if final_byte == Some('m') {
                        apply_sgr_params(&params, &mut style);
                    }
                }
                Some(']') => {
                    let _ = chars.next();
                    consume_osc_or_st_string(&mut chars);
                }
                Some('P' | 'X' | '^' | '_') => {
                    let _ = chars.next();
                    consume_osc_or_st_string(&mut chars);
                }
                Some('(' | ')' | '*' | '+') => {
                    let _ = chars.next();
                    let _ = chars.next();
                }
                Some(_) => {
                    let _ = chars.next();
                }
                None => {}
            },
            c if c.is_control() => {}
            printable => {
                saw_any = true;
                push_styled_char(&mut current_line, style, printable);
            }
        }
    }

    if saw_any || !current_line.is_empty() {
        lines.push(current_line);
    }

    let drop_count = lines.len().saturating_sub(max_lines);
    lines.into_iter().skip(drop_count).collect()
}

/// Classify a work item into its View 3 status badge label and semantic tone.
#[must_use]
pub fn classify_work_badge(w: &WorkRow, meta: Option<&WorkItemMeta>) -> (&'static str, SignalTone) {
    if w.blocked {
        ("BLK", SignalTone::Warning)
    } else if meta.is_some_and(|m| m.exhausted) {
        ("EXH", SignalTone::Danger)
    } else if w.interactive {
        ("INT", SignalTone::Success)
    } else {
        ("LAT", SignalTone::Queued)
    }
}

/// Summarize live View 3 Work Queue counts across all listed rows and server totals.
#[must_use]
pub fn summarize_work_queue(
    work: &[WorkRow],
    meta: &BTreeMap<String, WorkItemMeta>,
    summary: &WorkQueueSummary,
) -> WorkQueueCounts {
    let mut fleet_ready = 0usize;
    let mut lattice = 0usize;
    let mut exhausted = 0usize;
    let mut listed_blocked = 0usize;
    for w in work {
        let item_meta = meta.get(&work_meta_key(&w.repository, &w.title));
        match classify_work_badge(w, item_meta).0 {
            "BLK" => listed_blocked = listed_blocked.saturating_add(1),
            "EXH" => exhausted = exhausted.saturating_add(1),
            "INT" => fleet_ready = fleet_ready.saturating_add(1),
            _ => lattice = lattice.saturating_add(1),
        }
    }
    let blocked = listed_blocked.max(usize::try_from(summary.total_blocked).unwrap_or(0));
    let reported_total =
        usize::try_from(summary.total_ranked.saturating_add(summary.total_blocked))
            .unwrap_or(work.len());
    let total = work.len().max(reported_total);
    WorkQueueCounts {
        total,
        fleet_ready,
        lattice,
        exhausted,
        blocked,
        truncated: summary.truncated,
    }
}

/// Format concise, safely-bounded secondary metadata for a work item row.
#[must_use]
pub fn format_work_secondary_meta(w: &WorkRow, meta: Option<&WorkItemMeta>) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(m) = meta {
        if m.attempt_count > 0 || m.exhausted {
            if let Some(budget) = m.budget_attempts {
                parts.push(format!("{}/{budget} attempts", m.attempt_count));
            } else if m.attempt_count == 1 {
                parts.push("1 attempt".to_owned());
            } else {
                parts.push(format!("{} attempts", m.attempt_count));
            }
        }
        if !m.source_kind.is_empty() {
            parts.push(clean_inline_text(&m.source_kind));
        }
        if w.blocked && !m.blocked_reasons.is_empty() {
            parts.push(abbreviate_id(&m.blocked_reasons.join(", "), 88));
        } else if let Some(reason) = &m.deferral_reason {
            let cleaned = clean_inline_text(reason);
            if !cleaned.is_empty() {
                parts.push(abbreviate_id(&cleaned, 96));
            }
        } else if !m.permitted_paths.is_empty() {
            let preview: Vec<&str> = m
                .permitted_paths
                .iter()
                .take(3)
                .map(String::as_str)
                .collect();
            let suffix = if m.permitted_paths.len() > 3 {
                ", …"
            } else {
                ""
            };
            parts.push(abbreviate_id(
                &format!("paths: {}{suffix}", preview.join(", ")),
                88,
            ));
        }
    } else if !w.blocked && !w.interactive {
        parts.push("work does not permit interactive_agent; left for Lattice".to_owned());
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("  ·  "))
    }
}

/// Returns `true` when `filter` matches a work item's repository, title, status,
/// priority, dispatch target, deferral reason, source kind, or permitted paths.
#[must_use]
pub fn work_matches_filter(w: &WorkRow, meta: Option<&WorkItemMeta>, filter: &str) -> bool {
    let status = if w.blocked {
        "blocked blk"
    } else if meta.is_some_and(|m| m.exhausted) {
        "exhausted exh"
    } else if w.interactive {
        "interactive int fleet"
    } else {
        "lattice lat"
    };
    let prio = format!("p{}", w.priority);
    if matches_filter(filter, &w.repository)
        || matches_filter(filter, &w.title)
        || matches_filter(filter, status)
        || matches_filter(filter, &prio)
    {
        return true;
    }
    if let Some(m) = meta {
        return matches_filter(filter, &m.work_id)
            || matches_filter(filter, &m.dispatch_target)
            || matches_filter(filter, &m.source_kind)
            || m.requested_outcome
                .as_deref()
                .is_some_and(|outcome| matches_filter(filter, outcome))
            || m.sources.iter().any(|src| matches_filter(filter, src))
            || m.deferral_reason
                .as_deref()
                .is_some_and(|reason| matches_filter(filter, reason))
            || m.permitted_paths
                .iter()
                .any(|path| matches_filter(filter, path))
            || m.blocked_reasons
                .iter()
                .any(|reason| matches_filter(filter, reason));
    }
    false
}

/// Returns `true` when a work item matches the selected [`WorkStatusFilter`] pill.
#[must_use]
pub fn work_status_filter_matches(
    w: &WorkRow,
    meta: Option<&WorkItemMeta>,
    status_filter: WorkStatusFilter,
) -> bool {
    match status_filter {
        WorkStatusFilter::All => true,
        WorkStatusFilter::FleetReady => classify_work_badge(w, meta).0 == "INT",
        WorkStatusFilter::Exhausted => classify_work_badge(w, meta).0 == "EXH",
        WorkStatusFilter::Blocked => classify_work_badge(w, meta).0 == "BLK",
        WorkStatusFilter::Lattice => classify_work_badge(w, meta).0 == "LAT",
    }
}

/// Summarize unique repositories across listed work items, ordered by count descending
/// (then repository name ascending).
#[must_use]
pub fn summarize_work_repos(work: &[WorkRow]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for w in work {
        let repo = w.repository.trim();
        if repo.is_empty() {
            continue;
        }
        *counts.entry(repo.to_owned()).or_insert(0) += 1;
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

fn work_state_sort_rank(w: &WorkRow, meta: Option<&WorkItemMeta>) -> u8 {
    match classify_work_badge(w, meta).0 {
        "INT" => 0,
        "EXH" => 1,
        "BLK" => 2,
        _ => 3,
    }
}

/// Filter and sort queued work items using View 3 status pills, optional repository chip,
/// global text filter, and sort mode.
#[must_use]
pub fn filter_and_sort_work<'a>(
    work: &'a [WorkRow],
    meta: &BTreeMap<String, WorkItemMeta>,
    status_filter: WorkStatusFilter,
    repo_filter: Option<&str>,
    text_filter: &str,
    sort_mode: WorkSortMode,
) -> Vec<&'a WorkRow> {
    let repo_chip = repo_filter.map(str::trim).filter(|r| !r.is_empty());
    let mut filtered: Vec<&'a WorkRow> = work
        .iter()
        .filter(|w| {
            if let Some(repo) = repo_chip
                && w.repository != repo
            {
                return false;
            }
            let item_meta = meta.get(&work_meta_key(&w.repository, &w.title));
            work_status_filter_matches(w, item_meta, status_filter)
                && work_matches_filter(w, item_meta, text_filter)
        })
        .collect();

    filtered.sort_by(|left, right| {
        let left_meta = meta.get(&work_meta_key(&left.repository, &left.title));
        let right_meta = meta.get(&work_meta_key(&right.repository, &right.title));
        match sort_mode {
            WorkSortMode::Priority => right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.repository.cmp(&right.repository))
                .then_with(|| left.title.cmp(&right.title)),
            WorkSortMode::Repository => left
                .repository
                .cmp(&right.repository)
                .then_with(|| right.priority.cmp(&left.priority))
                .then_with(|| left.title.cmp(&right.title)),
            WorkSortMode::State => work_state_sort_rank(left, left_meta)
                .cmp(&work_state_sort_rank(right, right_meta))
                .then_with(|| right.priority.cmp(&left.priority))
                .then_with(|| left.repository.cmp(&right.repository))
                .then_with(|| left.title.cmp(&right.title)),
        }
    });
    filtered
}

#[cfg(test)]
fn serialize_wire_request<T: Serialize>(request: &T) -> Result<Value, String> {
    serde_json::to_value(request).map_err(|err| format!("serialize wire request: {err}"))
}

/// Validate the View 3 `+ ADMIT WORK` form against caller auth and enrolled projects,
/// minting a sealed [`PendingMutation::AdmitWork`].
pub fn validate_work_admit_form(
    auth: &CallerAuthContext<'_>,
    projects: &[ProjectRecordView],
    form: &WorkAdmitForm,
) -> Result<PendingMutation, String> {
    let title = clean_inline_text(&form.title);
    if title.is_empty() {
        return Err("Work title must not be empty.".to_owned());
    }
    let requested_outcome = form
        .requested_outcome
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect::<String>()
        .trim()
        .to_owned();
    if requested_outcome.is_empty() {
        return Err("Requested outcome / prompt must not be empty.".to_owned());
    }
    let priority = u16::from(WorkPriority::parse(&form.priority)?.get());
    let budget_attempts = AttemptBudget::parse(&form.budget_attempts)?.get();
    let permitted_paths: Vec<String> = form
        .permitted_paths
        .split(',')
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
        .collect();
    if permitted_paths.len() > MAX_WORK_PERMITTED_PATHS {
        return Err(format!(
            "At most {MAX_WORK_PERMITTED_PATHS} permitted paths are allowed."
        ));
    }
    let is_enrolled_dispatchable = project_is_dispatchable(projects, &form.repository);
    let witness = prove_work_admit(
        auth,
        &form.repository,
        is_enrolled_dispatchable,
        &title,
        priority,
        budget_attempts,
    )
    .map_err(|b| b.reason())?;
    Ok(PendingMutation::AdmitWork {
        witness,
        requested_outcome,
        permitted_paths,
        interactive: form.interactive,
    })
}

fn validate_work_id(raw: &str) -> Result<HexIdentity, String> {
    HexIdentity::parse(raw.trim())
}

fn parse_work_priority_u64(priority: u64) -> Result<WorkPriority, String> {
    let narrow = u16::try_from(priority).map_err(|_| {
        format!(
            "work priority {priority} must be within {}..={}",
            WorkPriority::MIN,
            WorkPriority::MAX
        )
    })?;
    WorkPriority::from_u16(narrow)
}

/// Build the typed [`WorkAdmitRequest`] for `POST /v1/work/admit`.
pub fn build_admit_work_request(
    repository: &str,
    title: &str,
    requested_outcome: &str,
    priority: u64,
    permitted_paths: &[String],
    interactive: bool,
    budget_attempts: u32,
) -> Result<WorkAdmitRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let title = clean_inline_text(title);
    if title.is_empty() {
        return Err("Work title must not be empty.".to_owned());
    }
    let requested_outcome = requested_outcome
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect::<String>()
        .trim()
        .to_owned();
    if requested_outcome.is_empty() {
        return Err("Requested outcome / prompt must not be empty.".to_owned());
    }
    let prio = parse_work_priority_u64(priority)?;
    let budget = AttemptBudget::new(budget_attempts)?;
    let cleaned_paths: Vec<String> = permitted_paths
        .iter()
        .map(|s| clean_inline_text(s))
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned_paths.len() > MAX_WORK_PERMITTED_PATHS {
        return Err(format!(
            "At most {MAX_WORK_PERMITTED_PATHS} permitted paths are allowed."
        ));
    }
    Ok(WorkAdmitRequest {
        repository: repo,
        title,
        requested_outcome,
        priority: prio,
        permitted_paths: cleaned_paths,
        interactive,
        budget_attempts: budget,
        tenant: None,
    })
}

/// Attach an optional validated [`TenantId`] to a [`WorkAdmitRequest`].
#[cfg(test)]
pub fn attach_tenant_to_work_request(
    mut req: WorkAdmitRequest,
    tenant: Option<&str>,
) -> Result<WorkAdmitRequest, String> {
    req.tenant = match tenant.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(TenantId::parse(raw)?),
        None => None,
    };
    Ok(req)
}

/// Build the JSON payload for `POST /v1/work/admit` from [`WorkAdmitRequest`].
#[cfg(test)]
pub fn build_admit_work_payload(
    repository: &str,
    title: &str,
    requested_outcome: &str,
    priority: u64,
    permitted_paths: &[String],
    interactive: bool,
    budget_attempts: u32,
) -> Result<Value, String> {
    let req = build_admit_work_request(
        repository,
        title,
        requested_outcome,
        priority,
        permitted_paths,
        interactive,
        budget_attempts,
    )?;
    serialize_wire_request(&req)
}

/// Build `(subpath, WorkPriorityRequest)` for `POST /v1/work/{work_id}/priority`
/// with optional CAS `expected_rv`.
pub fn build_reprioritize_work_typed_cas(
    work_id: &str,
    priority: u64,
    expected_rv: Option<u64>,
) -> Result<(String, WorkPriorityRequest), String> {
    let id = validate_work_id(work_id)?;
    let priority = parse_work_priority_u64(priority)?;
    Ok((
        format!("/work/{id}/priority"),
        WorkPriorityRequest {
            priority,
            expected_rv,
        },
    ))
}

/// Build `(subpath, WorkPriorityRequest)` for `POST /v1/work/{work_id}/priority`.
#[cfg(test)]
pub fn build_reprioritize_work_typed(
    work_id: &str,
    priority: u64,
) -> Result<(String, WorkPriorityRequest), String> {
    build_reprioritize_work_typed_cas(work_id, priority, None)
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/priority`.
#[cfg(test)]
pub fn build_reprioritize_work_request(
    work_id: &str,
    priority: u64,
) -> Result<(String, Value), String> {
    let (path, req) = build_reprioritize_work_typed(work_id, priority)?;
    Ok((path, serialize_wire_request(&req)?))
}

/// Build `(subpath, WorkResetBudgetRequest)` for `POST /v1/work/{work_id}/reset-budget`.
pub fn build_reset_work_budget_typed(
    work_id: &str,
    add_attempts: u32,
) -> Result<(String, WorkResetBudgetRequest), String> {
    let id = validate_work_id(work_id)?;
    let add_attempts = AttemptBudget::new(add_attempts)?;
    Ok((
        format!("/work/{id}/reset-budget"),
        WorkResetBudgetRequest { add_attempts },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/reset-budget`.
#[cfg(test)]
pub fn build_reset_work_budget_request(
    work_id: &str,
    add_attempts: u32,
) -> Result<(String, Value), String> {
    let (path, req) = build_reset_work_budget_typed(work_id, add_attempts)?;
    Ok((path, serialize_wire_request(&req)?))
}

/// Build `(subpath, WorkPromoteFleetRequest)` for `POST /v1/work/{work_id}/promote-fleet`.
pub fn build_promote_work_fleet_typed(
    work_id: &str,
    interactive: bool,
) -> Result<(String, WorkPromoteFleetRequest), String> {
    let id = validate_work_id(work_id)?;
    Ok((
        format!("/work/{id}/promote-fleet"),
        WorkPromoteFleetRequest {
            interactive,
            permitted_paths: None,
        },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/promote-fleet`.
#[cfg(test)]
pub fn build_promote_work_fleet_request(
    work_id: &str,
    interactive: bool,
) -> Result<(String, Value), String> {
    let (path, req) = build_promote_work_fleet_typed(work_id, interactive)?;
    Ok((path, serialize_wire_request(&req)?))
}

/// Build `(subpath, WorkCancelRequest)` for `POST /v1/work/{work_id}/cancel`.
pub fn build_cancel_work_typed(
    work_id: &str,
    reason: &str,
) -> Result<(String, WorkCancelRequest), String> {
    let id = validate_work_id(work_id)?;
    if reason.chars().any(|ch| ch.is_control() && ch != '\t') {
        return Err("cancel reason contains disallowed control characters".to_owned());
    }
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err("cancel reason must not be empty".to_owned());
    }
    if trimmed.len() > MAX_WORK_CANCEL_REASON_BYTES {
        return Err(format!(
            "cancel reason exceeds {MAX_WORK_CANCEL_REASON_BYTES} bytes"
        ));
    }
    Ok((
        format!("/work/{id}/cancel"),
        WorkCancelRequest {
            reason: trimmed.to_owned(),
        },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/cancel`.
#[cfg(test)]
pub fn build_cancel_work_request(work_id: &str, reason: &str) -> Result<(String, Value), String> {
    let (path, req) = build_cancel_work_typed(work_id, reason)?;
    Ok((path, serialize_wire_request(&req)?))
}

/// Build `(subpath, WindowSendTextRequest)` for `POST /v1/machines/{machine}/windows/{pane_id}/send`.
pub fn build_window_send_typed(
    machine: &str,
    pane_id: &str,
    text: &str,
) -> Result<(String, WindowSendTextRequest), String> {
    let (m, p, _) = validate_pane_capture_args(machine, pane_id, 1)?;
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("window send text contains disallowed control characters".to_owned());
    }
    if text.trim().is_empty() {
        return Err("window send text must not be empty".to_owned());
    }
    if text.len() > MAX_WINDOW_SEND_BYTES {
        return Err(format!(
            "window send text exceeds {MAX_WINDOW_SEND_BYTES} bytes"
        ));
    }
    Ok((
        format!("/machines/{m}/windows/{p}/send"),
        WindowSendTextRequest {
            text: text.to_owned(),
        },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/machines/{machine}/windows/{pane_id}/send`.
#[cfg(test)]
pub fn build_window_send_request(
    machine: &str,
    pane_id: &str,
    text: &str,
) -> Result<(String, Value), String> {
    let (path, req) = build_window_send_typed(machine, pane_id, text)?;
    Ok((path, serialize_wire_request(&req)?))
}

/// Build `(subpath, WindowSendKeysRequest)` for `POST /v1/machines/{machine}/windows/{pane_id}/keys`.
pub fn build_window_keys_typed(
    machine: &str,
    pane_id: &str,
    keys: &[String],
) -> Result<(String, WindowSendKeysRequest), String> {
    let (m, p, _) = validate_pane_capture_args(machine, pane_id, 1)?;
    if keys.is_empty() || keys.len() > MAX_WINDOW_KEYS {
        return Err(format!("keys must contain 1..={MAX_WINDOW_KEYS} entries"));
    }
    let mut cleaned = Vec::with_capacity(keys.len());
    for key in keys {
        let k = clean_inline_text(key);
        if k.is_empty() {
            return Err("window key entry must not be empty".to_owned());
        }
        cleaned.push(k);
    }
    Ok((
        format!("/machines/{m}/windows/{p}/keys"),
        WindowSendKeysRequest { keys: cleaned },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/machines/{machine}/windows/{pane_id}/keys`.
#[cfg(test)]
pub fn build_window_keys_request(
    machine: &str,
    pane_id: &str,
    keys: &[String],
) -> Result<(String, Value), String> {
    let (path, req) = build_window_keys_typed(machine, pane_id, keys)?;
    Ok((path, serialize_wire_request(&req)?))
}

/// Build `(subpath, payload)` for `POST /v1/machines/{machine}/windows/{pane_id}/interrupt`.
pub fn build_window_interrupt_request(
    machine: &str,
    pane_id: &str,
) -> Result<(String, Value), String> {
    let (m, p, _) = validate_pane_capture_args(machine, pane_id, 1)?;
    Ok((
        format!("/machines/{m}/windows/{p}/interrupt"),
        serde_json::json!({}),
    ))
}

/// Build typed [`MergeTrainPauseRequest`] for `POST /v1/merge-train/pause`.
#[must_use]
pub fn build_merge_train_pause_request(
    actor: Option<&str>,
    reason: Option<&str>,
) -> MergeTrainPauseRequest {
    MergeTrainPauseRequest {
        actor: actor.map(clean_inline_text).filter(|s| !s.is_empty()),
        reason: reason.map(clean_inline_text).filter(|s| !s.is_empty()),
    }
}

/// Build typed [`MergeTrainResumeRequest`] for `POST /v1/merge-train/resume`.
#[must_use]
pub fn build_merge_train_resume_request(actor: Option<&str>) -> MergeTrainResumeRequest {
    MergeTrainResumeRequest {
        actor: actor.map(clean_inline_text).filter(|s| !s.is_empty()),
    }
}

/// Build typed [`MergeTrainDequeueRequest`] for `POST /v1/merge-train/dequeue`.
#[must_use]
pub fn build_merge_train_dequeue_request(
    pr_number: u64,
    actor: Option<&str>,
    reason: Option<&str>,
) -> MergeTrainDequeueRequest {
    MergeTrainDequeueRequest {
        pr_number,
        actor: actor.map(clean_inline_text).filter(|s| !s.is_empty()),
        reason: reason.map(clean_inline_text).filter(|s| !s.is_empty()),
    }
}

/// Build typed [`MergeTrainFlushRequest`] for `POST /v1/merge-train/flush`.
#[must_use]
pub fn build_merge_train_flush_request(actor: Option<&str>) -> MergeTrainFlushRequest {
    MergeTrainFlushRequest {
        actor: actor.map(clean_inline_text).filter(|s| !s.is_empty()),
    }
}

fn validate_merge_train_ident(field: &str, raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err(format!("{field} must not contain control characters."));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_MERGE_TRAIN_IDENT_BYTES {
        return Err(format!(
            "{field} must be 1..={MAX_MERGE_TRAIN_IDENT_BYTES} bytes."
        ));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(format!("{field} must not contain whitespace."));
    }
    Ok(trimmed.to_owned())
}

fn validate_optional_merge_train_actor(actor: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = actor else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_control) || trimmed.len() > MAX_MERGE_TRAIN_IDENT_BYTES {
        return Err(format!(
            "Merge train actor must be <= {MAX_MERGE_TRAIN_IDENT_BYTES} bytes without control characters."
        ));
    }
    if trimmed.eq_ignore_ascii_case("anonymous")
        || trimmed.eq_ignore_ascii_case("anon")
        || trimmed.eq_ignore_ascii_case("unknown")
    {
        return Err("Merge train actor cannot be anonymous/unknown.".to_owned());
    }
    Ok(Some(trimmed.to_owned()))
}

/// Build validated JSON payload for `POST /v1/merge-train/reorder`.
pub fn build_merge_train_reorder_payload(
    pr_number: u64,
    new_position: usize,
    actor: Option<&str>,
) -> Result<Value, String> {
    if pr_number == 0 {
        return Err("PR number must be greater than zero.".to_owned());
    }
    if new_position == 0 {
        return Err("Queue position must be 1 or greater.".to_owned());
    }
    let validated_actor = validate_optional_merge_train_actor(actor)?;
    let mut obj = serde_json::Map::new();
    obj.insert("pr_number".to_owned(), serde_json::json!(pr_number));
    obj.insert("new_position".to_owned(), serde_json::json!(new_position));
    if let Some(a) = validated_actor {
        obj.insert("actor".to_owned(), Value::String(a));
    }
    Ok(Value::Object(obj))
}

/// Build validated JSON payload for `POST /v1/merge-train/enqueue`.
#[allow(clippy::too_many_arguments)]
pub fn build_merge_train_enqueue_payload(
    pr_number: u64,
    repository: &str,
    target_branch: &str,
    head_sha: &str,
    change_id: Option<&str>,
    author: &str,
    reviewed: bool,
    last_green_ms: Option<u64>,
    touched_paths: &[String],
    actor: Option<&str>,
) -> Result<Value, String> {
    if pr_number == 0 {
        return Err("PR number must be greater than zero.".to_owned());
    }
    let repo = validate_repo_slug(repository)?.into_inner();
    let branch = validate_merge_train_ident("Target branch", target_branch)?;
    if branch.eq_ignore_ascii_case("main") || branch.eq_ignore_ascii_case("master") {
        return Err(
            "Merge train is dev-only: enqueuing against 'main' or 'master' is forbidden."
                .to_owned(),
        );
    }
    let sha = validate_merge_train_ident("Head SHA", head_sha)?;
    if !(7..=64).contains(&sha.len()) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Head SHA must be 7..=64 hexadecimal characters.".to_owned());
    }
    let clean_author = validate_merge_train_ident("PR author", author)?;
    let clean_change_id = match change_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(validate_merge_train_ident("Change ID", raw)?),
        None => None,
    };
    let validated_actor = validate_optional_merge_train_actor(actor)?;
    let mut obj = serde_json::Map::new();
    obj.insert("pr_number".to_owned(), serde_json::json!(pr_number));
    obj.insert("repository".to_owned(), Value::String(repo));
    obj.insert("target_branch".to_owned(), Value::String(branch));
    obj.insert("head_sha".to_owned(), Value::String(sha));
    if let Some(cid) = clean_change_id {
        obj.insert("change_id".to_owned(), Value::String(cid));
    }
    obj.insert("author".to_owned(), Value::String(clean_author));
    if let Some(a) = validated_actor {
        obj.insert("actor".to_owned(), Value::String(a));
    }
    obj.insert("reviewed".to_owned(), Value::Bool(reviewed));
    if let Some(ts) = last_green_ms.filter(|&v| v > 0) {
        obj.insert("last_green_ms".to_owned(), serde_json::json!(ts));
    }
    let clean_paths: Vec<String> = touched_paths
        .iter()
        .map(|p| clean_inline_text(p))
        .filter(|p| !p.is_empty())
        .collect();
    if !clean_paths.is_empty() {
        obj.insert("touched_paths".to_owned(), serde_json::json!(clean_paths));
    }
    Ok(Value::Object(obj))
}

/// Validate the inline `+ ENQUEUE PR` drawer form against caller auth and live merge train
/// state, minting a sealed [`PendingMutation::MergeTrainEnqueue`].
pub fn validate_merge_train_enqueue_form(
    auth: &CallerAuthContext<'_>,
    mt: Option<&MergeTrainStatusView>,
    form: &MergeTrainEnqueueForm,
    actor: Option<&str>,
    now_ms: u64,
) -> Result<PendingMutation, String> {
    let pr_number = form
        .pr_number
        .trim()
        .trim_start_matches('#')
        .parse::<u64>()
        .map_err(|_| "Enter a valid positive PR number (e.g. 410).".to_owned())?;
    let touched_paths: Vec<String> = form
        .touched_paths
        .split([',', '\n'])
        .map(clean_inline_text)
        .filter(|p| !p.is_empty())
        .collect();
    let change_id = {
        let cleaned = clean_inline_text(&form.change_id);
        (!cleaned.is_empty()).then_some(cleaned)
    };
    let last_green_ms = (now_ms > 0).then_some(now_ms);
    let _ = build_merge_train_enqueue_payload(
        pr_number,
        &form.repository,
        &form.target_branch,
        &form.head_sha,
        change_id.as_deref(),
        &form.author,
        form.reviewed,
        last_green_ms,
        &touched_paths,
        actor,
    )?;
    let existing_prs: Vec<u64> = mt
        .map(|status| {
            let mut prs: Vec<u64> = project_merge_queue_rows(status)
                .into_iter()
                .map(|r| r.entry.pr_number)
                .collect();
            for &pr in &status.active_batch_prs {
                if !prs.contains(&pr) {
                    prs.push(pr);
                }
            }
            prs
        })
        .unwrap_or_default();
    let train_repository = mt.and_then(|s| s.repository.as_deref());
    let train_target_branch = mt
        .map(|s| s.target_branch.as_str())
        .filter(|s| !s.trim().is_empty());
    let witness = prove_merge_train_enqueue(
        auth,
        actor.unwrap_or(""),
        &MergeTrainEnqueueInput {
            pr_number,
            repository: &form.repository,
            target_branch: &form.target_branch,
            head_sha: &form.head_sha,
            reviewed: form.reviewed,
            train_repository,
            train_target_branch,
            existing_pr_numbers: &existing_prs,
            active_entry_count: existing_prs.len(),
            max_train_entries: MAX_MERGE_TRAIN_ENTRIES,
        },
    )
    .map_err(|b| b.reason())?;
    Ok(PendingMutation::MergeTrainEnqueue {
        witness,
        change_id,
        author: clean_inline_text(&form.author),
        last_green_ms,
        touched_paths,
    })
}

/// Validate a Tier-3 merge-train dequeue/eject reason (non-empty, bounded length).
pub fn normalize_merge_train_dequeue_reason(raw: &str) -> Result<String, String> {
    let cleaned = clean_inline_text(raw);
    if cleaned.is_empty() {
        return Err("Tier-3 safety: provide a non-empty reason before ejecting a PR.".to_owned());
    }
    if cleaned.chars().count() > MAX_MERGE_TRAIN_REASON_LEN {
        return Err(format!(
            "Eject reason exceeds {MAX_MERGE_TRAIN_REASON_LEN} characters."
        ));
    }
    Ok(cleaned)
}

/// Resolve the active caller actor label from `GET /v1/whoami` (never hardcodes a user).
#[must_use]
pub fn resolve_actor_label(whoami: Option<&CallerWhoamiDto>) -> Option<String> {
    let w = whoami?;
    let principal = clean_inline_text(&w.principal);
    if !principal.is_empty() {
        return Some(principal);
    }
    if let Some(login) = w
        .user_login
        .as_deref()
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
    {
        return Some(login);
    }
    let machine = clean_inline_text(&w.machine);
    (!machine.is_empty()).then_some(machine)
}

/// Resolve the target address passed to `hc attach [--observe] --history 500 <addr>`:
/// 1. Explicit non-empty `meta.terminal_id` if present
/// 2. Bare `pane_id` if `local_hostname == Some(machine)`
/// 3. `"{machine}/{pane_id}"` otherwise
#[must_use]
pub fn resolve_hc_target_address(
    machine: &str,
    local_hostname: Option<&str>,
    pane_id: &str,
    terminal_id: Option<&str>,
) -> String {
    if let Some(tid) = terminal_id.map(str::trim).filter(|s| !s.is_empty()) {
        return tid.to_owned();
    }
    let m = machine.trim();
    let p = pane_id.trim();
    if let Some(local) = local_hostname.map(str::trim).filter(|s| !s.is_empty())
        && (local == m || local.split('.').next() == m.split('.').next())
    {
        return p.to_owned();
    }
    if m.is_empty() {
        p.to_owned()
    } else {
        format!("{m}/{p}")
    }
}

/// Classify an Egglog verification receipt or error text into a semantic [`SignalTone`] and badge label.
#[must_use]
pub fn classify_egglog_output(output: &str) -> (SignalTone, &'static str) {
    if let Ok(val) = serde_json::from_str::<Value>(output) {
        let verdict = val
            .pointer("/receipt/verdict")
            .or_else(|| val.get("verdict"))
            .and_then(Value::as_str);
        if let Some(v) = verdict {
            if v.eq_ignore_ascii_case("verified") {
                return (SignalTone::Success, "VERIFIED");
            }
            if v.eq_ignore_ascii_case("counterexample") {
                return (SignalTone::Warning, "COUNTEREXAMPLE");
            }
        }
        if val.get("error").is_some() {
            return (SignalTone::Danger, "ERROR");
        }
        return (SignalTone::Info, "RECEIPT");
    }
    (SignalTone::Danger, "ERROR")
}

#[must_use]
pub fn matches_filter(filter: &str, haystack: &str) -> bool {
    fleet_snapshot::matches_filter(haystack, filter.trim())
}

fn extract_slot_totals(value: &Value) -> Vec<(u64, u64)> {
    value
        .get("machines")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter(|m| m.is_object())
                .map(|m| {
                    m.get("slots")
                        .and_then(Value::as_object)
                        .map(|slots| {
                            slots.values().fold((0u64, 0u64), |(f, c), entry| {
                                let ef = entry.get("free").and_then(Value::as_u64).unwrap_or(0);
                                let ec = entry.get("capacity").and_then(Value::as_u64).unwrap_or(0);
                                (f.saturating_add(ef), c.saturating_add(ec))
                            })
                        })
                        .unwrap_or((0, 0))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn clean_inline_text(raw: &str) -> String {
    raw.chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn short_rev(rev: &str) -> String {
    rev.chars()
        .filter(|ch| !ch.is_control())
        .take(SHORT_REV_CHARS)
        .collect()
}

/// Returns `true` when `key` is a canonical wire [`FinalizerKey`](kiln-core) name.
#[must_use]
pub fn is_valid_finalizer_key(key: &str) -> bool {
    VALID_FINALIZER_KEYS.contains(&key)
}

/// Validate and normalize an operator finalizer force-clear reason
/// (non-empty, single-line, no control chars, `<= MAX_FORCE_CLEAR_REASON_BYTES`).
pub fn normalize_force_clear_reason(raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err("force-clear reason must be single-line with no control characters".to_owned());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("force-clear reason must not be empty".to_owned());
    }
    if trimmed.len() > MAX_FORCE_CLEAR_REASON_BYTES {
        return Err(format!(
            "force-clear reason exceeds {MAX_FORCE_CLEAR_REASON_BYTES} bytes"
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate a finalizer, API token, or PR approval path identifier against
/// `kiln-fleet-core`'s exact grammar (`[A-Za-z0-9_-]{1,128}`).
#[must_use]
pub fn is_valid_finalizer_or_token_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_FINALIZER_OR_TOKEN_ID_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/machines/{name}/drain`.
pub fn build_drain_machine_request(
    machine: &str,
    draining: bool,
) -> Result<(String, Value), String> {
    let label = MachineLabel::parse(machine.trim())?;
    Ok((
        format!("/machines/{label}/drain"),
        serde_json::json!({
            "draining": draining,
            "reason": "kiln-cockpit-gui operator action",
        }),
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/machines/{name}/pause`.
pub fn build_pause_machine_request(machine: &str, reason: &str) -> Result<(String, Value), String> {
    let label = MachineLabel::parse(machine.trim())?;
    if reason.chars().any(char::is_control) {
        return Err("Pause reason must be single-line with no control characters.".to_owned());
    }
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err("Pause reason is required.".to_owned());
    }
    if trimmed.len() > MAX_MACHINE_REASON_BYTES {
        return Err(format!(
            "Pause reason exceeds {MAX_MACHINE_REASON_BYTES} bytes."
        ));
    }
    Ok((
        format!("/machines/{label}/pause"),
        serde_json::json!({ "reason": trimmed }),
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/machines/{name}/resume`.
pub fn build_resume_machine_request(machine: &str) -> Result<(String, Value), String> {
    let label = MachineLabel::parse(machine.trim())?;
    Ok((format!("/machines/{label}/resume"), serde_json::json!({})))
}

/// Build validated `(subpath, payload, renew_minutes)` for `POST {prefix}/claims/{id}/renew`.
pub fn build_renew_claim_request(
    identity: &str,
    fence: u64,
    scope: &str,
) -> Result<(String, Value, u64), String> {
    let id = HexIdentity::parse(identity.trim())?;
    let renew_minutes = claim_renew_minutes_for_scope(scope);
    Ok((
        format!("/claims/{id}/renew"),
        serde_json::json!({
            "fence": fence,
            "lease_minutes": renew_minutes,
        }),
        renew_minutes,
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/claims/{id}/release`.
pub fn build_release_claim_request(identity: &str, fence: u64) -> Result<(String, Value), String> {
    let id = HexIdentity::parse(identity.trim())?;
    Ok((
        format!("/claims/{id}/release"),
        serde_json::json!({
            "fence": fence,
            "note": "released from kiln-cockpit-gui",
        }),
    ))
}

/// Verify the `outcome` field returned by `POST /v1/claims/{id}/{renew,release}` on HTTP 200.
///
/// `kiln-fleet` may return HTTP `200 OK` with non-success `ClaimOutcome` variants (such as
/// `stale_fence`, `expired`, `not_found`, or `already_released`). Returns `Ok(())` only when
/// `outcome` matches `expected` (or when an older/minimal endpoint omits `outcome`).
pub fn check_claim_mutation_outcome(expected: &str, response: &Value) -> Result<(), String> {
    let Some(outcome) = response.get("outcome") else {
        return Ok(());
    };
    if outcome.as_str() == Some(expected) {
        return Ok(());
    }
    if let Some(tag) = outcome.as_str() {
        return Err(format!(
            "Claim mutation did not succeed (server outcome: {tag}). Reload latest claims and retry."
        ));
    }
    if let Some(obj) = outcome.as_object()
        && let Some((variant, detail)) = obj.iter().next()
    {
        return Err(format!(
            "Claim mutation rejected by coordinator ({variant}: {}). Reload latest claims and retry.",
            clean_inline_text(&detail.to_string())
        ));
    }
    Err(format!(
        "Claim mutation returned unexpected outcome: {}",
        clean_inline_text(&outcome.to_string())
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/attempts/{id}/prompt`.
pub fn build_attempt_prompt_request(
    attempt_id: &str,
    raw: &str,
) -> Result<(String, Value), String> {
    let id = HexIdentity::parse(attempt_id.trim())?;
    let payload = build_attempt_prompt_payload(raw)?;
    Ok((format!("/attempts/{id}/prompt"), payload))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/attempts/{id}/interrupt`.
pub fn build_attempt_interrupt_request(attempt_id: &str) -> Result<(String, Value), String> {
    let id = HexIdentity::parse(attempt_id.trim())?;
    Ok((
        format!("/attempts/{id}/interrupt"),
        serde_json::json!({ "reason": "kiln-cockpit-gui operator interrupt" }),
    ))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/tokens/{id}/revoke`.
pub fn build_revoke_token_request(token_id: &str) -> Result<(String, Value), String> {
    let id = token_id.trim();
    if !is_valid_finalizer_or_token_id(id) {
        return Err("Invalid token ID for revocation (expected [A-Za-z0-9_-]{1,128}).".to_owned());
    }
    Ok((format!("/tokens/{id}/revoke"), serde_json::json!({})))
}

/// Build validated `(subpath, payload)` for `POST {prefix}/approvals/{id}/approve`.
pub fn build_decide_pr_approval_request(
    approval_id: &str,
    expected_candidate_id: &str,
    approve: bool,
    reason: Option<&str>,
) -> Result<(String, Value), String> {
    let id = approval_id.trim();
    if !is_valid_finalizer_or_token_id(id) {
        return Err("Invalid PR approval ID (expected [A-Za-z0-9_-]{1,128}).".to_owned());
    }
    if expected_candidate_id.chars().any(char::is_control) {
        return Err("Expected candidate ID must not contain control characters.".to_owned());
    }
    let cand = expected_candidate_id.trim();
    if cand.is_empty() || cand.len() > MAX_FINALIZER_OR_TOKEN_ID_BYTES {
        return Err("Expected candidate ID is required.".to_owned());
    }
    let mut body = serde_json::json!({
        "expected_candidate_id": cand,
        "approve": approve,
    });
    if let Some(raw_reason) = reason {
        if raw_reason.chars().any(char::is_control) {
            return Err("Approval reason must not contain control characters.".to_owned());
        }
        let trimmed = raw_reason.trim();
        if !trimmed.is_empty()
            && let Some(map) = body.as_object_mut()
        {
            map.insert("reason".to_owned(), Value::String(trimmed.to_owned()));
        }
    }
    Ok((format!("/approvals/{id}/approve"), body))
}

/// Build validated JSON body for `POST {prefix}/config/reload`.
pub fn build_reload_config_payload(
    machine_slot: Option<&(String, u32)>,
    autonomous_reconcile: Option<bool>,
    auto_remediate: Option<bool>,
    reload_from_disk: bool,
) -> Result<Value, String> {
    let mut body = serde_json::Map::new();
    if reload_from_disk {
        body.insert("reload_from_disk".to_owned(), Value::Bool(true));
    }
    if let Some((machine, max_slots)) = machine_slot {
        let label = MachineLabel::parse(machine.trim())?;
        if *max_slots > MAX_MACHINE_SLOT_CAP {
            return Err(format!(
                "Machine slot cap {max_slots} exceeds MAX_MACHINE_SLOT_CAP ({MAX_MACHINE_SLOT_CAP})."
            ));
        }
        body.insert(
            "machine_slots".to_owned(),
            serde_json::json!([{ "machine": label.as_str(), "max_slots": max_slots }]),
        );
    }
    if let Some(enabled) = autonomous_reconcile {
        body.insert("autonomous_reconcile".to_owned(), Value::Bool(enabled));
    }
    if let Some(enabled) = auto_remediate {
        body.insert("auto_remediate".to_owned(), Value::Bool(enabled));
    }
    Ok(Value::Object(body))
}

/// Build validated JSON body for `POST {prefix}/remediate/apply`.
pub fn build_remediate_apply_payload(
    repository: &str,
    branch: &str,
    revision: &str,
    candidate_id: &str,
    gate_name: &str,
    error_summary: &str,
) -> Result<Value, String> {
    let repo = validate_repo_slug(repository)?.into_inner();
    let branch_clean = clean_inline_text(branch);
    if branch_clean.is_empty() {
        return Err("Remediation branch must not be empty.".to_owned());
    }
    let rev_clean = clean_inline_text(revision);
    if rev_clean.is_empty() {
        return Err("Remediation revision must not be empty.".to_owned());
    }
    let cand_clean = clean_inline_text(candidate_id);
    if cand_clean.is_empty() {
        return Err("Remediation candidate_id must not be empty.".to_owned());
    }
    let summary_clean = clean_inline_text(error_summary);
    if summary_clean.is_empty() {
        return Err("Remediation error_summary must not be empty.".to_owned());
    }
    let gate_clean = clean_inline_text(gate_name);
    let source = if gate_clean.is_empty() {
        serde_json::json!({ "kind": "nix_eval" })
    } else {
        serde_json::json!({ "kind": "check_gate", "gate_name": gate_clean })
    };
    Ok(serde_json::json!({
        "report": {
            "repository": repo,
            "branch": branch_clean,
            "revision": rev_clean,
            "candidate_id": cand_clean,
            "source": source,
            "error_summary": summary_clean,
        }
    }))
}

/// Build the validated subpath and JSON payload for `POST {prefix}/finalizers/{id}/force-clear`.
pub fn build_force_clear_request(
    attempt_id: &str,
    key: &str,
    reason: &str,
) -> Result<(String, Value), String> {
    let attempt = attempt_id.trim();
    if !is_valid_finalizer_or_token_id(attempt) {
        return Err("invalid attempt id for finalizer force-clear".to_owned());
    }
    let normalized_key = key.trim();
    if !is_valid_finalizer_key(normalized_key) {
        return Err(format!("unsupported finalizer key '{normalized_key}'"));
    }
    let normalized_reason = normalize_force_clear_reason(reason)?;
    Ok((
        format!("/finalizers/{attempt}/force-clear"),
        serde_json::json!({
            "key": normalized_key,
            "reason": normalized_reason,
        }),
    ))
}

/// Collect the ordered, deduplicated finalizer keys eligible for operator force-clear
/// on a `terminating` or `finalizer_stuck` finalizer row (rejecting `running` and `terminal`).
#[must_use]
pub fn finalizer_clearable_keys(
    fin: &FinalizerRow,
    pending_keys_map: &BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let phase = fin.phase.trim().to_ascii_lowercase();
    if !matches!(phase.as_str(), "terminating" | "finalizer_stuck") {
        return Vec::new();
    }
    let mut keys = Vec::new();
    if let Some(stuck) = fin.stuck_key.as_deref()
        && is_valid_finalizer_key(stuck)
    {
        keys.push(stuck.to_owned());
    }
    if let Some(pending) = pending_keys_map.get(&fin.attempt) {
        for key in pending {
            if is_valid_finalizer_key(key) && !keys.iter().any(|existing| existing == key) {
                keys.push(key.clone());
            }
        }
    }
    keys
}

/// Extract normalized `/status/conditions` entries from a drift or machine JSON object.
#[must_use]
pub fn parse_machine_conditions_from_entry(entry: &Value) -> Vec<MachineConditionSummary> {
    let raw_conditions = entry
        .pointer("/status/conditions")
        .or_else(|| entry.get("conditions"))
        .and_then(Value::as_array);
    let Some(rows) = raw_conditions else {
        return Vec::new();
    };
    rows.iter()
        .take(MAX_CONDITIONS_PER_MACHINE)
        .filter_map(|cond| {
            let obj = cond.as_object()?;
            let kind = obj
                .get("kind")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())?;
            let status = obj
                .get("status")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())?;
            let observed_generation = obj.get("observed_generation").and_then(Value::as_u64);
            let reason = obj
                .get("reason")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .unwrap_or_default();
            Some(MachineConditionSummary {
                kind,
                status,
                observed_generation,
                reason,
            })
        })
        .collect()
}

fn parse_drift_detail(
    drift_state: Option<&str>,
    drift_obj: Option<&serde_json::Map<String, Value>>,
) -> Option<String> {
    match (drift_state, drift_obj) {
        (Some("in_sync"), Some(d)) => {
            let rev = d.get("rev").and_then(Value::as_str).map(short_rev);
            let generation = d.get("generation").and_then(Value::as_u64);
            match (rev, generation) {
                (Some(r), Some(g)) if !r.is_empty() => Some(format!("rev {r} gen {g}")),
                (Some(r), None) if !r.is_empty() => Some(format!("rev {r}")),
                _ => None,
            }
        }
        (Some("drifted"), Some(d)) => {
            let exp_rev = d
                .get("expected_rev")
                .and_then(Value::as_str)
                .map(short_rev)
                .filter(|s| !s.is_empty());
            let obs_rev = d
                .get("observed_rev")
                .and_then(Value::as_str)
                .map(short_rev)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "none".to_owned());
            let exp_gen = d.get("expected_generation").and_then(Value::as_u64);
            let obs_gen = d.get("observed_generation").and_then(Value::as_u64);
            match (exp_rev, obs_gen, exp_gen) {
                (Some(exp), Some(og), Some(eg)) => {
                    Some(format!("rev {obs_rev}->{exp} gen {og}/{eg}"))
                }
                (Some(exp), _, _) => Some(format!("rev {obs_rev}->{exp}")),
                (None, Some(og), Some(eg)) => Some(format!("gen {og}/{eg}")),
                _ => None,
            }
        }
        (Some("degraded" | "unknown"), Some(d)) => d
            .get("reason")
            .and_then(Value::as_str)
            .map(clean_inline_text)
            .filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// Format a compact badge label for one machine condition (e.g. `READY=T`, `SYNCED=F`).
#[must_use]
pub fn format_condition_badge_label(cond: &MachineConditionSummary) -> String {
    let short_status = match cond.status.to_ascii_lowercase().as_str() {
        "true" => "T".to_owned(),
        "false" => "F".to_owned(),
        "unknown" => "?".to_owned(),
        other => other.to_uppercase(),
    };
    format!("{}={short_status}", cond.kind.to_uppercase())
}

/// Map a machine condition to its semantic [`SignalTone`].
/// Note that `degraded=true` is `Danger` and `degraded=false` is `Success`.
#[must_use]
pub fn condition_signal_tone(cond: &MachineConditionSummary) -> SignalTone {
    let status = cond.status.to_ascii_lowercase();
    if cond.kind.eq_ignore_ascii_case("degraded") {
        match status.as_str() {
            "true" => SignalTone::Danger,
            "false" => SignalTone::Success,
            _ => SignalTone::Queued,
        }
    } else {
        match status.as_str() {
            "true" => SignalTone::Success,
            "false" if cond.kind.eq_ignore_ascii_case("synced") => SignalTone::Warning,
            "false" => SignalTone::Danger,
            _ => SignalTone::Queued,
        }
    }
}

/// Format a human-readable single-line condition summary for a machine.
#[must_use]
pub fn format_machine_conditions_summary(conditions: &[MachineConditionSummary]) -> String {
    if conditions.is_empty() {
        return String::new();
    }
    conditions
        .iter()
        .map(|cond| {
            let show_reason = !cond.reason.is_empty()
                && (!cond.status.eq_ignore_ascii_case("true")
                    || cond.kind.eq_ignore_ascii_case("degraded"));
            if show_reason {
                format!("{}={} ({})", cond.kind, cond.status, cond.reason)
            } else {
                format!("{}={}", cond.kind, cond.status)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns `true` when `filter` matches any machine field, drift detail, pause, or condition.
#[must_use]
pub fn machine_matches_filter(m: &MachineRow, filter: &str) -> bool {
    matches_filter(filter, &m.name)
        || matches_filter(filter, &m.health)
        || m.drift_state
            .as_deref()
            .is_some_and(|d| matches_filter(filter, d))
        || m.drift_detail
            .as_deref()
            .is_some_and(|d| matches_filter(filter, d))
        || m.pause_reason
            .as_deref()
            .is_some_and(|r| matches_filter(filter, r))
        || m.conditions.iter().any(|c| {
            matches_filter(filter, &c.kind)
                || matches_filter(filter, &c.status)
                || matches_filter(filter, &c.reason)
        })
}

fn machine_rows_from_snapshots(
    snapshots: Vec<fleet_snapshot::MachineSnapshot>,
    slot_rows: &[(u64, u64)],
) -> Vec<MachineRow> {
    snapshots
        .into_iter()
        .enumerate()
        .map(|(idx, s)| {
            let (free_slots, cap_slots) = slot_rows.get(idx).copied().unwrap_or((0, 0));
            MachineRow {
                name: s.name,
                health: s.health,
                draining: s.draining,
                cpu_pct: s.cpu_pct,
                mem_pct: s.mem_pct,
                gpu_pct: s.gpu_pct,
                overloaded: s.overloaded,
                free_slots,
                cap_slots,
                drift_state: s.drift_state,
                drift_detail: None,
                conditions: Vec::new(),
                pause_reason: s.pause_reason,
                taint_count: s.taint_count,
            }
        })
        .collect()
}

fn parse_finalizer_pending_keys_map(value: &Value) -> BTreeMap<String, Vec<String>> {
    let Some(map) = value.get("finalizers").and_then(Value::as_object) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (attempt, state) in map {
        let keys: Vec<String> = state
            .get("pending")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| is_valid_finalizer_key(s))
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if !keys.is_empty() {
            out.insert(attempt.clone(), keys);
        }
    }
    out
}

#[must_use]
pub fn parse_machines_json(value: &Value) -> Vec<MachineRow> {
    let snapshots = fleet_snapshot::parse_machines_json(&value.to_string());
    let slot_rows = extract_slot_totals(value);
    let mut rows = machine_rows_from_snapshots(snapshots, &slot_rows);
    if let Some(raw_machines) = value.get("machines").and_then(Value::as_array) {
        for (row, raw) in rows
            .iter_mut()
            .zip(raw_machines.iter().filter(|v| v.is_object()))
        {
            row.conditions = parse_machine_conditions_from_entry(raw);
            let drift_obj = raw.get("drift").and_then(Value::as_object);
            row.drift_detail = parse_drift_detail(row.drift_state.as_deref(), drift_obj);
        }
    }
    rows
}

/// Parse a unified `/v1/snapshot` (or `/api/fleet/snapshot`) JSON response via
/// [`fleet_snapshot::parse_unified_snapshot_json`] and enrich slots, attempts,
/// scheduling fallback fields, drift conditions, finalizer keys, and dispatch state.
#[must_use]
pub fn parse_snapshot_json(raw: &str, observed_at_ms: u64) -> Option<CockpitSnapshot> {
    let base = fleet_snapshot::parse_unified_snapshot_json(raw, observed_at_ms)?;
    let value: Value = serde_json::from_str(raw).ok()?;
    let slot_rows = value
        .get("machines")
        .map(extract_slot_totals)
        .unwrap_or_default();
    let mut machines = machine_rows_from_snapshots(base.machines, &slot_rows);

    let drift_map = value.get("drift").and_then(Value::as_object);
    let raw_machines_by_name: BTreeMap<&str, &Value> = value
        .pointer("/machines/machines")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let name = entry.get("machine").and_then(Value::as_str)?;
                    Some((name, entry))
                })
                .collect()
        })
        .unwrap_or_default();

    for m in &mut machines {
        let entry = drift_map
            .and_then(|map| map.get(&m.name))
            .or_else(|| raw_machines_by_name.get(m.name.as_str()).copied());
        if let Some(entry) = entry {
            let drift_obj = entry.get("drift").and_then(Value::as_object);
            if m.drift_state.is_none() {
                m.drift_state = drift_obj
                    .and_then(|d| d.get("state"))
                    .and_then(Value::as_str)
                    .map(clean_inline_text)
                    .filter(|s| !s.is_empty());
            }
            m.drift_detail = parse_drift_detail(m.drift_state.as_deref(), drift_obj);
            m.conditions = parse_machine_conditions_from_entry(entry);
        }
    }

    if let Some(scheduling) = value.get("scheduling") {
        let pauses = scheduling.get("pauses").and_then(Value::as_object);
        let taints = scheduling.get("taints").and_then(Value::as_object);
        for m in &mut machines {
            if m.pause_reason.is_none()
                && let Some(reason) = pauses
                    .and_then(|map| map.get(&m.name))
                    .and_then(|c| c.get("Paused"))
                    .and_then(|c| c.get("reason"))
                    .and_then(Value::as_str)
            {
                m.pause_reason = Some(reason.to_owned());
            }
            if m.taint_count == 0
                && let Some(count) = taints
                    .and_then(|map| map.get(&m.name))
                    .and_then(Value::as_array)
                    .map(Vec::len)
            {
                m.taint_count = count;
            }
        }
    }

    let attempts = value
        .get("attempts")
        .map(parse_attempts_json)
        .unwrap_or_default();
    let finalizer_pending_keys = parse_finalizer_pending_keys_map(&value);
    let tokens = value
        .get("tokens")
        .map(|raw_tokens| {
            if raw_tokens.is_array() {
                parse_tokens_json(&serde_json::json!({ "tokens": raw_tokens }))
            } else {
                parse_tokens_json(raw_tokens)
            }
        })
        .unwrap_or_default();
    let approvals = value
        .get("approvals")
        .map(|raw_approvals| {
            if raw_approvals.is_array() {
                parse_approvals_json(&serde_json::json!({ "approvals": raw_approvals }))
            } else {
                parse_approvals_json(raw_approvals)
            }
        })
        .unwrap_or_default();
    let dispatch_state = value
        .get("dispatch_state")
        .or_else(|| value.pointer("/dispatch/state"))
        .and_then(Value::as_str)
        .map_or(base.dispatch_state, ToOwned::to_owned);

    let (mut work_meta, work_summary) = value
        .get("work")
        .map(parse_work_meta_and_summary)
        .unwrap_or_default();
    enrich_work_meta_with_fallbacks(
        &base.work,
        &mut work_meta,
        value.get("attempts"),
        value.get("dispatch"),
    );

    let merge_train = value
        .get("merge_train")
        .and_then(parse_merge_train_status_json);

    let projects = value
        .get("projects")
        .map(|raw_projects| {
            if raw_projects.is_array() {
                parse_projects_json(&serde_json::json!({ "projects": raw_projects }))
            } else {
                parse_projects_json(raw_projects)
            }
        })
        .unwrap_or_default();

    let cairn_changes = value
        .get("cairn_changes")
        .or_else(|| value.get("cairn"))
        .map(|raw_changes| {
            if raw_changes.is_array() {
                parse_cairn_changes_json(&serde_json::json!({ "changes": raw_changes }))
            } else {
                parse_cairn_changes_json(raw_changes)
            }
        })
        .unwrap_or_default();

    let mut claims = base.claims;
    if let Some(raw_claims) = value.get("claims") {
        enrich_claim_scopes(&mut claims, raw_claims);
    }
    let claim_meta = value
        .get("claims")
        .map(parse_claim_meta_json)
        .unwrap_or_default();
    let slurm_status = value.get("slurm").and_then(parse_slurm_status_json);

    Some(CockpitSnapshot {
        machines,
        claims,
        claim_meta,
        work: base.work,
        work_meta,
        work_summary,
        attempts,
        panes: base.panes,
        pane_meta: BTreeMap::new(),
        dispatch_state,
        error: base.error,
        observed_at_ms: base.observed_at_ms,
        head_rv: base.head_rv,
        finalizers: base.finalizers,
        finalizer_pending_keys,
        reconcile_plan: None,
        tokens,
        approvals,
        merge_train,
        workload_identity: None,
        projects,
        cairn_changes,
        whoami: None,
        fairness: None,
        presence: Vec::new(),
        slurm_status,
        hc_connections: Vec::new(),
        hc_connections_rv: 0,
    })
}

/// Parse a `GET /v1/watch?since=<rv>` JSON response, preserving `Bookmark` `rv`
/// cursors, incremental `payload_json` delta frames, and `410` `resync_required`.
#[must_use]
pub fn parse_watch_poll_batch(raw: &str) -> Option<WatchPollBatch> {
    let value: Value = serde_json::from_str(raw).ok()?;
    if matches!(
        value.get("code").and_then(Value::as_str),
        Some("resync_required" | "fleet_watch_cursor_ahead")
    ) {
        let head_rv = value
            .get("current_head_rv")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        return Some(WatchPollBatch {
            head_rv,
            bookmark_rv: 0,
            events: Vec::new(),
            resync_required: true,
        });
    }
    let head_rv = value.get("head_rv").and_then(Value::as_u64)?;
    let mut bookmark_rv = value
        .pointer("/bookmark/rv")
        .and_then(Value::as_u64)
        .unwrap_or(head_rv);
    let mut events = Vec::new();
    if let Some(raw_events) = value.get("events") {
        let arr = raw_events.as_array()?;
        if arr.len() > MAX_WATCH_EVENTS_PER_BATCH {
            return None;
        }
        for item in arr {
            let rv = item.get("rv").and_then(Value::as_u64)?;
            let kind = item.get("kind").and_then(Value::as_str)?.to_owned();
            let resource = item.get("resource").and_then(Value::as_str)?.to_owned();
            let key = item.get("key").and_then(Value::as_str)?.to_owned();
            let payload_json = match item.get("payload_json") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(_) => return None,
            };
            if kind == "bookmark" || resource == "bookmark" {
                bookmark_rv = bookmark_rv.max(rv);
            }
            events.push(WatchEventFrame {
                rv,
                kind,
                resource,
                key,
                payload_json,
            });
        }
    }
    Some(WatchPollBatch {
        head_rv,
        bookmark_rv,
        events,
        resync_required: false,
    })
}

fn parse_claim_row_from_value(value: &Value, fallback_key: &str) -> Option<ClaimRow> {
    if !value.is_object() {
        return None;
    }
    let identity = value
        .get("identity")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_key)
        .to_owned();
    if identity.is_empty() {
        return None;
    }
    let target = value
        .pointer("/scope/target/repository")
        .or_else(|| value.pointer("/scope/target/machine"))
        .and_then(Value::as_str)
        .unwrap_or("scope");
    let scope = match value.pointer("/scope/path") {
        Some(Value::String(s)) if s == "whole" => format!("{target} ."),
        Some(Value::String(s)) if !s.is_empty() => format!("{target} {s}"),
        Some(Value::Object(map)) => match map.get("path").and_then(Value::as_str) {
            Some(p) if !p.is_empty() => format!("{target} {p}"),
            _ => target.to_owned(),
        },
        _ => target.to_owned(),
    };
    let tool = value
        .pointer("/holder/tool")
        .and_then(Value::as_str)
        .unwrap_or("agent");
    let host = value
        .pointer("/holder/host")
        .and_then(Value::as_str)
        .unwrap_or("host");
    let fence = value.get("fence").and_then(Value::as_u64).unwrap_or(0);
    let purpose = value
        .get("purpose")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let expires_ms = value.get("expires_ms").and_then(Value::as_u64);
    let state = value
        .get("state")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    Some(ClaimRow {
        identity,
        scope,
        holder: format!("{tool}@{host}"),
        fence,
        purpose,
        expires_ms,
        state,
    })
}

fn parse_finalizer_row_from_value(
    attempt: &str,
    value: &Value,
) -> Option<(FinalizerRow, Vec<String>)> {
    let phase_obj = value.get("phase")?;
    let phase = phase_obj
        .get("phase")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_owned();
    let pending_keys: Vec<String> = value
        .get("pending")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| is_valid_finalizer_key(s))
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let pending_count = value
        .get("pending")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let stuck_key = phase_obj
        .get("stuck_key")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let last_error = phase_obj
        .get("last_error")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    Some((
        FinalizerRow {
            attempt: attempt.to_owned(),
            phase,
            pending_count,
            stuck_key,
            last_error,
        },
        pending_keys,
    ))
}

fn apply_claim_delta(snapshot: &mut CockpitSnapshot, ev: &WatchEventFrame) -> Result<(), String> {
    match ev.kind.as_str() {
        "deleted" => {
            snapshot.claims.retain(|c| c.identity != ev.key);
            snapshot.claim_meta.remove(&ev.key);
            Ok(())
        }
        "added" | "modified" => {
            let raw = ev
                .payload_json
                .as_deref()
                .ok_or_else(|| "claim delta missing payload_json".to_owned())?;
            let val: Value = serde_json::from_str(raw)
                .map_err(|_| "claim delta invalid payload_json".to_owned())?;
            // If a modified claim event carries a non-open state (released/expired),
            // remove it from live claims rather than keeping a dead claim active.
            if let Some(state_val) = val.get("state")
                && state_val.as_str() != Some("open")
            {
                let id = val
                    .get("identity")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&ev.key);
                snapshot.claims.retain(|c| c.identity != id);
                snapshot.claim_meta.remove(id);
                return Ok(());
            }
            let row = parse_claim_row_from_value(&val, &ev.key)
                .ok_or_else(|| "claim delta malformed".to_owned())?;
            if let Some(meta) = parse_claim_item_meta_from_value(&val) {
                snapshot.claim_meta.insert(row.identity.clone(), meta);
            }
            if let Some(existing) = snapshot
                .claims
                .iter_mut()
                .find(|c| c.identity == row.identity)
            {
                *existing = row;
            } else {
                snapshot.claims.push(row);
            }
            Ok(())
        }
        other => Err(format!("unsupported claim watch kind '{other}'")),
    }
}

fn apply_machine_drift_delta(
    snapshot: &mut CockpitSnapshot,
    ev: &WatchEventFrame,
) -> Result<(), String> {
    let raw = ev
        .payload_json
        .as_deref()
        .ok_or_else(|| "machine_drift delta missing payload_json".to_owned())?;
    let val: Value = serde_json::from_str(raw)
        .map_err(|_| "machine_drift delta invalid payload_json".to_owned())?;
    let Some(drift_obj) = val.get("drift").and_then(Value::as_object) else {
        return Err(
            "machine spec changed; full resync required for drift classification".to_owned(),
        );
    };
    let drift_state = drift_obj
        .get("state")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    let drift_detail = parse_drift_detail(drift_state.as_deref(), Some(drift_obj));
    let conditions = parse_machine_conditions_from_entry(&val);
    let machine = snapshot
        .machines
        .iter_mut()
        .find(|m| m.name == ev.key)
        .ok_or_else(|| format!("unknown machine '{}' in drift delta", ev.key))?;
    machine.drift_state = drift_state;
    machine.drift_detail = drift_detail;
    machine.conditions = conditions;
    Ok(())
}

fn apply_machine_scheduling_delta(
    snapshot: &mut CockpitSnapshot,
    ev: &WatchEventFrame,
) -> Result<(), String> {
    let raw = ev
        .payload_json
        .as_deref()
        .ok_or_else(|| "machine_scheduling delta missing payload_json".to_owned())?;
    let val: Value = serde_json::from_str(raw)
        .map_err(|_| "machine_scheduling delta invalid payload_json".to_owned())?;
    let machine = snapshot
        .machines
        .iter_mut()
        .find(|m| m.name == ev.key)
        .ok_or_else(|| format!("unknown machine '{}' in scheduling delta", ev.key))?;
    if val.as_str() == Some("Active") {
        let was_paused = machine.pause_reason.is_some();
        machine.pause_reason = None;
        if was_paused {
            machine.draining = false;
        }
        return Ok(());
    }
    if let Some(reason) = val.pointer("/Paused/reason").and_then(Value::as_str) {
        machine.pause_reason = Some(clean_inline_text(reason));
        machine.draining = true;
        return Ok(());
    }
    if let Some(taints) = val.as_array() {
        machine.taint_count = taints.len();
        return Ok(());
    }
    Err("unrecognized machine_scheduling payload".to_owned())
}

fn apply_finalizer_delta(
    snapshot: &mut CockpitSnapshot,
    ev: &WatchEventFrame,
) -> Result<(), String> {
    match ev.kind.as_str() {
        "deleted" => {
            snapshot.finalizers.retain(|f| f.attempt != ev.key);
            snapshot.finalizer_pending_keys.remove(&ev.key);
            Ok(())
        }
        "added" | "modified" => {
            let raw = ev
                .payload_json
                .as_deref()
                .ok_or_else(|| "finalizer delta missing payload_json".to_owned())?;
            let val: Value = serde_json::from_str(raw)
                .map_err(|_| "finalizer delta invalid payload_json".to_owned())?;
            let (row, pending_keys) = parse_finalizer_row_from_value(&ev.key, &val)
                .ok_or_else(|| "finalizer delta malformed".to_owned())?;
            if pending_keys.is_empty() {
                snapshot.finalizer_pending_keys.remove(&row.attempt);
            } else {
                snapshot
                    .finalizer_pending_keys
                    .insert(row.attempt.clone(), pending_keys);
            }
            if let Some(existing) = snapshot
                .finalizers
                .iter_mut()
                .find(|f| f.attempt == row.attempt)
            {
                *existing = row;
            } else {
                snapshot.finalizers.push(row);
            }
            Ok(())
        }
        other => Err(format!("unsupported finalizer watch kind '{other}'")),
    }
}

/// Pure, atomic in-place incremental watch-delta applier for `kiln-cockpit-gui`.
///
/// Applies supported deltas (`claim`, `machine_drift`, `machine_scheduling`,
/// `finalizer`, `disruption_budget`) and advances `last_rv` on `Bookmark` and
/// every event without re-fetching `/v1/snapshot`. Leaves `snapshot` untouched
/// and returns [`DeltaApplyOutcome::FullResyncRequired`] on `410`
/// `resync_required`, RV regression/reordering, or events requiring full resync.
#[must_use]
pub fn apply_watch_batch(
    snapshot: &mut CockpitSnapshot,
    last_rv: u64,
    batch: &WatchPollBatch,
    observed_at_ms: u64,
) -> DeltaApplyOutcome {
    if batch.resync_required {
        return DeltaApplyOutcome::FullResyncRequired {
            reason: "410 resync_required".to_owned(),
        };
    }
    if batch.head_rv < last_rv {
        return DeltaApplyOutcome::FullResyncRequired {
            reason: format!(
                "watch head_rv {} regressed below last_rv {}",
                batch.head_rv, last_rv
            ),
        };
    }

    let mut next_snapshot = snapshot.clone();
    let mut cursor_rv = last_rv;
    let mut deltas_applied = 0usize;
    let mut bookmark_updated = false;

    for ev in &batch.events {
        let is_bookmark = ev.kind == "bookmark" || ev.resource == "bookmark";
        if ev.rv < cursor_rv {
            return DeltaApplyOutcome::FullResyncRequired {
                reason: format!("non-monotonic watch event rv {} < {}", ev.rv, cursor_rv),
            };
        }
        if is_bookmark {
            if ev.rv > cursor_rv {
                cursor_rv = ev.rv;
                bookmark_updated = true;
            }
            continue;
        }
        if ev.rv <= cursor_rv {
            return DeltaApplyOutcome::FullResyncRequired {
                reason: format!(
                    "replayed or duplicate watch event rv {} <= {}",
                    ev.rv, cursor_rv
                ),
            };
        }
        let step = match ev.resource.as_str() {
            "claim" => apply_claim_delta(&mut next_snapshot, ev),
            "machine_drift" => apply_machine_drift_delta(&mut next_snapshot, ev),
            "machine_scheduling" => apply_machine_scheduling_delta(&mut next_snapshot, ev),
            "finalizer" => apply_finalizer_delta(&mut next_snapshot, ev),
            "disruption_budget" => Ok(()),
            other => Err(format!("watch resource '{other}' requires full resync")),
        };
        if let Err(reason) = step {
            return DeltaApplyOutcome::FullResyncRequired { reason };
        }
        cursor_rv = cursor_rv.max(ev.rv);
        deltas_applied = deltas_applied.saturating_add(1);
    }

    let next_rv = cursor_rv.max(batch.bookmark_rv).max(batch.head_rv);
    if next_rv > last_rv {
        bookmark_updated = true;
    }
    next_snapshot.head_rv = next_rv;
    next_snapshot.observed_at_ms = observed_at_ms;
    next_snapshot.error = None;
    *snapshot = next_snapshot;

    DeltaApplyOutcome::Applied {
        cursor_rv: next_rv,
        deltas_applied,
        bookmark_updated,
    }
}

fn format_halt_reason(reason: &Value) -> String {
    if let Some(hosts) = reason
        .pointer("/degraded_hosts/hosts")
        .and_then(Value::as_array)
    {
        let joined = hosts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return format!("degraded hosts: {joined}");
    }
    if let Some(fdb) = reason.get("fdb_blocked") {
        let host = fdb.get("host").and_then(Value::as_str).unwrap_or("host");
        let budget = fdb
            .get("budget")
            .and_then(Value::as_str)
            .unwrap_or("budget");
        return format!("FDB blocked: {host} ({budget})");
    }
    if let Some(hosts) = reason
        .pointer("/concurrency_cap_reached/active_hosts")
        .and_then(Value::as_array)
    {
        let joined = hosts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return format!("concurrency cap: {joined}");
    }
    "rollout halted".to_owned()
}

/// Parse a read-only `GET /v1/reconcile/plan` (or `/api/fleet/reconcile/plan`) response.
#[must_use]
pub fn parse_reconcile_plan_json(value: &Value) -> Option<ReconcilePlanSummary> {
    if value.get("drift_plan").is_none()
        && value.get("finalizer_plan").is_none()
        && value.get("dry_run").is_none()
    {
        return None;
    }
    let dry_run = value
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let drift_plan = value.get("drift_plan");
    let drift_actions = drift_plan
        .and_then(|d| d.get("actions"))
        .and_then(Value::as_array);
    let drift_action_count = drift_actions.map_or(0, Vec::len);
    let halt_reason = drift_actions.and_then(|actions| {
        actions.iter().find_map(|action| {
            action.get("halt_rollout").map(|halt| {
                halt.get("reason")
                    .map_or_else(|| "rollout halted".to_owned(), format_halt_reason)
            })
        })
    });
    let halted = halt_reason.is_some();

    let count_hosts = |key: &str| -> usize {
        drift_plan
            .and_then(|d| d.get(key))
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    };

    let fin_plan = value.get("finalizer_plan");
    let finalizer_action_count = fin_plan
        .and_then(|f| f.get("actions"))
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let terminating_attempts = fin_plan
        .and_then(|f| f.get("terminating_attempts"))
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let stuck_attempts = fin_plan
        .and_then(|f| f.get("stuck_attempts"))
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);

    Some(ReconcilePlanSummary {
        dry_run,
        drift_action_count,
        halted,
        halt_reason,
        finalizer_action_count,
        terminating_attempts,
        stuck_attempts,
        in_sync_count: count_hosts("in_sync_hosts"),
        drifted_count: count_hosts("drifted_hosts"),
        degraded_count: count_hosts("degraded_hosts"),
    })
}

fn non_empty_clean_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    let text = value.get(key).and_then(Value::as_str)?.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

/// Parse redacted `GET /v1/tokens` (or `/api/fleet/tokens`) JSON payload.
/// Fails closed on malformed entries and never stores plaintext secrets or digests.
#[must_use]
pub fn parse_tokens_json(value: &Value) -> Vec<ApiTokenView> {
    let Some(rows) = value.get("tokens").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|item| {
            if !item.is_object() {
                return None;
            }
            let token_id = non_empty_clean_str(item, "token_id")?.to_owned();
            let owner = non_empty_clean_str(item, "owner")?.to_owned();
            let role = non_empty_clean_str(item, "role")?.to_owned();
            let label = item
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let allowed_repos = item
                .get("allowed_repos")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let created_ms = item.get("created_ms").and_then(Value::as_u64).unwrap_or(0);
            let expires_ms = item.get("expires_ms").and_then(Value::as_u64).unwrap_or(0);
            let revoked_at_ms = item.get("revoked_at_ms").and_then(Value::as_u64);
            Some(ApiTokenView {
                token_id,
                label,
                owner,
                role,
                allowed_repos,
                created_ms,
                expires_ms,
                revoked_at_ms,
            })
        })
        .collect()
}

/// Parse `GET /v1/approvals` (or `/api/fleet/approvals`) JSON payload.
/// Fails closed on entries missing required identity, candidate, or status fields.
#[must_use]
pub fn parse_approvals_json(value: &Value) -> Vec<PrApprovalView> {
    let Some(rows) = value.get("approvals").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|item| {
            if !item.is_object() {
                return None;
            }
            let approval_id = non_empty_clean_str(item, "approval_id")?.to_owned();
            let repository = non_empty_clean_str(item, "repository")?.to_owned();
            let pull_request_number = item.get("pull_request_number").and_then(Value::as_u64)?;
            let candidate_id = non_empty_clean_str(item, "candidate_id")?.to_owned();
            let status = non_empty_clean_str(item, "status")?.to_owned();
            let revision = item
                .get("revision")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let author = item
                .get("author")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let decided_by = item
                .get("decided_by")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .map(ToOwned::to_owned);
            let reason = item
                .get("reason")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .map(ToOwned::to_owned);
            Some(PrApprovalView {
                approval_id,
                repository,
                pull_request_number,
                candidate_id,
                revision,
                author,
                status,
                decided_by,
                reason,
            })
        })
        .collect()
}

/// Classify a merge train entry status into its semantic [`SignalTone`].
#[cfg(test)]
#[must_use]
pub fn classify_merge_train_status_tone(status: &str) -> SignalTone {
    match status.trim().to_ascii_lowercase().as_str() {
        "landed" | "merged" | "passed" | "ready" => SignalTone::Success,
        "testing" | "running" | "in_flight" | "batch_ci" => SignalTone::Info,
        "bisecting" | "paused" | "autofix" | "conflicted" => SignalTone::Warning,
        "ejected" | "failed" | "kickback" | "error" => SignalTone::Danger,
        _ => SignalTone::Queued,
    }
}

/// Returns `true` when `filter` matches a merge train queue entry's PR number,
/// repository, branch, head SHA, author, change ID, status, or touched paths.
#[must_use]
pub fn merge_train_entry_matches_filter(entry: &MergeTrainEntryView, filter: &str) -> bool {
    let pr_label = format!("pr #{}", entry.pr_number);
    let pr_hash = format!("#{}", entry.pr_number);
    matches_filter(filter, &pr_label)
        || matches_filter(filter, &pr_hash)
        || matches_filter(filter, &entry.repository)
        || matches_filter(filter, &entry.target_branch)
        || matches_filter(filter, &entry.head_sha)
        || matches_filter(filter, &entry.author)
        || matches_filter(filter, &entry.status)
        || entry
            .change_id
            .as_deref()
            .is_some_and(|cid| matches_filter(filter, cid))
        || entry
            .touched_paths
            .iter()
            .any(|path| matches_filter(filter, path))
}

fn metric_u64(obj: &serde_json::Map<String, Value>, key: &str) -> u64 {
    obj.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn merge_train_metrics_from_dto(dto: MergeTrainMetricsDto) -> MergeTrainMetricsView {
    MergeTrainMetricsView {
        enqueued_total: dto.enqueued_total,
        landed_total: dto.landed_total,
        auto_dequeued_sync_total: dto.auto_dequeued_sync_total,
        mechanical_autofix_total: dto.mechanical_autofix_total,
        logic_kickback_total: dto.logic_kickback_total,
        batch_ci_runs_total: dto.batch_ci_runs_total,
        bisect_ejected_total: dto.bisect_ejected_total,
        interacting_pair_ejected_total: dto.interacting_pair_ejected_total,
        target_drift_invalidations_total: dto.target_drift_invalidations_total,
        total_wait_ms: dto.total_wait_ms,
        conflict_iterations_total: dto.conflict_iterations_total,
        conflict_aware_reorders_total: dto.conflict_aware_reorders_total,
    }
}

fn clean_touched_paths(raw: Vec<String>) -> Vec<String> {
    raw.into_iter()
        .map(|p| clean_inline_text(&p))
        .filter(|p| !p.is_empty())
        .collect()
}

fn merge_train_path_rule_from_dto(dto: MergeTrainPathMatchRuleDto) -> MergeTrainPathMatchRuleView {
    match dto {
        MergeTrainPathMatchRuleDto::Exact(p) => {
            MergeTrainPathMatchRuleView::Exact(clean_inline_text(&p))
        }
        MergeTrainPathMatchRuleDto::GlobSuffix(p) => {
            MergeTrainPathMatchRuleView::GlobSuffix(clean_inline_text(&p))
        }
        MergeTrainPathMatchRuleDto::Prefix(p) => {
            MergeTrainPathMatchRuleView::Prefix(clean_inline_text(&p))
        }
    }
}

fn merge_train_allowlist_rule_from_dto(
    dto: MergeTrainAllowlistRuleDto,
) -> MergeTrainAllowlistRuleView {
    MergeTrainAllowlistRuleView {
        matcher: merge_train_path_rule_from_dto(dto.matcher),
        regenerator_id: clean_inline_text(&dto.regenerator_id),
    }
}

fn merge_train_policy_from_dto(dto: MergeTrainPolicySummaryDto) -> MergeTrainPolicySummaryView {
    let allowlist_rules: Vec<MergeTrainAllowlistRuleView> = dto
        .allowlist_rules
        .into_iter()
        .map(merge_train_allowlist_rule_from_dto)
        .collect();
    let allowlist_rules_count = if dto.allowlist_rules_count > 0 {
        dto.allowlist_rules_count
    } else {
        allowlist_rules.len()
    };
    MergeTrainPolicySummaryView {
        grouping_mode: clean_inline_text(&dto.grouping_mode),
        max_batch_size: dto.max_batch_size,
        batch_wait_ms: dto.batch_wait_ms,
        green_window_ms: dto.green_window_ms,
        max_conflict_iterations: dto.max_conflict_iterations,
        max_fifo_skips: dto.max_fifo_skips,
        allowlist_rules_count,
        allowlist_rules,
    }
}

fn merge_train_skipped_from_dto(
    dto: MergeTrainSkippedPrPreviewDto,
) -> MergeTrainSkippedPrPreviewView {
    MergeTrainSkippedPrPreviewView {
        pr_number: dto.pr_number,
        overlapping_paths: clean_touched_paths(dto.overlapping_paths),
        overlapping_prs: dto.overlapping_prs,
        fifo_skips: dto.fifo_skips,
        is_barrier: dto.is_barrier,
    }
}

fn merge_train_preview_from_dto(
    dto: MergeTrainNextBatchPreviewDto,
) -> MergeTrainNextBatchPreviewView {
    MergeTrainNextBatchPreviewView {
        planned_prs: dto.planned_prs,
        skipped_prs: dto
            .skipped_prs
            .into_iter()
            .map(merge_train_skipped_from_dto)
            .collect(),
        barrier_pr: dto.barrier_pr,
        wait_remaining_ms: dto.wait_remaining_ms,
        flush_ready: dto.flush_ready,
    }
}

fn merge_train_conflict_from_dto(
    dto: MergeTrainConflictLocationDto,
) -> MergeTrainConflictLocationView {
    MergeTrainConflictLocationView {
        path: clean_inline_text(&dto.path),
        line: dto.line,
    }
}

fn merge_train_event_from_dto(dto: MergeTrainEventDto) -> MergeTrainEventView {
    MergeTrainEventView {
        schema_version: dto.schema_version,
        kind: clean_inline_text(&dto.kind),
        repository: clean_inline_text(&dto.repository),
        target_branch: clean_inline_text(&dto.target_branch),
        timestamp_ms: dto.timestamp_ms,
        batch_id: clean_opt_string(dto.batch_id),
        pr_numbers: dto.pr_numbers,
        landed_sha: clean_opt_string(dto.landed_sha),
        base_sha: clean_opt_string(dto.base_sha),
        conflicts: dto
            .conflicts
            .into_iter()
            .map(merge_train_conflict_from_dto)
            .collect(),
        actor: clean_opt_string(dto.actor),
        details: clean_opt_string(dto.details),
    }
}

fn parse_merge_train_entry_value(
    raw: &Value,
    default_repo: Option<&str>,
    default_branch: &str,
    default_status: &str,
    position: usize,
) -> Option<MergeTrainEntryView> {
    let inner = raw.get("entry").filter(|v| v.is_object()).unwrap_or(raw);
    let pr_number = inner.get("pr_number").and_then(Value::as_u64)?;
    let entry_repo = non_empty_clean_str(inner, "repository")
        .or(default_repo)
        .unwrap_or("")
        .to_owned();
    let entry_branch = non_empty_clean_str(inner, "target_branch")
        .unwrap_or(default_branch)
        .to_owned();
    let head_sha = non_empty_clean_str(inner, "head_sha")
        .or_else(|| non_empty_clean_str(inner, "sha"))
        .unwrap_or("")
        .to_owned();
    let change_id = non_empty_clean_str(inner, "change_id").map(ToOwned::to_owned);
    let author = non_empty_clean_str(inner, "author")
        .unwrap_or("")
        .to_owned();
    let reviewed = inner
        .get("reviewed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let last_green_ms = inner
        .get("last_green_ms")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let enqueued_at_ms = inner
        .get("enqueued_at_ms")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let touched_paths = inner
        .get("touched_paths")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let fifo_skips = inner
        .get("fifo_skips")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let status = non_empty_clean_str(raw, "status")
        .or_else(|| non_empty_clean_str(inner, "status"))
        .unwrap_or(default_status)
        .to_owned();
    Some(MergeTrainEntryView {
        position,
        pr_number,
        repository: entry_repo,
        target_branch: entry_branch,
        head_sha,
        change_id,
        author,
        reviewed,
        status,
        last_green_ms,
        enqueued_at_ms,
        touched_paths,
        fifo_skips,
    })
}

fn parse_merge_train_entry_list(
    raw: Option<&Value>,
    default_repo: Option<&str>,
    default_branch: &str,
    default_status: &str,
) -> Vec<MergeTrainEntryView> {
    raw.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    parse_merge_train_entry_value(
                        item,
                        default_repo,
                        default_branch,
                        default_status,
                        0,
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

type ParsedActiveBatch = (
    Option<String>,
    Vec<u64>,
    bool,
    Option<MergeTrainActiveBatchView>,
);

fn parse_merge_train_active_batch(
    raw: Option<&Value>,
    default_repo: Option<&str>,
    default_branch: &str,
) -> Option<ParsedActiveBatch> {
    match raw {
        None | Some(Value::Null) => Some((None, Vec::new(), false, None)),
        Some(batch_val) => {
            let batch = batch_val.as_object()?;
            let bid = non_empty_clean_str(batch_val, "batch_id").map(ToOwned::to_owned);
            let is_bisect = batch
                .get("is_bisect_probe")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let status_label = if is_bisect { "bisecting" } else { "testing" };
            let entries = parse_merge_train_entry_list(
                batch.get("entries"),
                default_repo,
                default_branch,
                status_label,
            );
            let prs = if !entries.is_empty() {
                entries.iter().map(|e| e.pr_number).collect::<Vec<_>>()
            } else {
                batch
                    .get("pr_numbers")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_u64).collect::<Vec<_>>())
                    .unwrap_or_default()
            };
            let active_view = bid.clone().map(|batch_id| MergeTrainActiveBatchView {
                batch_id,
                repository: non_empty_clean_str(batch_val, "repository")
                    .or(default_repo)
                    .unwrap_or("")
                    .to_owned(),
                target_branch: non_empty_clean_str(batch_val, "target_branch")
                    .unwrap_or(default_branch)
                    .to_owned(),
                base_sha: non_empty_clean_str(batch_val, "base_sha")
                    .unwrap_or("")
                    .to_owned(),
                entries,
                planned_at_ms: batch
                    .get("planned_at_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                is_bisect_probe: is_bisect,
                conflict_iterations: batch
                    .get("conflict_iterations")
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0),
            });
            Some((bid, prs, is_bisect, active_view))
        }
    }
}

type ParsedBisect = (Option<String>, Option<String>, Option<MergeTrainBisectView>);

fn parse_merge_train_bisect(
    raw: Option<&Value>,
    default_repo: Option<&str>,
    default_branch: &str,
) -> Option<ParsedBisect> {
    match raw {
        None | Some(Value::Null) => Some((None, None, None)),
        Some(bisect_val) => {
            let bisect = bisect_val.as_object()?;
            let root_id = non_empty_clean_str(bisect_val, "root_batch_id").map(ToOwned::to_owned);
            let base_sha = non_empty_clean_str(bisect_val, "base_sha")
                .unwrap_or("")
                .to_owned();
            let raw_phase = bisect.get("phase");
            let phase_str = raw_phase
                .and_then(|p| p.get("kind").and_then(Value::as_str).or_else(|| p.as_str()))
                .map(clean_inline_text)
                .filter(|s| !s.is_empty());

            let phase_view = match (phase_str.as_deref(), raw_phase) {
                (Some("probing_left"), Some(p)) => MergeTrainBisectPhaseView::ProbingLeft {
                    left: parse_merge_train_entry_list(
                        p.get("left"),
                        default_repo,
                        default_branch,
                        "bisecting",
                    ),
                    right: parse_merge_train_entry_list(
                        p.get("right"),
                        default_repo,
                        default_branch,
                        "deferred",
                    ),
                },
                (Some("probing_right"), Some(p)) => MergeTrainBisectPhaseView::ProbingRight {
                    right: parse_merge_train_entry_list(
                        p.get("right"),
                        default_repo,
                        default_branch,
                        "bisecting",
                    ),
                },
                (Some("pair_probe_first"), Some(p)) => {
                    match (
                        p.get("first").and_then(|v| {
                            parse_merge_train_entry_value(
                                v,
                                default_repo,
                                default_branch,
                                "bisecting",
                                0,
                            )
                        }),
                        p.get("second").and_then(|v| {
                            parse_merge_train_entry_value(
                                v,
                                default_repo,
                                default_branch,
                                "deferred",
                                0,
                            )
                        }),
                    ) {
                        (Some(first), Some(second)) => {
                            MergeTrainBisectPhaseView::PairProbeFirst { first, second }
                        }
                        _ => MergeTrainBisectPhaseView::Unknown {
                            label: "pair_probe_first".to_owned(),
                        },
                    }
                }
                (Some("pair_probe_second"), Some(p)) => {
                    match (
                        p.get("first").and_then(|v| {
                            parse_merge_train_entry_value(
                                v,
                                default_repo,
                                default_branch,
                                "bisecting",
                                0,
                            )
                        }),
                        p.get("second").and_then(|v| {
                            parse_merge_train_entry_value(
                                v,
                                default_repo,
                                default_branch,
                                "bisecting",
                                0,
                            )
                        }),
                    ) {
                        (Some(first), Some(second)) => MergeTrainBisectPhaseView::PairProbeSecond {
                            first,
                            first_landed_sha: non_empty_clean_str(p, "first_landed_sha")
                                .unwrap_or("")
                                .to_owned(),
                            first_completed_at_ms: p
                                .get("first_completed_at_ms")
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                            first_conflict_iterations: p
                                .get("first_conflict_iterations")
                                .and_then(Value::as_u64)
                                .and_then(|v| u32::try_from(v).ok())
                                .unwrap_or(0),
                            second,
                        },
                        _ => MergeTrainBisectPhaseView::Unknown {
                            label: "pair_probe_second".to_owned(),
                        },
                    }
                }
                (Some(other), _) => MergeTrainBisectPhaseView::Unknown {
                    label: other.to_owned(),
                },
                (None, _) => MergeTrainBisectPhaseView::Unknown {
                    label: "bisecting".to_owned(),
                },
            };

            let deferred = parse_merge_train_entry_list(
                bisect.get("deferred"),
                default_repo,
                default_branch,
                "deferred",
            );

            let view = if root_id.is_some() || phase_str.is_some() || !deferred.is_empty() {
                Some(MergeTrainBisectView {
                    root_batch_id: root_id.clone().unwrap_or_default(),
                    base_sha,
                    phase: phase_view,
                    deferred,
                })
            } else {
                None
            };

            Some((phase_str, root_id, view))
        }
    }
}

fn derive_merge_train_entry_status(
    pr_number: u64,
    active_batch_prs: &[u64],
    active_batch_is_bisect: bool,
    paused: bool,
) -> String {
    if active_batch_prs.contains(&pr_number) {
        if active_batch_is_bisect {
            "bisecting".to_owned()
        } else {
            "testing".to_owned()
        }
    } else if paused {
        "paused".to_owned()
    } else {
        "queued".to_owned()
    }
}

fn clean_opt_string(raw: Option<String>) -> Option<String> {
    raw.map(|s| clean_inline_text(&s)).filter(|s| !s.is_empty())
}

/// Parse `GET /v1/merge-train/status` (or `/api/fleet/merge-train/status`) into a
/// fail-closed [`MergeTrainStatusView`], preferring typed [`MergeTrainStatusDto`]
/// deserialization with graceful fallback for legacy flat queue rows.
#[must_use]
pub fn parse_merge_train_status_json(value: &Value) -> Option<MergeTrainStatusView> {
    let obj = value.as_object()?;
    let target_branch = non_empty_clean_str(value, "target_branch")?.to_owned();
    let paused = obj.get("paused").and_then(Value::as_bool)?;
    if let Some(raw_queue) = obj.get("queue")
        && !raw_queue.is_array()
    {
        return None;
    }
    if let Some(raw_metrics) = obj.get("metrics")
        && !raw_metrics.is_null()
        && !raw_metrics.is_object()
    {
        return None;
    }

    if let Ok(dto) = serde_json::from_value::<MergeTrainStatusDto>(value.clone()) {
        let repository = clean_opt_string(dto.repository);
        let (active_batch_id, active_batch_prs, active_batch_is_bisect, active_batch) =
            parse_merge_train_active_batch(
                dto.active_batch.as_ref(),
                repository.as_deref(),
                &target_branch,
            )?;
        let (bisect_phase, bisect_root_batch_id, bisect) =
            parse_merge_train_bisect(dto.bisect.as_ref(), repository.as_deref(), &target_branch)?;
        let schema_version = if dto.schema_version == 0 {
            1
        } else {
            dto.schema_version
        };
        let raw_rows = obj.get("queue").and_then(Value::as_array);
        let queue = dto
            .queue
            .into_iter()
            .enumerate()
            .map(|(idx, queued)| {
                let raw_item = raw_rows.and_then(|rows| rows.get(idx));
                let explicit_status = raw_item.and_then(|item| {
                    non_empty_clean_str(item, "status").or_else(|| {
                        item.get("entry")
                            .and_then(|entry| non_empty_clean_str(entry, "status"))
                    })
                });
                let pr_number = queued.entry.pr_number;
                let entry_repo = {
                    let cleaned = clean_inline_text(&queued.entry.repository);
                    if cleaned.is_empty() {
                        repository.clone().unwrap_or_default()
                    } else {
                        cleaned
                    }
                };
                let entry_branch = {
                    let cleaned = clean_inline_text(&queued.entry.target_branch);
                    if cleaned.is_empty() {
                        target_branch.clone()
                    } else {
                        cleaned
                    }
                };
                MergeTrainEntryView {
                    position: if queued.position > 0 {
                        queued.position
                    } else {
                        idx + 1
                    },
                    pr_number,
                    repository: entry_repo,
                    target_branch: entry_branch,
                    head_sha: clean_inline_text(&queued.entry.head_sha),
                    change_id: clean_opt_string(queued.entry.change_id),
                    author: clean_inline_text(&queued.entry.author),
                    reviewed: queued.entry.reviewed,
                    status: explicit_status.map(ToOwned::to_owned).unwrap_or_else(|| {
                        derive_merge_train_entry_status(
                            pr_number,
                            &active_batch_prs,
                            active_batch_is_bisect,
                            paused,
                        )
                    }),
                    last_green_ms: queued.entry.last_green_ms,
                    enqueued_at_ms: queued.entry.enqueued_at_ms,
                    touched_paths: clean_touched_paths(queued.entry.touched_paths),
                    fifo_skips: queued.entry.fifo_skips,
                }
            })
            .collect();
        return Some(MergeTrainStatusView {
            schema_version,
            repository,
            target_branch,
            target_base_sha: clean_opt_string(dto.target_base_sha),
            paused,
            paused_by: clean_opt_string(dto.paused_by),
            paused_reason: clean_opt_string(dto.paused_reason),
            paused_at_ms: dto.paused_at_ms,
            active_batch_id,
            active_batch_prs,
            active_batch_is_bisect,
            active_batch,
            bisect_phase,
            bisect_root_batch_id,
            bisect,
            queue,
            metrics: merge_train_metrics_from_dto(dto.metrics),
            policy: dto.policy.map(merge_train_policy_from_dto),
            next_batch_preview: dto.next_batch_preview.map(merge_train_preview_from_dto),
            recent_events: dto
                .recent_events
                .into_iter()
                .map(merge_train_event_from_dto)
                .collect(),
        });
    }

    let schema_version = obj
        .get("schema_version")
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(1);
    let repository = non_empty_clean_str(value, "repository").map(ToOwned::to_owned);
    let target_base_sha = non_empty_clean_str(value, "target_base_sha").map(ToOwned::to_owned);
    let paused_by = non_empty_clean_str(value, "paused_by").map(ToOwned::to_owned);
    let paused_reason = non_empty_clean_str(value, "paused_reason").map(ToOwned::to_owned);
    let paused_at_ms = obj.get("paused_at_ms").and_then(Value::as_u64);

    let (active_batch_id, active_batch_prs, active_batch_is_bisect, active_batch) =
        parse_merge_train_active_batch(
            obj.get("active_batch"),
            repository.as_deref(),
            &target_branch,
        )?;
    let (bisect_phase, bisect_root_batch_id, bisect) =
        parse_merge_train_bisect(obj.get("bisect"), repository.as_deref(), &target_branch)?;

    let mut queue = Vec::new();
    if let Some(raw_queue) = obj.get("queue") {
        let rows = raw_queue.as_array()?;
        for (idx, item) in rows.iter().enumerate() {
            if !item.is_object() {
                continue;
            }
            if let Ok(queued) = serde_json::from_value::<MergeTrainQueuedEntryDto>(item.clone()) {
                let pr_number = queued.entry.pr_number;
                let status = non_empty_clean_str(item, "status")
                    .or_else(|| {
                        item.get("entry")
                            .and_then(|entry| non_empty_clean_str(entry, "status"))
                    })
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        derive_merge_train_entry_status(
                            pr_number,
                            &active_batch_prs,
                            active_batch_is_bisect,
                            paused,
                        )
                    });
                queue.push(MergeTrainEntryView {
                    position: if queued.position > 0 {
                        queued.position
                    } else {
                        idx + 1
                    },
                    pr_number,
                    repository: clean_inline_text(&queued.entry.repository),
                    target_branch: clean_inline_text(&queued.entry.target_branch),
                    head_sha: clean_inline_text(&queued.entry.head_sha),
                    change_id: clean_opt_string(queued.entry.change_id),
                    author: clean_inline_text(&queued.entry.author),
                    reviewed: queued.entry.reviewed,
                    status,
                    last_green_ms: queued.entry.last_green_ms,
                    enqueued_at_ms: queued.entry.enqueued_at_ms,
                    touched_paths: clean_touched_paths(queued.entry.touched_paths),
                    fifo_skips: queued.entry.fifo_skips,
                });
                continue;
            }
            let position = item
                .get("position")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .filter(|&n| n > 0)
                .unwrap_or(idx + 1);
            let inner = item.get("entry").filter(|v| v.is_object()).unwrap_or(item);
            let Some(pr_number) = inner.get("pr_number").and_then(Value::as_u64) else {
                continue;
            };
            let derived = derive_merge_train_entry_status(
                pr_number,
                &active_batch_prs,
                active_batch_is_bisect,
                paused,
            );
            if let Some(entry) = parse_merge_train_entry_value(
                item,
                repository.as_deref(),
                &target_branch,
                &derived,
                position,
            ) {
                queue.push(entry);
            }
        }
    }

    let metrics = match obj.get("metrics") {
        None | Some(Value::Null) => MergeTrainMetricsView::default(),
        Some(raw_metrics) => {
            if let Ok(dto) = serde_json::from_value::<MergeTrainMetricsDto>(raw_metrics.clone()) {
                merge_train_metrics_from_dto(dto)
            } else {
                let m = raw_metrics.as_object()?;
                MergeTrainMetricsView {
                    enqueued_total: metric_u64(m, "enqueued_total"),
                    landed_total: metric_u64(m, "landed_total"),
                    auto_dequeued_sync_total: metric_u64(m, "auto_dequeued_sync_total"),
                    mechanical_autofix_total: metric_u64(m, "mechanical_autofix_total"),
                    logic_kickback_total: metric_u64(m, "logic_kickback_total"),
                    batch_ci_runs_total: metric_u64(m, "batch_ci_runs_total"),
                    bisect_ejected_total: metric_u64(m, "bisect_ejected_total"),
                    interacting_pair_ejected_total: metric_u64(m, "interacting_pair_ejected_total"),
                    target_drift_invalidations_total: metric_u64(
                        m,
                        "target_drift_invalidations_total",
                    ),
                    total_wait_ms: metric_u64(m, "total_wait_ms"),
                    conflict_iterations_total: metric_u64(m, "conflict_iterations_total"),
                    conflict_aware_reorders_total: metric_u64(m, "conflict_aware_reorders_total"),
                }
            }
        }
    };

    let policy = obj
        .get("policy")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value::<MergeTrainPolicySummaryDto>(v.clone()).ok())
        .map(merge_train_policy_from_dto);
    let next_batch_preview = obj
        .get("next_batch_preview")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value::<MergeTrainNextBatchPreviewDto>(v.clone()).ok())
        .map(merge_train_preview_from_dto);
    let recent_events = obj
        .get("recent_events")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| serde_json::from_value::<MergeTrainEventDto>(v.clone()).ok())
                .map(merge_train_event_from_dto)
                .collect()
        })
        .unwrap_or_default();

    Some(MergeTrainStatusView {
        schema_version,
        repository,
        target_branch,
        target_base_sha,
        paused,
        paused_by,
        paused_reason,
        paused_at_ms,
        active_batch_id,
        active_batch_prs,
        active_batch_is_bisect,
        active_batch,
        bisect_phase,
        bisect_root_batch_id,
        bisect,
        queue,
        metrics,
        policy,
        next_batch_preview,
        recent_events,
    })
}

/// Project `active_batch`, `bisect` / `deferred`, and `queue` into a single deduplicated,
/// ordered list of [`MergeQueueUnifiedRow`]s so in-flight PRs never disappear into a false
/// empty state when `queue` is empty.
#[must_use]
pub fn project_merge_queue_rows(mt: &MergeTrainStatusView) -> Vec<MergeQueueUnifiedRow> {
    let mut rows = Vec::new();
    let mut seen_prs = Vec::<u64>::new();
    let max_fifo_skips = mt
        .policy
        .as_ref()
        .map(|p| p.max_fifo_skips)
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS);
    let is_conflict_aware = mt
        .policy
        .as_ref()
        .is_none_or(|p| !p.grouping_mode.eq_ignore_ascii_case("strict_fifo"));

    // 1. Active batch entries (currently running CI or bisect probe).
    if let Some(batch) = &mt.active_batch {
        let kind = if batch.is_bisect_probe {
            MergeQueueRowKind::Bisecting
        } else {
            MergeQueueRowKind::Testing
        };
        for entry in &batch.entries {
            if seen_prs.contains(&entry.pr_number) {
                continue;
            }
            seen_prs.push(entry.pr_number);
            rows.push(MergeQueueUnifiedRow {
                kind,
                position: None,
                entry: entry.clone(),
                overlapping_paths: Vec::new(),
                overlapping_prs: Vec::new(),
                is_barrier: false,
                will_unwind_on_eject: true,
                batch_id: Some(batch.batch_id.clone()),
            });
        }
    } else if !mt.active_batch_prs.is_empty() {
        let kind = if mt.active_batch_is_bisect {
            MergeQueueRowKind::Bisecting
        } else {
            MergeQueueRowKind::Testing
        };
        for &pr_number in &mt.active_batch_prs {
            if seen_prs.contains(&pr_number) {
                continue;
            }
            seen_prs.push(pr_number);
            let entry = mt
                .queue
                .iter()
                .find(|q| q.pr_number == pr_number)
                .cloned()
                .unwrap_or_else(|| MergeTrainEntryView {
                    pr_number,
                    repository: mt.repository.clone().unwrap_or_default(),
                    target_branch: mt.target_branch.clone(),
                    status: if mt.active_batch_is_bisect {
                        "bisecting".to_owned()
                    } else {
                        "testing".to_owned()
                    },
                    ..MergeTrainEntryView::default()
                });
            rows.push(MergeQueueUnifiedRow {
                kind,
                position: None,
                entry,
                overlapping_paths: Vec::new(),
                overlapping_prs: Vec::new(),
                is_barrier: false,
                will_unwind_on_eject: true,
                batch_id: mt.active_batch_id.clone(),
            });
        }
    }

    // 2. Bisect phase entries & deferred tail (not already shown in active_batch).
    if let Some(bisect) = &mt.bisect {
        let bisect_batch_id = if bisect.root_batch_id.is_empty() {
            mt.active_batch_id.clone()
        } else {
            Some(bisect.root_batch_id.clone())
        };
        let mut push_bisect_entry = |entry: &MergeTrainEntryView, kind: MergeQueueRowKind| {
            if seen_prs.contains(&entry.pr_number) {
                return;
            }
            seen_prs.push(entry.pr_number);
            rows.push(MergeQueueUnifiedRow {
                kind,
                position: None,
                entry: entry.clone(),
                overlapping_paths: Vec::new(),
                overlapping_prs: Vec::new(),
                is_barrier: false,
                will_unwind_on_eject: true,
                batch_id: bisect_batch_id.clone(),
            });
        };

        match &bisect.phase {
            MergeTrainBisectPhaseView::ProbingLeft { left, right } => {
                for entry in left {
                    push_bisect_entry(entry, MergeQueueRowKind::Bisecting);
                }
                for entry in right {
                    push_bisect_entry(entry, MergeQueueRowKind::Deferred);
                }
            }
            MergeTrainBisectPhaseView::ProbingRight { right } => {
                for entry in right {
                    push_bisect_entry(entry, MergeQueueRowKind::Bisecting);
                }
            }
            MergeTrainBisectPhaseView::PairProbeFirst { first, second } => {
                push_bisect_entry(first, MergeQueueRowKind::Bisecting);
                push_bisect_entry(second, MergeQueueRowKind::Deferred);
            }
            MergeTrainBisectPhaseView::PairProbeSecond { first, second, .. } => {
                push_bisect_entry(first, MergeQueueRowKind::Bisecting);
                push_bisect_entry(second, MergeQueueRowKind::Bisecting);
            }
            MergeTrainBisectPhaseView::Unknown { .. } => {}
        }

        for entry in &bisect.deferred {
            push_bisect_entry(entry, MergeQueueRowKind::Deferred);
        }
    }

    // 3. Queued entries (annotated with preview skip/barrier state).
    let preview = mt.next_batch_preview.as_ref();
    for (idx, entry) in mt.queue.iter().enumerate() {
        if seen_prs.contains(&entry.pr_number) {
            continue;
        }
        seen_prs.push(entry.pr_number);
        let position = if entry.position > 0 {
            entry.position
        } else {
            idx + 1
        };
        let skip_info = preview.and_then(|p| {
            p.skipped_prs
                .iter()
                .find(|s| s.pr_number == entry.pr_number)
        });
        let barrier_from_preview = preview.is_some_and(|p| p.barrier_pr == Some(entry.pr_number))
            || skip_info.is_some_and(|s| s.is_barrier);
        let barrier_from_skips =
            is_conflict_aware && max_fifo_skips > 0 && entry.fifo_skips >= max_fifo_skips;
        let is_barrier = barrier_from_preview || barrier_from_skips;

        let kind = if is_barrier {
            MergeQueueRowKind::Barrier
        } else if skip_info.is_some() {
            MergeQueueRowKind::Skipped
        } else {
            MergeQueueRowKind::Queued
        };

        rows.push(MergeQueueUnifiedRow {
            kind,
            position: Some(position),
            entry: entry.clone(),
            overlapping_paths: skip_info
                .map(|s| s.overlapping_paths.clone())
                .unwrap_or_default(),
            overlapping_prs: skip_info
                .map(|s| s.overlapping_prs.clone())
                .unwrap_or_default(),
            is_barrier,
            will_unwind_on_eject: false,
            batch_id: None,
        });
    }

    rows
}

/// Count deduplicated in-flight PRs (`active_batch` + `bisect` + `deferred`).
#[must_use]
pub fn merge_train_in_flight_count(mt: &MergeTrainStatusView) -> usize {
    project_merge_queue_rows(mt)
        .iter()
        .filter(|row| row.kind.is_in_flight())
        .count()
}

/// Format the compact sidebar badge for [`CockpitTab::MergeQueue`]:
/// `PAUSED`, `BISECT`, or `<in_flight>+<queued>`.
#[must_use]
pub fn format_merge_queue_sidebar_badge(mt: Option<&MergeTrainStatusView>) -> String {
    let Some(mt) = mt else {
        return "-".to_owned();
    };
    if mt.paused {
        return "PAUSED".to_owned();
    }
    if mt.bisect.is_some() || mt.bisect_phase.is_some() || mt.active_batch_is_bisect {
        return "BISECT".to_owned();
    }
    let in_flight = merge_train_in_flight_count(mt);
    let queued = mt.queue.len();
    format!("{in_flight}+{queued}")
}

/// Compute 8-hour CI green freshness progress and severity (`Warning < 2h`, `Danger < 30m`).
#[must_use]
pub fn compute_green_freshness(
    last_green_ms: u64,
    now_ms: u64,
    green_window_ms: u64,
) -> GreenFreshnessView {
    let window_ms = if green_window_ms == 0 {
        DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS
    } else {
        green_window_ms
    };
    if last_green_ms == 0 {
        return GreenFreshnessView {
            age_ms: window_ms,
            window_ms,
            remaining_ms: 0,
            used_pct: 100.0,
            bar_pct: 100.0,
            tone: SignalTone::Danger,
            expired: true,
        };
    }
    let age_ms = now_ms.saturating_sub(last_green_ms);
    let remaining_ms = window_ms.saturating_sub(age_ms);
    let expired = remaining_ms == 0;
    #[allow(clippy::cast_precision_loss)]
    let used_pct = ((age_ms as f64 / window_ms as f64) * 100.0).clamp(0.0, 100.0) as f32;
    let (tone, bar_pct) = if expired || remaining_ms < MERGE_TRAIN_GREEN_DANGER_MS {
        (SignalTone::Danger, used_pct.max(92.0))
    } else if remaining_ms < MERGE_TRAIN_GREEN_WARN_MS {
        (SignalTone::Warning, used_pct.clamp(75.0, 89.0))
    } else {
        (SignalTone::Success, used_pct.min(74.0))
    };
    GreenFreshnessView {
        age_ms,
        window_ms,
        remaining_ms,
        used_pct,
        bar_pct,
        tone,
        expired,
    }
}

/// Classify every touched path on `pr_number` as either allowlisted mechanical
/// (`[AUTOFIX: <regenerator_id>]`) or non-mechanical (with sorted overlapping PR numbers).
#[must_use]
pub fn classify_pr_touched_paths(
    pr_number: u64,
    paths: &[String],
    all_rows: &[MergeQueueUnifiedRow],
    allowlist: &[MergeTrainAllowlistRuleView],
) -> Vec<PathOverlapInfo> {
    paths
        .iter()
        .map(|path| {
            if let Some(rule) = allowlist.iter().find(|r| r.matcher.matches_path(path)) {
                return PathOverlapInfo {
                    path: path.clone(),
                    autofix_regenerator: Some(rule.regenerator_id.clone()),
                    overlapping_prs: Vec::new(),
                };
            }
            let mut overlapping_prs: Vec<u64> = all_rows
                .iter()
                .filter(|row| row.entry.pr_number != pr_number)
                .filter(|row| row.entry.touched_paths.iter().any(|other| other == path))
                .map(|row| row.entry.pr_number)
                .collect();
            overlapping_prs.sort_unstable();
            overlapping_prs.dedup();
            PathOverlapInfo {
                path: path.clone(),
                autofix_regenerator: None,
                overlapping_prs,
            }
        })
        .collect()
}

/// Format a millisecond duration compactly (e.g. `0s`, `42s`, `11m40s`, `6h42m`).
#[must_use]
pub fn format_compact_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1_000;
    let hours = total_secs / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}h{mins:02}m")
    } else if mins > 0 {
        format!("{mins}m{secs:02}s")
    } else {
        format!("{secs}s")
    }
}

/// Format a Unix epoch millisecond timestamp as `HH:MM:SS` UTC for audit event rows.
#[must_use]
pub fn format_utc_hms_ms(timestamp_ms: u64) -> String {
    let secs_of_day = (timestamp_ms / 1_000) % 86_400;
    let hours = secs_of_day / 3_600;
    let mins = (secs_of_day % 3_600) / 60;
    let secs = secs_of_day % 60;
    format!("{hours:02}:{mins:02}:{secs:02}")
}

/// Parse `/.well-known/openid-configuration` + `/.well-known/jwks.json` into a
/// read-only [`WorkloadIdentityView`]. Fails closed on malformed discovery or JWKS.
#[must_use]
pub fn parse_workload_identity_json(
    discovery: &Value,
    jwks: &Value,
) -> Option<WorkloadIdentityView> {
    let issuer = non_empty_clean_str(discovery, "issuer")?;
    let jwks_uri = non_empty_clean_str(discovery, "jwks_uri")?;
    if (!issuer.starts_with("https://") && !issuer.starts_with("http://"))
        || (!jwks_uri.starts_with("https://") && !jwks_uri.starts_with("http://"))
    {
        return None;
    }
    let keys = jwks.get("keys").and_then(Value::as_array)?;
    if !keys.iter().all(Value::is_object) {
        return None;
    }
    let active_kid = keys
        .iter()
        .find_map(|key| non_empty_clean_str(key, "kid").map(ToOwned::to_owned));
    Some(WorkloadIdentityView {
        issuer: issuer.to_owned(),
        jwks_uri: jwks_uri.to_owned(),
        key_count: keys.len(),
        active_kid,
    })
}

/// Parse a read-only `POST /v1/remediate/plan` (or `/api/fleet/remediate/plan`) response.
/// Fails closed when `fingerprint` or a valid `decision.outcome` is missing.
#[must_use]
pub fn parse_remediation_plan_json(value: &Value) -> Option<RemediationPreview> {
    let fingerprint = non_empty_clean_str(value, "fingerprint")?.to_owned();
    let decision = value.get("decision")?;
    let outcome = non_empty_clean_str(decision, "outcome")?;
    let reason = match outcome {
        "disabled" => "automated remediation is disabled by policy".to_owned(),
        "branch_not_eligible" => {
            let branch = non_empty_clean_str(decision, "branch")?;
            format!("branch '{branch}' is not eligible for auto-remediation")
        }
        "skip_active_duplicate" => {
            let active_candidate = non_empty_clean_str(decision, "active_candidate_id")?;
            format!("active repair already running for candidate '{active_candidate}'")
        }
        "defer_cooldown" => {
            let retry_after_ms = decision.get("retry_after_ms").and_then(Value::as_u64)?;
            if retry_after_ms >= 1_000 {
                format!("cooldown active (retry after {}s)", retry_after_ms / 1_000)
            } else {
                format!("cooldown active (retry after {retry_after_ms}ms)")
            }
        }
        "enqueue_repair_work" => {
            let prompt_summary = non_empty_clean_str(decision, "prompt_summary")?;
            let attempt = decision.get("attempt_number").and_then(Value::as_u64);
            let priority = non_empty_clean_str(decision, "priority_label");
            match (attempt, priority) {
                (Some(n), Some(prio)) => format!("attempt #{n} ({prio}): {prompt_summary}"),
                (Some(n), None) => format!("attempt #{n}: {prompt_summary}"),
                _ => prompt_summary.to_owned(),
            }
        }
        "escalate_operator" => {
            let raw_reason = non_empty_clean_str(decision, "reason")?;
            match decision.get("attempts_exhausted").and_then(Value::as_u64) {
                Some(n) if n > 0 => format!("{raw_reason} (attempts exhausted: {n})"),
                _ => raw_reason.to_owned(),
            }
        }
        _ => return None,
    };
    Some(RemediationPreview {
        fingerprint,
        action: outcome.to_owned(),
        reason,
    })
}

fn opt_u32(value: &Value, key: &str) -> Option<u32> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

/// Parse a `POST /v1/config/reload` (or `/api/fleet/config/reload`) response or
/// inner policy object into a fail-closed [`LivePolicyView`].
#[must_use]
pub fn parse_live_policy_json(value: &Value) -> Option<LivePolicyView> {
    let policy = match value.get("policy") {
        Some(inner) => inner.as_object()?,
        None => value.as_object()?,
    };
    let generation = policy.get("generation").and_then(Value::as_u64)?;
    let autonomous_reconcile = policy
        .get("autonomous_reconcile")
        .and_then(Value::as_bool)?;
    let auto_remediate = policy.get("auto_remediate").and_then(Value::as_bool)?;
    let mut machine_slot_overrides = BTreeMap::new();
    if let Some(raw_overrides) = policy.get("machine_slot_overrides") {
        let map = raw_overrides.as_object()?;
        for (raw_key, raw_slots) in map {
            let machine = raw_key.trim();
            if machine.is_empty() || machine.chars().any(char::is_control) {
                return None;
            }
            let slots = raw_slots
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n <= MAX_MACHINE_SLOT_CAP)?;
            machine_slot_overrides.insert(machine.to_owned(), slots);
        }
    }
    Some(LivePolicyView {
        generation,
        autonomous_reconcile,
        auto_remediate,
        machine_slot_overrides,
    })
}

/// Parse a `POST /v1/compute/scale/plan` (`{"decision": ...}`),
/// `POST /v1/compute/scale/apply` (`{"report": {"decision": ...}}`), or raw
/// decision JSON payload into a fail-closed [`AutoscaleDecisionView`].
#[must_use]
pub fn parse_autoscale_decision_json(value: &Value) -> Option<AutoscaleDecisionView> {
    let decision = if let Some(report) = value.get("report") {
        report.get("decision")?
    } else if let Some(inner) = value.get("decision") {
        inner
    } else {
        value
    };
    if !decision.is_object() {
        return None;
    }
    let pool_id = non_empty_clean_str(decision, "pool_id")?.to_owned();
    let action = non_empty_clean_str(decision, "action")?;
    let reason = non_empty_clean_str(decision, "reason")?.to_owned();
    let (delta, current_workers, target_workers) = match action {
        "scale_up" | "scale_down" => {
            let delta = opt_u32(decision, "delta")?;
            let current_workers = opt_u32(decision, "current_workers")?;
            let target_workers = opt_u32(decision, "target_workers")?;
            (delta, current_workers, target_workers)
        }
        "hold" => {
            let current_workers = opt_u32(decision, "current_workers")?;
            (0, current_workers, current_workers)
        }
        "cooldown_active" => {
            let _retry_after_ms = decision.get("retry_after_ms").and_then(Value::as_u64)?;
            let current_workers = opt_u32(decision, "current_workers").unwrap_or(0);
            (0, current_workers, current_workers)
        }
        "budget_capped" => {
            let current_workers = opt_u32(decision, "current_workers")?;
            let _max_affordable = opt_u32(decision, "max_affordable_workers")?;
            (0, current_workers, current_workers)
        }
        _ => return None,
    };
    Some(AutoscaleDecisionView {
        pool_id,
        action: action.to_owned(),
        delta,
        current_workers,
        target_workers,
        reason,
    })
}

fn extract_claim_scope_path(scope: &Value) -> Option<String> {
    let path_val = scope.get("path")?;
    if let Some(s) = path_val.as_str() {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("whole") || trimmed.eq_ignore_ascii_case("whole_repo") {
            return Some(".".to_owned());
        }
        return (!trimmed.is_empty()).then(|| clean_inline_text(trimmed));
    }
    let obj = path_val.as_object()?;
    let inner = obj
        .get("path")
        .or_else(|| obj.get("unit"))
        .or_else(|| obj.get("subpath"))
        .and_then(Value::as_str)?;
    let cleaned = clean_inline_text(inner);
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Enrich [`ClaimRow::scope`] with `/scope/path/path` (or `.` for `"whole"`) when
/// `kiln-ui-core` only parsed the repository/machine target, ensuring same-repo path claims
/// remain distinct in Claims views and filters.
pub fn enrich_claim_scopes(claims: &mut [ClaimRow], value: &Value) {
    let raw_claims = value
        .get("claims")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let Some(entries) = raw_claims else {
        return;
    };
    let mut path_by_id: BTreeMap<String, String> = BTreeMap::new();
    for entry in entries {
        let Some(id) = entry.get("identity").and_then(Value::as_str) else {
            continue;
        };
        let Some(scope) = entry.get("scope") else {
            continue;
        };
        if let Some(path) = extract_claim_scope_path(scope) {
            path_by_id.insert(id.to_owned(), path);
        }
    }
    for claim in claims {
        if let Some(path) = path_by_id.get(&claim.identity)
            && !claim.scope.contains(' ')
        {
            claim.scope = format!("{} {path}", claim.scope);
        }
    }
}

#[must_use]
pub fn parse_claims_json(value: &Value) -> Vec<ClaimRow> {
    let mut claims = fleet_snapshot::parse_claims_json(&value.to_string());
    enrich_claim_scopes(&mut claims, value);
    claims
}

#[must_use]
pub fn parse_work_json(value: &Value) -> Vec<WorkRow> {
    fleet_snapshot::parse_work_json(&value.to_string())
}

fn parse_work_sources(value: Option<&Value>) -> Vec<String> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for src in arr {
        if let Some(raw) = src.as_str() {
            let cleaned = clean_inline_text(raw);
            if !cleaned.is_empty() {
                out.push(cleaned);
            }
            continue;
        }
        let Some(obj) = src.as_object() else {
            continue;
        };
        let kind = obj
            .get("kind")
            .and_then(Value::as_str)
            .map(clean_inline_text)
            .unwrap_or_default();
        let native_id = obj
            .get("native_id")
            .or_else(|| obj.get("slug"))
            .or_else(|| obj.get("id"))
            .or_else(|| obj.get("source").and_then(|s| s.get("id")))
            .and_then(Value::as_str)
            .map(clean_inline_text)
            .unwrap_or_default();
        let formatted = match (kind.is_empty(), native_id.is_empty()) {
            (false, false) => format!("{kind}: {native_id}"),
            (false, true) => kind,
            (true, false) => native_id,
            (true, true) => continue,
        };
        out.push(formatted);
    }
    out
}

/// Extract per-item [`WorkItemMeta`] and [`WorkQueueSummary`] from raw `/v1/work` JSON
/// (or the `"work"` object inside `/v1/snapshot`).
#[must_use]
pub fn parse_work_meta_and_summary(
    value: &Value,
) -> (BTreeMap<String, WorkItemMeta>, WorkQueueSummary) {
    let mut meta = BTreeMap::new();
    let ranked_arr = value.get("ranked").and_then(Value::as_array);
    let blocked_arr = value.get("blocked").and_then(Value::as_array);

    let ready_unclaimed = value
        .get("ready_unclaimed")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0);
    let total_ranked = value
        .get("total_ranked")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or_else(|| {
            ranked_arr
                .and_then(|arr| u32::try_from(arr.len()).ok())
                .unwrap_or(0)
        });
    let total_blocked = value
        .get("total_blocked")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or_else(|| {
            blocked_arr
                .and_then(|arr| u32::try_from(arr.len()).ok())
                .unwrap_or(0)
        });
    let truncated = value
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    for (key_name, rows) in [("ranked", ranked_arr), ("blocked", blocked_arr)] {
        let Some(rows) = rows else {
            continue;
        };
        for w in rows {
            if !w.is_object() {
                continue;
            }
            let repository = w
                .get("repository")
                .and_then(Value::as_str)
                .unwrap_or("repo");
            let title = w
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("(untitled)");
            let identity = w
                .get("identity")
                .or_else(|| w.get("work_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let work_id = identity.clone();
            let requested_outcome = w
                .get("requested_outcome")
                .and_then(Value::as_str)
                .map(|raw| {
                    raw.chars()
                        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
                        .collect::<String>()
                        .trim()
                        .to_owned()
                })
                .filter(|s| !s.is_empty());
            let revision = w.get("revision").and_then(Value::as_u64);
            let sources = parse_work_sources(w.get("sources"));
            let has_server_budget = w.get("exhausted").and_then(Value::as_bool).is_some();
            let exhausted = w.get("exhausted").and_then(Value::as_bool).unwrap_or(false);
            let attempt_count = w
                .get("attempt_count")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0);
            let budget_attempts = w
                .get("budget_attempts")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            let dispatch_target = w
                .get("dispatch_target")
                .and_then(Value::as_str)
                .unwrap_or_else(|| if key_name == "blocked" { "blocked" } else { "" })
                .to_owned();
            let deferral_reason = w
                .get("deferral_reason")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty());
            let permitted_paths = w
                .get("permitted_paths")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(clean_inline_text)
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let source_kind = w
                .get("source_kind")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .or_else(|| {
                    w.get("sources")
                        .and_then(Value::as_array)
                        .and_then(|arr| arr.first())
                        .and_then(|src| src.get("kind"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
                .unwrap_or_default();
            let blocked_reasons = w
                .get("reasons")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(clean_inline_text)
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let tenant = non_empty_json_string(w.get("tenant"));
            let owner = non_empty_json_string(
                w.get("owner")
                    .or_else(|| w.get("actor"))
                    .or_else(|| w.get("admitted_by")),
            );
            meta.entry(work_meta_key(repository, title))
                .or_insert(WorkItemMeta {
                    identity,
                    work_id,
                    requested_outcome,
                    revision,
                    sources,
                    exhausted,
                    attempt_count,
                    budget_attempts,
                    dispatch_target,
                    deferral_reason,
                    permitted_paths,
                    source_kind,
                    blocked_reasons,
                    has_server_budget,
                    tenant,
                    owner,
                });
        }
    }

    (
        meta,
        WorkQueueSummary {
            ready_unclaimed,
            total_ranked,
            total_blocked,
            truncated,
        },
    )
}

/// Fill missing [`WorkItemMeta`] fields from raw `/v1/attempts` and `/v1/dispatch/status`
/// payloads when talking to an older `kiln-fleet` server that omits rich `/v1/work` fields.
pub fn enrich_work_meta_with_fallbacks(
    work: &[WorkRow],
    meta: &mut BTreeMap<String, WorkItemMeta>,
    attempts_val: Option<&Value>,
    dispatch_val: Option<&Value>,
) {
    let mut deferred_by_work: BTreeMap<String, String> = BTreeMap::new();
    if let Some(items) = dispatch_val
        .and_then(|d| d.pointer("/last_tick/deferred"))
        .and_then(Value::as_array)
    {
        for item in items {
            if let (Some(work_id), Some(reason)) = (
                item.get("work").and_then(Value::as_str),
                item.get("reason").and_then(Value::as_str),
            ) {
                let cleaned = clean_inline_text(reason);
                if !cleaned.is_empty() {
                    deferred_by_work
                        .entry(work_id.to_owned())
                        .or_insert(cleaned);
                }
            }
        }
    }

    // (total_attempts, terminal_non_verified_attempts, has_active_attempt)
    let mut by_work_id: BTreeMap<String, (u32, u32, bool)> = BTreeMap::new();
    let mut by_repo_title: BTreeMap<String, (u32, u32, bool)> = BTreeMap::new();
    if let Some(rows) = attempts_val
        .and_then(|a| a.get("attempts"))
        .and_then(Value::as_array)
    {
        for a in rows {
            let phase = a
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_active = matches!(
                phase.as_str(),
                "claimed" | "executing" | "verifying" | "publishing" | "terminating"
            );
            let is_terminal_failure = matches!(phase.as_str(), "blocked" | "failed" | "cancelled");

            let record_counts = |acc: &mut (u32, u32, bool)| {
                acc.0 = acc.0.saturating_add(1);
                if is_terminal_failure {
                    acc.1 = acc.1.saturating_add(1);
                }
                if is_active {
                    acc.2 = true;
                }
            };

            if let Some(work_id) = a.get("work").and_then(Value::as_str) {
                record_counts(
                    by_work_id
                        .entry(work_id.to_owned())
                        .or_insert((0, 0, false)),
                );
            }
            if let (Some(repo), Some(title)) = (
                a.get("repository").and_then(Value::as_str),
                a.get("title").and_then(Value::as_str),
            ) {
                record_counts(
                    by_repo_title
                        .entry(work_meta_key(repo, title))
                        .or_insert((0, 0, false)),
                );
            }
        }
    }

    for w in work {
        let key = work_meta_key(&w.repository, &w.title);
        let entry = meta.entry(key.clone()).or_default();

        if entry.deferral_reason.is_none()
            && !entry.identity.is_empty()
            && let Some(reason) = deferred_by_work.get(&entry.identity)
        {
            entry.deferral_reason = Some(reason.clone());
        }

        if !entry.has_server_budget && attempts_val.is_some() {
            let counts = (!entry.identity.is_empty())
                .then(|| by_work_id.get(&entry.identity).copied())
                .flatten()
                .or_else(|| by_repo_title.get(&key).copied());
            if let Some((total, terminal_fail, has_active)) = counts {
                entry.attempt_count = total;
                if !w.blocked && !has_active && terminal_fail >= 2 {
                    entry.exhausted = true;
                }
            }
        }

        if entry
            .deferral_reason
            .as_deref()
            .is_some_and(|r| r.to_ascii_lowercase().contains("exhausted"))
        {
            entry.exhausted = true;
        }

        if entry.dispatch_target.is_empty() {
            entry.dispatch_target = if w.blocked {
                "blocked".to_owned()
            } else if w.interactive {
                "fleet".to_owned()
            } else {
                "lattice".to_owned()
            };
        }

        if entry.deferral_reason.is_none() {
            if entry.exhausted {
                entry.deferral_reason = Some("attempt budget exhausted".to_owned());
            } else if !w.blocked && !w.interactive {
                entry.deferral_reason =
                    Some("work does not permit interactive_agent; left for Lattice".to_owned());
            }
        }
    }
}

#[must_use]
pub fn parse_windows_json(machine: &str, value: &Value) -> Vec<PaneRow> {
    fleet_snapshot::parse_windows_json(machine, &value.to_string())
}

fn non_empty_json_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
}

/// Parse rich additive [`HerdrPaneMeta`] records directly from `GET /v1/machines/{host}/windows`
/// JSON, preferring typed [`WireHerdrPane`] deserialization (which omits raw `terminal_title`)
/// while gracefully falling back when talking to legacy servers that only return
/// `pane_id`, `workspace_id`, and `tab_id` or older field aliases.
#[must_use]
pub fn parse_windows_meta_json(machine: &str, value: &Value) -> Vec<HerdrPaneMeta> {
    let Some(rows) = value
        .get("windows")
        .or_else(|| value.get("panes"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    rows.iter()
        .filter(|w| w.as_object().is_some())
        .map(|w| {
            if let Ok(dto) = serde_json::from_value::<WireHerdrPane>(w.clone()) {
                let pane_id = clean_inline_text(&dto.pane_id);
                if !pane_id.is_empty() {
                    let workspace_id = {
                        let cleaned = clean_inline_text(&dto.workspace_id);
                        if cleaned.is_empty() {
                            non_empty_json_string(w.get("workspace")).unwrap_or_default()
                        } else {
                            cleaned
                        }
                    };
                    let tab_id = {
                        let cleaned = clean_inline_text(&dto.tab_id);
                        if cleaned.is_empty() {
                            non_empty_json_string(w.get("tab")).unwrap_or_default()
                        } else {
                            cleaned
                        }
                    };
                    let agent_status = clean_opt_string(dto.agent_status)
                        .or_else(|| non_empty_json_string(w.get("status")));
                    let agent = clean_opt_string(dto.agent)
                        .or_else(|| non_empty_json_string(w.get("display_agent")));
                    let seen = dto.seen.unwrap_or_else(|| {
                        !agent_status
                            .as_deref()
                            .is_some_and(|s| s.eq_ignore_ascii_case("done"))
                    });
                    let scroll = dto.scroll.map(|s| HerdrScrollMetrics {
                        offset_from_bottom: u64::from(s.offset_from_bottom),
                        max_offset_from_bottom: u64::from(s.max_offset_from_bottom),
                        viewport_rows: u64::from(s.viewport_rows),
                    });
                    return HerdrPaneMeta {
                        machine: machine.to_owned(),
                        pane_id,
                        workspace_id,
                        tab_id,
                        agent_status,
                        agent,
                        name: clean_opt_string(dto.name),
                        pane_label: clean_opt_string(dto.pane_label),
                        cwd: clean_opt_string(dto.cwd),
                        foreground_cwd: clean_opt_string(dto.foreground_cwd),
                        focused: dto.focused.unwrap_or(false),
                        seen,
                        terminal_title: None,
                        terminal_title_stripped: clean_opt_string(dto.terminal_title_stripped),
                        scroll,
                        revision: dto.revision,
                        terminal_id: clean_opt_string(dto.terminal_id),
                    };
                }
            }

            let pane_id = non_empty_json_string(
                w.get("pane_id")
                    .or_else(|| w.get("id"))
                    .or_else(|| w.get("terminal_id")),
            )
            .unwrap_or_else(|| "pane".to_owned());
            let workspace_id =
                non_empty_json_string(w.get("workspace_id").or_else(|| w.get("workspace")))
                    .unwrap_or_default();
            let tab_id =
                non_empty_json_string(w.get("tab_id").or_else(|| w.get("tab"))).unwrap_or_default();
            let agent_status =
                non_empty_json_string(w.get("agent_status").or_else(|| w.get("status")));
            let agent = non_empty_json_string(w.get("agent").or_else(|| w.get("display_agent")));
            let name = non_empty_json_string(w.get("name"));
            let pane_label = non_empty_json_string(w.get("pane_label").or_else(|| w.get("label")));
            let cwd = non_empty_json_string(w.get("cwd"));
            let foreground_cwd = non_empty_json_string(w.get("foreground_cwd"));
            let focused = w.get("focused").and_then(Value::as_bool).unwrap_or(false);
            let seen = w.get("seen").and_then(Value::as_bool).unwrap_or_else(|| {
                !agent_status
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("done"))
            });
            let terminal_title =
                non_empty_json_string(w.get("terminal_title").or_else(|| w.get("title")));
            let terminal_title_stripped = non_empty_json_string(w.get("terminal_title_stripped"));
            let scroll = w
                .get("scroll")
                .and_then(Value::as_object)
                .map(|s| HerdrScrollMetrics {
                    offset_from_bottom: s
                        .get("offset_from_bottom")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    max_offset_from_bottom: s
                        .get("max_offset_from_bottom")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    viewport_rows: s.get("viewport_rows").and_then(Value::as_u64).unwrap_or(0),
                });
            let revision = w.get("revision").and_then(Value::as_u64);
            let terminal_id = non_empty_json_string(w.get("terminal_id"));

            HerdrPaneMeta {
                machine: machine.to_owned(),
                pane_id,
                workspace_id,
                tab_id,
                agent_status,
                agent,
                name,
                pane_label,
                cwd,
                foreground_cwd,
                focused,
                seen,
                terminal_title,
                terminal_title_stripped,
                scroll,
                revision,
                terminal_id,
            }
        })
        .collect()
}

#[must_use]
pub fn parse_attempts_json(value: &Value) -> Vec<AttemptRow> {
    let Some(rows) = value.get("attempts").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .map(|a| {
            let attempt_id = a
                .get("attempt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let repository = a
                .get("repository")
                .and_then(Value::as_str)
                .unwrap_or("repo")
                .to_owned();
            let phase = a
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let state = a
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let fence = a.get("fence").and_then(Value::as_u64).unwrap_or(0);
            let machine = a
                .pointer("/session/machine")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let agent_name = a
                .pointer("/session/agent_name")
                .and_then(Value::as_str)
                .unwrap_or("agent")
                .to_owned();
            let kind = a
                .pointer("/session/kind")
                .and_then(Value::as_str)
                .unwrap_or("agent")
                .to_owned();
            let pane_id = non_empty_json_string(
                a.pointer("/session/workspace/pane")
                    .or_else(|| a.pointer("/session/pane_id"))
                    .or_else(|| a.pointer("/session/pane"))
                    .or_else(|| a.get("pane_id"))
                    .or_else(|| a.get("pane")),
            );
            let workspace_id = non_empty_json_string(
                a.pointer("/session/workspace/herdr_workspace")
                    .or_else(|| a.pointer("/session/workspace_id"))
                    .or_else(|| a.get("workspace_id")),
            );
            AttemptRow {
                attempt_id,
                repository,
                phase,
                state,
                machine,
                agent_name,
                kind,
                fence,
                pane_id,
                workspace_id,
            }
        })
        .collect()
}

/// Pure offline workflow-equivalence & 4-version `(O, A, B, M)` semantic-merge
/// checker so Egglog verification works even when disconnected from `kiln.blr.dev`.
pub fn verify_egglog_offline(payload_json: &str) -> Result<String, String> {
    let parsed: Value =
        serde_json::from_str(payload_json).map_err(|err| format!("Invalid JSON: {err}"))?;
    let mode = parsed.get("mode").and_then(Value::as_str).ok_or_else(|| {
        "Missing `mode` (expected workflow_equivalence or semantic_merge)".to_owned()
    })?;
    match mode {
        "workflow_equivalence" => {
            let old = parsed
                .get("old")
                .ok_or_else(|| "Missing `old` workflow object".to_owned())?;
            let new = parsed
                .get("new")
                .ok_or_else(|| "Missing `new` workflow object".to_owned())?;
            let c_old = canonicalize_workflow(old);
            let c_new = canonicalize_workflow(new);
            let verdict = if c_old == c_new {
                "verified"
            } else {
                "counterexample"
            };
            let receipt = serde_json::json!({
                "engine": "local-offline-canonicalizer",
                "mode": "workflow_equivalence",
                "verdict": verdict,
                "equivalent": c_old == c_new,
                "non_claim": "Local offline structural/set-invariant equivalence check; use remote POST /api/verify/egglog for full e-graph proof receipts."
            });
            serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())
        }
        "semantic_merge" => {
            let o = parsed
                .get("base")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `base`".to_owned())?;
            let a = parsed
                .get("variant_a")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `variant_a`".to_owned())?;
            let b = parsed
                .get("variant_b")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `variant_b`".to_owned())?;
            let m = parsed
                .get("candidate")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `candidate`".to_owned())?;
            let mut keys = std::collections::BTreeSet::new();
            for map in [o, a, b, m] {
                for k in map.keys() {
                    keys.insert(k.as_str());
                }
            }
            let mut counterexamples = Vec::new();
            for k in keys {
                let (vo, va, vb, vm) = (o.get(k), a.get(k), b.get(k), m.get(k));
                if va != vo && vb != vo && va != vb {
                    counterexamples.push(format!(
                        "key `{k}`: conflicting edits in variant_a and variant_b"
                    ));
                } else if va != vo && vm != va {
                    counterexamples.push(format!("key `{k}`: variant_a edit dropped in candidate"));
                } else if vb != vo && vm != vb {
                    counterexamples.push(format!("key `{k}`: variant_b edit dropped in candidate"));
                } else if va == vo && vb == vo && vm != vo {
                    counterexamples.push(format!(
                        "key `{k}`: unrequested drift introduced in candidate"
                    ));
                }
            }
            let verdict = if counterexamples.is_empty() {
                "verified"
            } else {
                "counterexample"
            };
            let receipt = serde_json::json!({
                "engine": "local-offline-4version-merge",
                "mode": "semantic_merge",
                "verdict": verdict,
                "counterexamples": counterexamples,
            });
            serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())
        }
        other => Err(format!("Unsupported mode `{other}`")),
    }
}

fn canonicalize_workflow(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if k == "depends_on"
                    && let Some(arr) = v.as_array()
                {
                    let mut set: Vec<String> = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect();
                    set.sort();
                    set.dedup();
                    out.insert(
                        k.clone(),
                        Value::Array(set.into_iter().map(Value::String).collect()),
                    );
                } else {
                    out.insert(k.clone(), canonicalize_workflow(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_workflow).collect()),
        other => other.clone(),
    }
}

/// Format a crisp headless summary for `--once` smoke mode.
#[must_use]
pub fn format_plain_snapshot(url: &str, snap: &CockpitSnapshot) -> String {
    let mut out = String::new();
    let oidc_tag = match &snap.workload_identity {
        Some(wi) => format!(
            " · oidc: {} ({}k)",
            wi.active_kid.as_deref().unwrap_or("none"),
            wi.key_count
        ),
        None => String::new(),
    };
    out.push_str(&format!(
        "KILN COCKPIT GUI --once ({url}) · RV:{} · dispatch: {} · machines: {} · claims: {} · work: {} · panes: {} · finalizers: {} · tokens: {} · approvals: {}{oidc_tag}\n",
        snap.head_rv,
        snap.dispatch_state,
        snap.machines.len(),
        snap.claims.len(),
        snap.work.len(),
        snap.panes.len(),
        snap.finalizers.len(),
        snap.tokens.len(),
        snap.approvals.len(),
    ));
    if let Some(err) = &snap.error {
        out.push_str(&format!("ERROR: {err}\n"));
        return out;
    }
    for m in &snap.machines {
        let state = if m.draining {
            "draining"
        } else {
            m.health.as_str()
        };
        let drift = m.drift_state.as_deref().unwrap_or("unknown");
        let pause = if m.pause_reason.is_some() {
            " [PAUSED]"
        } else {
            ""
        };
        let pressure = match (m.cpu_pct, m.mem_pct, m.gpu_pct) {
            (Some(c), Some(mem), Some(g)) => format!("CPU {c}% · RAM {mem}% · GPU {g}%"),
            (Some(c), Some(mem), None) => format!("CPU {c}% · RAM {mem}%"),
            _ => "no pressure sample".to_owned(),
        };
        let cond_summary = format_machine_conditions_summary(&m.conditions);
        let cond_suffix = if cond_summary.is_empty() {
            String::new()
        } else {
            format!(" · cond[{cond_summary}]")
        };
        out.push_str(&format!(
            "  - {:<18} {:<11} [{drift}]{pause} taints={} {pressure} (slots {}/{}){cond_suffix}\n",
            m.name, state, m.taint_count, m.free_slots, m.cap_slots
        ));
    }
    out
}

/// Summarize all valid OSC 7501 reports found inside a captured terminal stream
/// using `kiln_ui_core::terminal_protocol`.
#[must_use]
pub fn summarize_pane_osc7501(stream: &str) -> Option<String> {
    let events = extract_osc7501_sequences(stream);
    if events.is_empty() {
        return None;
    }
    let mut store = ProgramStatusStore::default();
    events.into_iter().for_each(|ev| store.apply(ev));
    let active = store.active_records();
    if active.is_empty() {
        return Some("OSC 7501: cleared".to_owned());
    }
    let summary = active
        .into_iter()
        .map(|rec| {
            let app = store.effective_app(rec.id.as_deref()).unwrap_or("agent");
            match rec.msg.as_deref().filter(|m| !m.is_empty()) {
                Some(msg) => format!("{app}:{} ({msg})", rec.state.as_str()),
                None => format!("{app}:{}", rec.state.as_str()),
            }
        })
        .collect::<Vec<_>>()
        .join(" | ");
    Some(format!("OSC 7501: {summary}"))
}

fn percent_encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn clean_string_list(arr: Option<&Vec<Value>>) -> Vec<String> {
    arr.map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(clean_inline_text)
            .filter(|s| !s.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

const fn project_mode_str(mode: ProjectMode) -> &'static str {
    match mode {
        ProjectMode::Observed => "observed",
        ProjectMode::Dispatchable => "dispatchable",
    }
}

const fn project_source_str(source: ProjectSource) -> &'static str {
    match source {
        ProjectSource::Static => "static",
        ProjectSource::Dynamic => "dynamic",
    }
}

const fn cairn_stage_str(stage: CairnStage) -> &'static str {
    match stage {
        CairnStage::Proposal => "proposal",
        CairnStage::Design => "design",
        CairnStage::Tasks => "tasks",
        CairnStage::Ready => "ready",
        CairnStage::Archived => "archived",
    }
}

/// Parse `GET {prefix}/projects` JSON into typed [`ProjectRecordView`] rows,
/// preferring [`ProjectRecordDto`] deserialization with graceful legacy fallback.
/// Returns an empty list on missing/unexpected payloads.
#[must_use]
pub fn parse_projects_json(value: &Value) -> Vec<ProjectRecordView> {
    let items = value
        .get("projects")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let Some(arr) = items else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            if let Ok(dto) = serde_json::from_value::<ProjectRecordDto>(item.clone()) {
                let repository = clean_inline_text(&dto.repository);
                if !repository.is_empty() {
                    let project = {
                        let cleaned = clean_inline_text(&dto.project);
                        if cleaned.is_empty() {
                            repository
                                .rsplit('/')
                                .next()
                                .unwrap_or(&repository)
                                .to_owned()
                        } else {
                            cleaned
                        }
                    };
                    return Some(ProjectRecordView {
                        repository,
                        project,
                        checkout: clean_opt_string(dto.checkout),
                        mode: project_mode_str(dto.mode).to_owned(),
                        source: project_source_str(dto.source).to_owned(),
                        enabled: dto.enabled,
                        cairn_detected: dto.cairn_detected,
                        added_at_ms: dto.added_at_ms,
                    });
                }
                return None;
            }
            let obj = item.as_object()?;
            let repository = obj
                .get("repository")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())?;
            let project = obj
                .get("project")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    repository
                        .rsplit('/')
                        .next()
                        .unwrap_or(&repository)
                        .to_owned()
                });
            let checkout = obj
                .get("checkout")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty());
            let mode = obj
                .get("mode")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "observed".to_owned())
                .to_ascii_lowercase();
            let source = obj
                .get("source")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "dynamic".to_owned())
                .to_ascii_lowercase();
            let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            let cairn_detected = obj
                .get("cairn_detected")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let added_at_ms = obj.get("added_at_ms").and_then(Value::as_u64).unwrap_or(0);
            Some(ProjectRecordView {
                repository,
                project,
                checkout,
                mode,
                source,
                enabled,
                cairn_detected,
                added_at_ms,
            })
        })
        .collect()
}

/// Parse `GET {prefix}/cairn/changes` JSON into typed [`CairnChangeSummaryView`] rows,
/// preferring [`CairnChangeSummaryDto`] deserialization with graceful legacy fallback.
/// Returns an empty list on missing/unexpected payloads.
#[must_use]
pub fn parse_cairn_changes_json(value: &Value) -> Vec<CairnChangeSummaryView> {
    let items = value
        .get("changes")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let Some(arr) = items else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            if let Ok(dto) = serde_json::from_value::<CairnChangeSummaryDto>(item.clone()) {
                let repository = clean_inline_text(&dto.repository);
                let change_id = clean_inline_text(&dto.change_id);
                if repository.is_empty() || change_id.is_empty() {
                    return None;
                }
                let stage = cairn_stage_str(dto.stage).to_owned();
                let archived = dto.archived || dto.stage == CairnStage::Archived;
                let depends_on = dto
                    .depends_on
                    .into_iter()
                    .map(|s| clean_inline_text(&s))
                    .filter(|s| !s.is_empty())
                    .collect();
                return Some(CairnChangeSummaryView {
                    repository,
                    change_id,
                    stage,
                    archived,
                    has_proposal: dto.has_proposal,
                    has_design: dto.has_design,
                    has_tasks: dto.has_tasks,
                    task_done: dto.task_done,
                    task_total: dto.task_total,
                    depends_on,
                    summary: clean_inline_text(&dto.summary),
                    updated_ms: dto.updated_ms,
                });
            }
            let obj = item.as_object()?;
            let repository = obj
                .get("repository")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())?;
            let change_id = obj
                .get("change_id")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())?;
            let archived = obj
                .get("archived")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let stage = obj
                .get("stage")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| {
                    if archived {
                        "archived".to_owned()
                    } else {
                        "proposal".to_owned()
                    }
                });
            let has_proposal = obj
                .get("has_proposal")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let has_design = obj
                .get("has_design")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let has_tasks = obj
                .get("has_tasks")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let task_done = obj
                .get("task_done")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            let task_total = obj
                .get("task_total")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            let depends_on = clean_string_list(obj.get("depends_on").and_then(Value::as_array));
            let summary = obj
                .get("summary")
                .and_then(Value::as_str)
                .map(clean_inline_text)
                .unwrap_or_default();
            let updated_ms = obj.get("updated_ms").and_then(Value::as_u64).unwrap_or(0);
            let archived = archived || stage == "archived";
            Some(CairnChangeSummaryView {
                repository,
                change_id,
                stage,
                archived,
                has_proposal,
                has_design,
                has_tasks,
                task_done,
                task_total,
                depends_on,
                summary,
                updated_ms,
            })
        })
        .collect()
}

/// Parse `GET {prefix}/cairn/detail` JSON into a [`CairnChangeDetailView`],
/// preferring [`CairnChangeDetailDto`] deserialization with graceful legacy fallback.
#[must_use]
pub fn parse_cairn_detail_json(value: &Value) -> Option<CairnChangeDetailView> {
    if let Ok(dto) = serde_json::from_value::<CairnChangeDetailDto>(value.clone()) {
        let repository = clean_inline_text(&dto.repository);
        let change_id = clean_inline_text(&dto.change_id);
        if repository.is_empty() || change_id.is_empty() {
            return None;
        }
        let stage = cairn_stage_str(dto.stage).to_owned();
        let archived = dto.archived || dto.stage == CairnStage::Archived;
        let task_items = dto
            .task_items
            .into_iter()
            .filter_map(|item| {
                let text = clean_inline_text(&item.text);
                if text.is_empty() {
                    return None;
                }
                Some(CairnTaskItemView {
                    index: item.index,
                    done: item.done,
                    text,
                })
            })
            .collect();
        let depends_on = dto
            .depends_on
            .into_iter()
            .map(|s| clean_inline_text(&s))
            .filter(|s| !s.is_empty())
            .collect();
        let specs = dto
            .specs
            .into_iter()
            .map(|s| clean_inline_text(&s))
            .filter(|s| !s.is_empty())
            .collect();
        let proposal_blake3 = non_empty_json_string(value.get("proposal_blake3"))
            .or_else(|| (!dto.proposal.is_empty()).then(|| compute_artifact_blake3(&dto.proposal)));
        let design_blake3 = non_empty_json_string(value.get("design_blake3"))
            .or_else(|| (!dto.design.is_empty()).then(|| compute_artifact_blake3(&dto.design)));
        let tasks_blake3 = non_empty_json_string(value.get("tasks_blake3"))
            .or_else(|| (!dto.tasks.is_empty()).then(|| compute_artifact_blake3(&dto.tasks)));
        return Some(CairnChangeDetailView {
            repository,
            change_id,
            stage,
            archived,
            proposal: dto.proposal,
            design: dto.design,
            tasks: dto.tasks,
            proposal_blake3,
            design_blake3,
            tasks_blake3,
            task_items,
            depends_on,
            specs,
        });
    }
    let obj = value.as_object()?;
    let repository = obj
        .get("repository")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let change_id = obj
        .get("change_id")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let archived = obj
        .get("archived")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let stage = obj
        .get("stage")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| {
            if archived {
                "archived".to_owned()
            } else {
                "proposal".to_owned()
            }
        });
    let proposal = obj
        .get("proposal")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let design = obj
        .get("design")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let tasks = obj
        .get("tasks")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let task_items = obj
        .get("task_items")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .enumerate()
                .filter_map(|(fallback_idx, item)| {
                    let row = item.as_object()?;
                    let text = row
                        .get("text")
                        .and_then(Value::as_str)
                        .map(clean_inline_text)
                        .filter(|s| !s.is_empty())?;
                    let done = row.get("done").and_then(Value::as_bool).unwrap_or(false);
                    let index = row
                        .get("index")
                        .and_then(Value::as_u64)
                        .and_then(|v| usize::try_from(v).ok())
                        .unwrap_or(fallback_idx);
                    Some(CairnTaskItemView { index, done, text })
                })
                .collect()
        })
        .unwrap_or_default();
    let depends_on = clean_string_list(obj.get("depends_on").and_then(Value::as_array));
    let specs = clean_string_list(obj.get("specs").and_then(Value::as_array));
    let proposal_blake3 = non_empty_json_string(obj.get("proposal_blake3"))
        .or_else(|| (!proposal.is_empty()).then(|| compute_artifact_blake3(&proposal)));
    let design_blake3 = non_empty_json_string(obj.get("design_blake3"))
        .or_else(|| (!design.is_empty()).then(|| compute_artifact_blake3(&design)));
    let tasks_blake3 = non_empty_json_string(obj.get("tasks_blake3"))
        .or_else(|| (!tasks.is_empty()).then(|| compute_artifact_blake3(&tasks)));
    let archived = archived || stage == "archived";
    Some(CairnChangeDetailView {
        repository,
        change_id,
        stage,
        archived,
        proposal,
        design,
        tasks,
        proposal_blake3,
        design_blake3,
        tasks_blake3,
        task_items,
        depends_on,
        specs,
    })
}

/// Parse `POST {prefix}/cairn/validate` JSON into a [`CairnValidationResultView`],
/// preferring [`CairnValidationResultDto`] deserialization with graceful legacy fallback.
#[must_use]
pub fn parse_cairn_validation_json(value: &Value) -> Option<CairnValidationResultView> {
    if let Ok(dto) = serde_json::from_value::<CairnValidationResultDto>(value.clone()) {
        let repository = clean_inline_text(&dto.repository);
        let change_id = clean_inline_text(&dto.change_id);
        if repository.is_empty() || change_id.is_empty() {
            return None;
        }
        let errors = dto
            .errors
            .into_iter()
            .map(|s| clean_inline_text(&s))
            .filter(|s| !s.is_empty())
            .collect();
        let warnings = dto
            .warnings
            .into_iter()
            .map(|s| clean_inline_text(&s))
            .filter(|s| !s.is_empty())
            .collect();
        return Some(CairnValidationResultView {
            repository,
            change_id,
            passed: dto.passed,
            stage: cairn_stage_str(dto.stage).to_owned(),
            errors,
            warnings,
            task_done: dto.task_done,
            task_total: dto.task_total,
        });
    }
    let obj = value.as_object()?;
    let repository = obj
        .get("repository")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let change_id = obj
        .get("change_id")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let passed = obj.get("passed").and_then(Value::as_bool)?;
    let stage = obj
        .get("stage")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "proposal".to_owned());
    let errors = clean_string_list(obj.get("errors").and_then(Value::as_array));
    let warnings = clean_string_list(obj.get("warnings").and_then(Value::as_array));
    let task_done = obj
        .get("task_done")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let task_total = obj
        .get("task_total")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    Some(CairnValidationResultView {
        repository,
        change_id,
        passed,
        stage,
        errors,
        warnings,
        task_done,
        task_total,
    })
}

/// Classify a Cairn change's lifecycle stage into a semantic [`SignalTone`].
#[must_use]
pub fn classify_cairn_stage_tone(stage: &str, archived: bool) -> SignalTone {
    if archived || stage.eq_ignore_ascii_case("archived") {
        return SignalTone::Queued;
    }
    match stage.to_ascii_lowercase().as_str() {
        "ready" => SignalTone::Success,
        "tasks" => SignalTone::Info,
        "design" => SignalTone::Warning,
        _ => SignalTone::Queued,
    }
}

/// Summarize Cairn changes by lifecycle stage (`proposal`, `design`, `tasks`, `ready`, `archived`).
#[must_use]
pub fn summarize_cairn_stages(changes: &[CairnChangeSummaryView]) -> CairnStageCounts {
    let mut counts = CairnStageCounts {
        total: changes.len(),
        ..CairnStageCounts::default()
    };
    for c in changes {
        if c.archived || c.stage.eq_ignore_ascii_case("archived") {
            counts.archived = counts.archived.saturating_add(1);
            continue;
        }
        counts.total_active = counts.total_active.saturating_add(1);
        match c.stage.to_ascii_lowercase().as_str() {
            "ready" => counts.ready = counts.ready.saturating_add(1),
            "tasks" => counts.tasks = counts.tasks.saturating_add(1),
            "design" => counts.design = counts.design.saturating_add(1),
            _ => counts.proposal = counts.proposal.saturating_add(1),
        }
    }
    counts
}

/// Summarize unique repositories across Cairn changes, ordered by count descending
/// then repository name ascending.
#[must_use]
pub fn summarize_cairn_repos(changes: &[CairnChangeSummaryView]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for c in changes {
        let repo = c.repository.trim();
        if repo.is_empty() {
            continue;
        }
        *counts.entry(repo.to_owned()).or_insert(0) += 1;
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Returns `true` when `filter` matches a project's repository, slug, checkout path, mode, or source.
#[must_use]
pub fn project_matches_filter(project: &ProjectRecordView, filter: &str) -> bool {
    matches_filter(filter, &project.repository)
        || matches_filter(filter, &project.project)
        || matches_filter(filter, &project.mode)
        || matches_filter(filter, &project.source)
        || project
            .checkout
            .as_deref()
            .is_some_and(|path| matches_filter(filter, path))
}

/// Filter and deterministically sort Cairn changes by stage pill, repository chip, and text filter.
#[must_use]
pub fn filter_cairn_changes<'a>(
    changes: &'a [CairnChangeSummaryView],
    stage: CairnStageFilter,
    repo_filter: Option<&str>,
    text_filter: &str,
) -> Vec<&'a CairnChangeSummaryView> {
    let repo_chip = repo_filter.map(str::trim).filter(|r| !r.is_empty());
    let mut out: Vec<&'a CairnChangeSummaryView> = changes
        .iter()
        .filter(|c| {
            if let Some(repo) = repo_chip
                && c.repository != repo
            {
                return false;
            }
            let is_archived = c.archived || c.stage.eq_ignore_ascii_case("archived");
            let stage_ok = match stage {
                CairnStageFilter::All => !is_archived,
                CairnStageFilter::Archived => is_archived,
                CairnStageFilter::Proposal => {
                    !is_archived && c.stage.eq_ignore_ascii_case("proposal")
                }
                CairnStageFilter::Design => !is_archived && c.stage.eq_ignore_ascii_case("design"),
                CairnStageFilter::Tasks => !is_archived && c.stage.eq_ignore_ascii_case("tasks"),
                CairnStageFilter::Ready => !is_archived && c.stage.eq_ignore_ascii_case("ready"),
            };
            if !stage_ok {
                return false;
            }
            matches_filter(text_filter, &c.repository)
                || matches_filter(text_filter, &c.change_id)
                || matches_filter(text_filter, &c.stage)
                || matches_filter(text_filter, &c.summary)
                || c.depends_on.iter().any(|d| matches_filter(text_filter, d))
        })
        .collect();
    out.sort_by(|a, b| {
        let a_arch = a.archived || a.stage.eq_ignore_ascii_case("archived");
        let b_arch = b.archived || b.stage.eq_ignore_ascii_case("archived");
        a_arch
            .cmp(&b_arch)
            .then_with(|| b.updated_ms.cmp(&a.updated_ms))
            .then_with(|| a.repository.cmp(&b.repository))
            .then_with(|| a.change_id.cmp(&b.change_id))
    });
    out
}

/// Merge active Cairn changes with lazily cached archived Cairn changes,
/// deduplicating by `(repository, change_id)` so active entries take precedence.
#[must_use]
pub fn merge_active_and_archived_cairn_changes(
    active: Vec<CairnChangeSummaryView>,
    archived: &[CairnChangeSummaryView],
) -> Vec<CairnChangeSummaryView> {
    let mut seen: std::collections::BTreeSet<(String, String)> = active
        .iter()
        .map(|c| (c.repository.clone(), c.change_id.clone()))
        .collect();
    let mut merged = active;
    for chg in archived {
        let key = (chg.repository.clone(), chg.change_id.clone());
        if seen.insert(key) {
            merged.push(chg.clone());
        }
    }
    merged
}

fn validate_repo_slug(raw: &str) -> Result<RepoSlug, String> {
    RepoSlug::parse(raw.trim())
}

fn validate_project_slug(raw: &str) -> Result<String, String> {
    let cleaned = clean_inline_text(raw);
    if cleaned.is_empty()
        || cleaned.len() > MAX_PROJECT_SLUG_CHARS
        || cleaned.contains("..")
        || !cleaned
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(format!(
            "Project slug must be 1..={MAX_PROJECT_SLUG_CHARS} safe slug characters."
        ));
    }
    Ok(cleaned)
}

fn validate_project_checkout(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw_str) = raw else {
        return Ok(None);
    };
    if raw_str.chars().any(char::is_control) {
        return Err("Checkout path contains disallowed control characters.".to_owned());
    }
    let cleaned = raw_str.trim();
    if cleaned.is_empty() {
        return Ok(None);
    }
    if cleaned.len() > MAX_PROJECT_CHECKOUT_BYTES {
        return Err(format!(
            "Checkout path exceeds {MAX_PROJECT_CHECKOUT_BYTES} bytes."
        ));
    }
    if !cleaned.starts_with('/') || cleaned.split('/').any(|seg| seg == "..") {
        return Err("Checkout path must be an absolute path without '..' segments.".to_owned());
    }
    Ok(Some(cleaned.to_owned()))
}

fn validate_cairn_change_id(raw: &str) -> Result<CairnChangeId, String> {
    CairnChangeId::parse(raw.trim())
}

fn parse_project_mode(raw: &str) -> Result<ProjectMode, String> {
    match clean_inline_text(raw).to_ascii_lowercase().as_str() {
        "observed" => Ok(ProjectMode::Observed),
        "dispatchable" => Ok(ProjectMode::Dispatchable),
        _ => Err("Project mode must be 'observed' or 'dispatchable'.".to_owned()),
    }
}

fn parse_cairn_artifact_kind(raw: &str) -> Result<CairnArtifactKind, String> {
    match clean_inline_text(raw).to_ascii_lowercase().as_str() {
        "proposal" => Ok(CairnArtifactKind::Proposal),
        "design" => Ok(CairnArtifactKind::Design),
        "tasks" => Ok(CairnArtifactKind::Tasks),
        _ => Err("Artifact must be 'proposal', 'design', or 'tasks'.".to_owned()),
    }
}

fn parse_cairn_depend_action(raw: &str) -> Result<CairnDependAction, String> {
    match clean_inline_text(raw).to_ascii_lowercase().as_str() {
        "add" => Ok(CairnDependAction::Add),
        "remove" => Ok(CairnDependAction::Remove),
        _ => Err("Dependency action must be 'add' or 'remove'.".to_owned()),
    }
}

/// Build the relative API subpath for `GET {prefix}/cairn/detail`.
pub fn build_cairn_detail_subpath(
    repository: &str,
    change_id: &str,
    archived: bool,
) -> Result<String, String> {
    let repo = validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    Ok(format!(
        "/cairn/detail?repository={}&change={}&archived={archived}",
        percent_encode_query_component(repo.as_str()),
        percent_encode_query_component(cid.as_str()),
    ))
}

/// Validate the View 6 `+ ENROLL PROJECT` form and mint a sealed [`PendingMutation::EnrollProject`].
pub fn validate_project_enroll_form(
    auth: &CallerAuthContext<'_>,
    form: &ProjectEnrollForm,
    expected_rv: Option<u64>,
) -> Result<PendingMutation, String> {
    let project = validate_project_slug(&form.project)?;
    let checkout = validate_project_checkout(Some(&form.checkout))?;
    let witness = prove_project_enroll(auth, &form.repository, &project, checkout.as_deref())
        .map_err(|b| b.reason())?;
    let mode = if form.dispatchable {
        project_mode_str(ProjectMode::Dispatchable).to_owned()
    } else {
        project_mode_str(ProjectMode::Observed).to_owned()
    };
    Ok(PendingMutation::EnrollProject {
        witness,
        mode,
        expected_rv,
    })
}

/// Validate the View 6 `+ NEW CAIRN CHANGE` form and mint a sealed [`PendingMutation::CairnCreate`].
pub fn validate_cairn_create_form(
    auth: &CallerAuthContext<'_>,
    projects: &[ProjectRecordView],
    existing_changes: &[CairnChangeSummaryView],
    form: &CairnCreateForm,
) -> Result<PendingMutation, String> {
    if form
        .request
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))
    {
        return Err("Problem / request contains disallowed control characters.".to_owned());
    }
    let request = form.request.trim().to_owned();
    if request.is_empty() {
        return Err("Problem / request must not be empty.".to_owned());
    }
    if request.len() > MAX_CAIRN_REQUEST_BYTES {
        return Err(format!(
            "Problem / request exceeds {MAX_CAIRN_REQUEST_BYTES} bytes."
        ));
    }
    let has_checkout = project_has_checkout(projects, &form.repository);
    let already_exists = existing_changes.iter().any(|c| {
        !c.archived
            && !c.stage.eq_ignore_ascii_case("archived")
            && c.repository
                .trim()
                .eq_ignore_ascii_case(form.repository.trim())
            && c.change_id == form.change_id.trim()
    });
    let title_line: String = request
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(&request)
        .trim()
        .chars()
        .take(200)
        .collect();
    let witness = prove_cairn_create(
        auth,
        &form.repository,
        &form.change_id,
        has_checkout,
        already_exists,
        &title_line,
    )
    .map_err(|b| b.reason())?;
    let domain = clean_inline_text(&form.domain);
    let domain_opt = if domain.is_empty() {
        None
    } else {
        Some(domain)
    };
    Ok(PendingMutation::CairnCreate {
        witness,
        request,
        domain: domain_opt,
    })
}

/// Validate View 6 Cairn promote-to-work-queue inputs and mint a sealed [`PendingMutation::CairnPromote`].
#[allow(clippy::too_many_arguments)]
pub fn validate_cairn_promote_inputs(
    auth: &CallerAuthContext<'_>,
    projects: &[ProjectRecordView],
    repository: &str,
    change_id: &str,
    archived: bool,
    validation_passed: bool,
    task_done: u32,
    task_total: u32,
    priority_raw: &str,
    interactive: bool,
    permitted_paths_raw: &str,
    budget_attempts_raw: &str,
) -> Result<PendingMutation, String> {
    let priority = u16::from(WorkPriority::parse(priority_raw)?.get());
    let budget_attempts = AttemptBudget::parse(budget_attempts_raw)?.get();
    let permitted_paths: Vec<String> = permitted_paths_raw
        .split(',')
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
        .collect();
    if permitted_paths.len() > MAX_WORK_PERMITTED_PATHS {
        return Err(format!(
            "At most {MAX_WORK_PERMITTED_PATHS} permitted paths are allowed."
        ));
    }
    let witness = prove_cairn_promote(
        auth,
        &CairnPromoteInput {
            repository,
            change_id,
            project_has_checkout: project_has_checkout(projects, repository),
            is_dispatchable: project_is_dispatchable(projects, repository),
            archived,
            validation_passed,
            task_done,
            task_total,
            priority,
            budget_attempts,
        },
    )
    .map_err(|b| b.reason())?;
    Ok(PendingMutation::CairnPromote {
        witness,
        interactive,
        permitted_paths,
    })
}

/// Build validated typed [`ProjectEnrollRequest`] for `POST {prefix}/projects/enroll`
/// with optional CAS `expected_rv`.
pub fn build_enroll_project_request_cas(
    repository: &str,
    project: &str,
    checkout: Option<&str>,
    mode: &str,
    expected_rv: Option<u64>,
) -> Result<ProjectEnrollRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let slug = validate_project_slug(project)?;
    let checkout_val = validate_project_checkout(checkout)?;
    let mode_val = parse_project_mode(mode)?;
    Ok(ProjectEnrollRequest {
        repository: repo,
        project: Some(slug),
        checkout: checkout_val,
        mode: mode_val,
        expected_rv,
    })
}

/// Build validated typed [`ProjectEnrollRequest`] for `POST {prefix}/projects/enroll`.
#[cfg(test)]
pub fn build_enroll_project_request(
    repository: &str,
    project: &str,
    checkout: Option<&str>,
    mode: &str,
) -> Result<ProjectEnrollRequest, String> {
    build_enroll_project_request_cas(repository, project, checkout, mode, None)
}

/// Build validated JSON payload for `POST {prefix}/projects/enroll`.
#[cfg(test)]
pub fn build_enroll_project_payload(
    repository: &str,
    project: &str,
    checkout: Option<&str>,
    mode: &str,
) -> Result<Value, String> {
    let req = build_enroll_project_request(repository, project, checkout, mode)?;
    serialize_wire_request(&req)
}

/// Build validated typed [`ProjectRemoveRequest`] for `POST {prefix}/projects/remove`
/// with optional CAS `expected_rv`.
pub fn build_remove_project_request_cas(
    repository: &str,
    cancel_queued_work: bool,
    expected_rv: Option<u64>,
) -> Result<ProjectRemoveRequest, String> {
    let repo = validate_repo_slug(repository)?;
    Ok(ProjectRemoveRequest {
        repository: repo,
        cancel_queued_work,
        expected_rv,
    })
}

/// Build validated typed [`ProjectRemoveRequest`] for `POST {prefix}/projects/remove`.
#[cfg(test)]
pub fn build_remove_project_request(
    repository: &str,
    cancel_queued_work: bool,
) -> Result<ProjectRemoveRequest, String> {
    build_remove_project_request_cas(repository, cancel_queued_work, None)
}

/// Build validated JSON payload for `POST {prefix}/projects/remove`.
#[cfg(test)]
pub fn build_remove_project_payload(
    repository: &str,
    cancel_queued_work: bool,
) -> Result<Value, String> {
    let req = build_remove_project_request(repository, cancel_queued_work)?;
    serialize_wire_request(&req)
}

/// Build validated typed [`CairnCreateRequest`] for `POST {prefix}/cairn/create`.
pub fn build_cairn_create_request(
    repository: &str,
    change_id: &str,
    request: &str,
    domain: Option<&str>,
) -> Result<CairnCreateRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    if request
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))
    {
        return Err("Problem / request contains disallowed control characters.".to_owned());
    }
    let cleaned_request = request.trim().to_owned();
    if cleaned_request.is_empty() {
        return Err("Problem / request must not be empty.".to_owned());
    }
    if cleaned_request.len() > MAX_CAIRN_REQUEST_BYTES {
        return Err(format!(
            "Problem / request exceeds {MAX_CAIRN_REQUEST_BYTES} bytes."
        ));
    }
    let cleaned_domain = domain.map(clean_inline_text).filter(|s| !s.is_empty());
    Ok(CairnCreateRequest {
        repository: repo,
        change_id: cid,
        request: cleaned_request,
        domain: cleaned_domain,
    })
}

/// Build validated typed [`CairnArtifactRequest`] for `POST {prefix}/cairn/artifact`
/// with optional CAS `expected_blake3`.
pub fn build_cairn_artifact_request_cas(
    repository: &str,
    change_id: &str,
    artifact: &str,
    content: &str,
    expected_blake3: Option<String>,
) -> Result<CairnArtifactRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    let art = parse_cairn_artifact_kind(artifact)?;
    if content.contains('\0') {
        return Err("Artifact content must not contain NUL bytes.".to_owned());
    }
    if content.trim().is_empty() {
        return Err("Artifact content must not be empty.".to_owned());
    }
    if content.len() > MAX_CAIRN_ARTIFACT_BYTES {
        return Err(format!(
            "Artifact content exceeds {MAX_CAIRN_ARTIFACT_BYTES} bytes."
        ));
    }
    let cleaned_blake3 = expected_blake3
        .map(|s| clean_inline_text(&s))
        .filter(|s| !s.is_empty());
    Ok(CairnArtifactRequest {
        repository: repo,
        change_id: cid,
        artifact: art,
        content: content.to_owned(),
        expected_blake3: cleaned_blake3,
    })
}

/// Build validated typed [`CairnArtifactRequest`] for `POST {prefix}/cairn/artifact`.
#[cfg(test)]
pub fn build_cairn_artifact_request(
    repository: &str,
    change_id: &str,
    artifact: &str,
    content: &str,
) -> Result<CairnArtifactRequest, String> {
    build_cairn_artifact_request_cas(repository, change_id, artifact, content, None)
}

/// Build validated JSON payload for `POST {prefix}/cairn/artifact`.
#[cfg(test)]
pub fn build_cairn_artifact_payload(
    repository: &str,
    change_id: &str,
    artifact: &str,
    content: &str,
) -> Result<Value, String> {
    let req = build_cairn_artifact_request(repository, change_id, artifact, content)?;
    serialize_wire_request(&req)
}

/// Build validated typed [`CairnValidateRequest`] for `POST {prefix}/cairn/validate`.
pub fn build_cairn_validate_request(
    repository: &str,
    change_id: &str,
) -> Result<CairnValidateRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    Ok(CairnValidateRequest {
        repository: repo,
        change_id: cid,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/validate`.
#[cfg(test)]
pub fn build_cairn_validate_payload(repository: &str, change_id: &str) -> Result<Value, String> {
    let req = build_cairn_validate_request(repository, change_id)?;
    serialize_wire_request(&req)
}

/// Build validated typed [`CairnDependRequest`] for `POST {prefix}/cairn/depend`.
pub fn build_cairn_depend_request(
    repository: &str,
    change_id: &str,
    dependency: &str,
    action: &str,
) -> Result<CairnDependRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    let dep = validate_cairn_change_id(dependency)?;
    if cid == dep {
        return Err("A Cairn change cannot depend on itself.".to_owned());
    }
    let act = parse_cairn_depend_action(action)?;
    Ok(CairnDependRequest {
        repository: repo,
        change_id: cid,
        dependency: dep,
        action: act,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/depend`.
#[cfg(test)]
pub fn build_cairn_depend_payload(
    repository: &str,
    change_id: &str,
    dependency: &str,
    action: &str,
) -> Result<Value, String> {
    let req = build_cairn_depend_request(repository, change_id, dependency, action)?;
    serialize_wire_request(&req)
}

/// Build validated typed [`CairnPromoteRequest`] for `POST {prefix}/cairn/promote`.
pub fn build_cairn_promote_request(
    repository: &str,
    change_id: &str,
    priority: u8,
    interactive: bool,
    permitted_paths: &[String],
    budget_attempts: u32,
) -> Result<CairnPromoteRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    let prio = WorkPriority::new(priority)?;
    let budget = AttemptBudget::new(budget_attempts)?;
    let cleaned_paths: Vec<String> = permitted_paths
        .iter()
        .map(|s| clean_inline_text(s))
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned_paths.len() > MAX_WORK_PERMITTED_PATHS {
        return Err(format!(
            "At most {MAX_WORK_PERMITTED_PATHS} permitted paths are allowed."
        ));
    }
    Ok(CairnPromoteRequest {
        repository: repo,
        change_id: cid,
        priority: prio,
        interactive,
        permitted_paths: cleaned_paths,
        budget_attempts: budget,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/promote`.
#[cfg(test)]
pub fn build_cairn_promote_payload(
    repository: &str,
    change_id: &str,
    priority: u8,
    interactive: bool,
    permitted_paths: &[String],
    budget_attempts: u32,
) -> Result<Value, String> {
    let req = build_cairn_promote_request(
        repository,
        change_id,
        priority,
        interactive,
        permitted_paths,
        budget_attempts,
    )?;
    serialize_wire_request(&req)
}

/// Build validated typed [`CairnArchiveRequest`] for `POST {prefix}/cairn/archive`.
pub fn build_cairn_archive_request(
    repository: &str,
    change_id: &str,
    reason: Option<&str>,
) -> Result<CairnArchiveRequest, String> {
    let repo = validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    let reason_val = match reason {
        None => None,
        Some(raw) => {
            if raw.chars().any(|ch| ch.is_control() && ch != '\t') {
                return Err("Archive reason contains disallowed control characters.".to_owned());
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else if trimmed.len() > MAX_CAIRN_ARCHIVE_REASON_BYTES {
                return Err(format!(
                    "Archive reason exceeds {MAX_CAIRN_ARCHIVE_REASON_BYTES} bytes."
                ));
            } else {
                Some(trimmed.to_owned())
            }
        }
    };
    Ok(CairnArchiveRequest {
        repository: repo,
        change_id: cid,
        reason: reason_val,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/archive`.
#[cfg(test)]
pub fn build_cairn_archive_payload(
    repository: &str,
    change_id: &str,
    reason: Option<&str>,
) -> Result<Value, String> {
    let req = build_cairn_archive_request(repository, change_id, reason)?;
    serialize_wire_request(&req)
}

// ---------------------------------------------------------------------------
// Multi-user identity, ETag/304 cache, bulk windows, floor control, presence,
// brokered SSE stream decoding, CAS 409 conflict classification & DRF fairness
// ---------------------------------------------------------------------------

/// Maximum URL entries retained inside [`EtagCache`] before oldest-key eviction.
pub const MAX_ETAG_CACHE_ENTRIES: usize = 128;
/// Default scrollback history lines requested on `GET /v1/machines/{m}/windows/{p}/stream`.
pub const DEFAULT_STREAM_HISTORY_LINES: u16 = 500;
/// Maximum scrollback history lines accepted on `GET /v1/machines/{m}/windows/{p}/stream`.
pub const MAX_STREAM_HISTORY_LINES: u16 = 5_000;
/// Maximum base64 bytes accepted in a single SSE terminal stream chunk (256 KiB).
pub const MAX_STREAM_CHUNK_B64_BYTES: usize = 262_144;

const _: () = {
    assert!(MAX_ETAG_CACHE_ENTRIES > 0);
    assert!(DEFAULT_STREAM_HISTORY_LINES <= MAX_STREAM_HISTORY_LINES);
};

/// Result of a conditional HTTP GET using `If-None-Match` / `ETag`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FetchOutcome<T> {
    /// Server returned `200 OK` with fresh payload.
    Modified(T),
    /// Server returned `304 Not Modified`; caller keeps existing cached state.
    NotModified,
}

impl<T> FetchOutcome<T> {
    /// Returns `true` when the server responded with `304 Not Modified`.
    #[cfg(test)]
    #[must_use]
    pub const fn is_not_modified(&self) -> bool {
        matches!(self, Self::NotModified)
    }

    /// Consume and return the fresh payload when modified, or `None` on `304`.
    #[cfg(test)]
    #[must_use]
    pub fn into_modified(self) -> Option<T> {
        match self {
            Self::Modified(v) => Some(v),
            Self::NotModified => None,
        }
    }

    /// Transform the modified payload while preserving [`FetchOutcome::NotModified`].
    #[must_use]
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> FetchOutcome<U> {
        match self {
            Self::Modified(v) => FetchOutcome::Modified(f(v)),
            Self::NotModified => FetchOutcome::NotModified,
        }
    }
}

/// Pure bounded `ETag` cache keyed by exact request URL for `If-None-Match` conditional GETs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EtagCache {
    entries: BTreeMap<String, String>,
}

impl EtagCache {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn get(&self, url: &str) -> Option<&str> {
        self.entries.get(url).map(String::as_str)
    }

    /// Record a sanitized non-empty ETag for `url`, evicting the lexicographically first key
    /// if the cache reaches [`MAX_ETAG_CACHE_ENTRIES`].
    pub fn record(&mut self, url: impl Into<String>, etag: &str) {
        let cleaned = etag.trim();
        if cleaned.is_empty() || cleaned.bytes().any(|b| b.is_ascii_control()) {
            return;
        }
        let key = url.into();
        if key.is_empty() {
            return;
        }
        if !self.entries.contains_key(&key)
            && self.entries.len() >= MAX_ETAG_CACHE_ENTRIES
            && let Some(first_key) = self.entries.keys().next().cloned()
        {
            self.entries.remove(&first_key);
        }
        self.entries.insert(key, cleaned.to_owned());
    }

    #[cfg(test)]
    pub fn invalidate(&mut self, url: &str) {
        self.entries.remove(url);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Effective UI write permissions derived from `GET /v1/whoami`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CallerPermissions {
    pub can_mutate_work: bool,
    pub can_write_cairn: bool,
    pub can_manage_projects: bool,
    pub can_control_panes: bool,
    pub is_admin: bool,
}

impl CallerPermissions {
    /// Derive UI capability flags from an optional [`CallerWhoamiDto`].
    ///
    /// When `whoami` is `None` (e.g. talking to an older server without `/v1/whoami`),
    /// defaults to permissive operator capabilities so legacy deployments stay usable.
    #[must_use]
    pub const fn from_whoami(whoami: Option<&CallerWhoamiDto>) -> Self {
        match whoami {
            Some(w) => Self {
                can_mutate_work: w.can_mutate_work,
                can_write_cairn: w.can_write_cairn,
                can_manage_projects: w.can_manage_projects,
                can_control_panes: w.can_control_panes,
                is_admin: w.is_admin,
            },
            None => Self {
                can_mutate_work: true,
                can_write_cairn: true,
                can_manage_projects: true,
                can_control_panes: true,
                is_admin: true,
            },
        }
    }

    /// Returns `true` when the caller has no write or pane-control privileges.
    #[cfg(test)]
    #[must_use]
    pub const fn is_read_only(self) -> bool {
        !self.can_mutate_work
            && !self.can_write_cairn
            && !self.can_manage_projects
            && !self.can_control_panes
    }
}

/// Canonical uppercase role tag rendered in the cockpit header badge.
#[must_use]
pub const fn token_role_label(role: TokenRole) -> &'static str {
    match role {
        TokenRole::Admin => "ADMIN",
        TokenRole::RepoWriter => "REPO_WRITER",
        TokenRole::PrAuthor => "PR_AUTHOR",
        TokenRole::ReadOnly => "READ_ONLY",
    }
}

/// Format the top-header identity + role badge from [`CallerWhoamiDto`],
/// e.g. `("alice@example.com · ADMIN", SignalTone::Info)` or `("READ_ONLY", SignalTone::Queued)`.
#[must_use]
pub fn format_whoami_badge(whoami: &CallerWhoamiDto) -> (String, SignalTone) {
    let role_str = token_role_label(whoami.role);
    let tone = match whoami.role {
        TokenRole::Admin => SignalTone::Info,
        TokenRole::RepoWriter => SignalTone::Success,
        TokenRole::PrAuthor => SignalTone::Warning,
        TokenRole::ReadOnly => SignalTone::Queued,
    };
    let identity = whoami
        .user_login
        .as_deref()
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let p = clean_inline_text(&whoami.principal);
            (!p.is_empty()).then_some(p)
        })
        .or_else(|| {
            let m = clean_inline_text(&whoami.machine);
            (!m.is_empty()).then_some(m)
        });
    let label = match identity {
        Some(user) => format!("{user} · {role_str}"),
        None => role_str.to_owned(),
    };
    (label, tone)
}

/// Parse `GET /v1/whoami` JSON into a [`CallerWhoamiDto`].
#[must_use]
pub fn parse_whoami_json(value: &Value) -> Option<CallerWhoamiDto> {
    serde_json::from_value::<CallerWhoamiDto>(value.clone()).ok()
}

/// Parse `GET /v1/windows` bulk response ([`BulkWindowsResponse`]) into normalized
/// [`PaneRow`] and [`HerdrPaneMeta`] records across all fleet hosts in one pass.
#[must_use]
pub fn parse_bulk_windows_json(
    value: &Value,
) -> Option<(Vec<PaneRow>, BTreeMap<String, HerdrPaneMeta>)> {
    value.get("hosts").and_then(Value::as_array)?;
    let bulk = serde_json::from_value::<BulkWindowsResponse>(value.clone()).ok()?;
    let mut panes = Vec::new();
    let mut pane_meta = BTreeMap::new();
    for host in bulk.hosts {
        let machine = clean_inline_text(&host.machine);
        if machine.is_empty() {
            continue;
        }
        for w in host.windows {
            let pane_id = clean_inline_text(&w.pane_id);
            if pane_id.is_empty() {
                continue;
            }
            let workspace_id = clean_inline_text(&w.workspace_id);
            let tab_id = clean_inline_text(&w.tab_id);
            let agent_status = clean_opt_string(w.agent_status);
            let agent = clean_opt_string(w.agent);
            let name = clean_opt_string(w.name);
            let pane_label = clean_opt_string(w.pane_label);
            let cwd = clean_opt_string(w.cwd);
            let foreground_cwd = clean_opt_string(w.foreground_cwd);
            let focused = w.focused.unwrap_or(false);
            let seen = w.seen.unwrap_or_else(|| {
                !agent_status
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("done"))
            });
            let terminal_title_stripped = clean_opt_string(w.terminal_title_stripped);
            let terminal_id = clean_opt_string(w.terminal_id);
            let scroll = w.scroll.map(|s| HerdrScrollMetrics {
                offset_from_bottom: u64::from(s.offset_from_bottom),
                max_offset_from_bottom: u64::from(s.max_offset_from_bottom),
                viewport_rows: u64::from(s.viewport_rows),
            });
            let title = terminal_title_stripped
                .clone()
                .or_else(|| name.clone())
                .or_else(|| pane_label.clone())
                .unwrap_or_default();
            let command = agent.clone().or_else(|| cwd.clone()).unwrap_or_default();

            panes.push(PaneRow {
                machine: machine.clone(),
                pane_id: pane_id.clone(),
                title,
                command,
                workspace_id: (!workspace_id.is_empty()).then_some(workspace_id.clone()),
                tab_id: (!tab_id.is_empty()).then_some(tab_id.clone()),
                agent_status: agent_status.clone(),
                agent: agent.clone(),
                pane_label: pane_label.clone(),
                cwd: cwd.clone(),
                focused,
                seen: Some(seen),
                terminal_title_stripped: terminal_title_stripped.clone(),
                scroll_offset_from_bottom: w.scroll.map(|s| s.offset_from_bottom),
                scroll_max_offset: w.scroll.map(|s| s.max_offset_from_bottom),
                viewport_rows: w.scroll.map(|s| s.viewport_rows),
            });

            let meta = HerdrPaneMeta {
                machine: machine.clone(),
                pane_id: pane_id.clone(),
                workspace_id,
                tab_id,
                agent_status,
                agent,
                name,
                pane_label,
                cwd,
                foreground_cwd,
                focused,
                seen,
                terminal_title: None,
                terminal_title_stripped,
                scroll,
                revision: w.revision,
                terminal_id,
            };
            pane_meta.insert(pane_meta_key(&meta.machine, &meta.pane_id), meta);
        }
    }
    Some((panes, pane_meta))
}

/// Build validated relative subpath for `GET {prefix}/machines/{machine}/windows/{pane}/stream`.
pub fn build_pane_stream_subpath(
    machine: &str,
    pane_id: &str,
    history: u16,
    observe: bool,
) -> Result<String, String> {
    let m = MachineLabel::parse(machine.trim())?;
    let p = PaneHandle::parse(pane_id.trim())?;
    let clamped_history = history.min(MAX_STREAM_HISTORY_LINES);
    Ok(format!(
        "/machines/{m}/windows/{p}/stream?history={clamped_history}&observe={observe}"
    ))
}

/// Pure standard RFC 4648 base64 decoder (`A-Z`, `a-z`, `0-9`, `+`, `/`, `=`) with
/// zero `unsafe` and zero slice indexing. Ignores ASCII whitespace.
pub fn decode_base64_standard(input: &str) -> Result<Vec<u8>, String> {
    if input.len() > MAX_STREAM_CHUNK_B64_BYTES {
        return Err(format!(
            "base64 payload exceeds {MAX_STREAM_CHUNK_B64_BYTES} bytes"
        ));
    }
    let mut out = Vec::with_capacity((input.len() / 4).saturating_mul(3));
    let mut quad = [0u8; 4];
    let mut qlen = 0usize;
    let mut pad_count = 0usize;
    let mut seen_pad = false;

    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        let val = if b == b'=' {
            seen_pad = true;
            pad_count = pad_count.saturating_add(1);
            if pad_count > 2 {
                return Err("invalid base64 padding".to_owned());
            }
            0u8
        } else {
            if seen_pad {
                return Err("non-padding base64 character after '='".to_owned());
            }
            match b {
                b'A'..=b'Z' => b.saturating_sub(b'A'),
                b'a'..=b'z' => b.saturating_sub(b'a').saturating_add(26),
                b'0'..=b'9' => b.saturating_sub(b'0').saturating_add(52),
                b'+' => 62,
                b'/' => 63,
                _ => return Err(format!("invalid base64 byte 0x{b:02x}")),
            }
        };
        if let Some(slot) = quad.get_mut(qlen) {
            *slot = val;
        }
        qlen = qlen.saturating_add(1);
        if qlen == 4 {
            let b0 = quad.first().copied().unwrap_or(0);
            let b1 = quad.get(1).copied().unwrap_or(0);
            let b2 = quad.get(2).copied().unwrap_or(0);
            let b3 = quad.get(3).copied().unwrap_or(0);
            out.push((b0 << 2) | (b1 >> 4));
            if pad_count < 2 {
                out.push((b1 << 4) | (b2 >> 2));
            }
            if pad_count == 0 {
                out.push((b2 << 6) | b3);
            }
            qlen = 0;
            pad_count = 0;
        }
    }

    if qlen != 0 {
        return Err("truncated base64 quantum".to_owned());
    }
    Ok(out)
}

/// Decoded SSE event from coordinator brokered PTY stream (`GET /v1/machines/{m}/windows/{p}/stream`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CoordinatorStreamEvent {
    Chunk { seq: u64, bytes: Vec<u8> },
    Fallback { reason: String },
    Keepalive,
}

/// Decode one SSE `(event_name, data)` frame emitted by `PaneStreamBroker`.
pub fn parse_coordinator_stream_event(
    event_name: &str,
    data: &str,
) -> Result<CoordinatorStreamEvent, String> {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return Ok(CoordinatorStreamEvent::Keepalive);
    }
    let event = event_name.trim();
    let val: Value =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid SSE JSON: {err}"))?;
    if event.eq_ignore_ascii_case("fallback") {
        let reason = val
            .get("reason")
            .and_then(Value::as_str)
            .map(clean_inline_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "coordinator PTY stream unavailable".to_owned());
        return Ok(CoordinatorStreamEvent::Fallback { reason });
    }
    if event.eq_ignore_ascii_case("keepalive") || event.eq_ignore_ascii_case("ping") {
        return Ok(CoordinatorStreamEvent::Keepalive);
    }
    if let Some(b64) = val.get("data_b64").and_then(Value::as_str) {
        let seq = val.get("seq").and_then(Value::as_u64).unwrap_or(0);
        let bytes = decode_base64_standard(b64)?;
        return Ok(CoordinatorStreamEvent::Chunk { seq, bytes });
    }
    if let Some(reason) = val.get("reason").and_then(Value::as_str) {
        return Ok(CoordinatorStreamEvent::Fallback {
            reason: clean_inline_text(reason),
        });
    }
    Err(format!("unrecognized coordinator stream event '{event}'"))
}

/// Build validated subpath for `GET {prefix}/machines/{machine}/windows/{pane}/control`.
pub fn build_pane_control_subpath(machine: &str, pane_id: &str) -> Result<String, String> {
    let m = MachineLabel::parse(machine.trim())?;
    let p = PaneHandle::parse(pane_id.trim())?;
    Ok(format!("/machines/{m}/windows/{p}/control"))
}

/// Build `(subpath, PaneControlAcquireRequest)` for
/// `POST {prefix}/machines/{machine}/windows/{pane}/control/acquire`.
pub fn build_pane_control_acquire_request(
    machine: &str,
    pane_id: &str,
    ttl_ms: Option<u64>,
    force: bool,
) -> Result<(String, PaneControlAcquireRequest), String> {
    let base = build_pane_control_subpath(machine, pane_id)?;
    Ok((
        format!("{base}/acquire"),
        PaneControlAcquireRequest { ttl_ms, force },
    ))
}

/// Build `(subpath, PaneControlReleaseRequest)` for
/// `POST {prefix}/machines/{machine}/windows/{pane}/control/release`.
pub fn build_pane_control_release_request(
    machine: &str,
    pane_id: &str,
    force: bool,
) -> Result<(String, PaneControlReleaseRequest), String> {
    let base = build_pane_control_subpath(machine, pane_id)?;
    Ok((
        format!("{base}/release"),
        PaneControlReleaseRequest { force },
    ))
}

/// Parse `PaneControlStateDto` from JSON returned by pane control GET/acquire/release endpoints.
#[must_use]
pub fn parse_pane_control_state_json(value: &Value) -> Option<PaneControlStateDto> {
    serde_json::from_value::<PaneControlStateDto>(value.clone()).ok()
}

/// Format a principal/email string into a compact `@handle` for collaboration indicators.
#[must_use]
pub fn format_user_handle(raw: &str) -> String {
    let cleaned = clean_inline_text(raw);
    let stripped = cleaned.strip_prefix('@').unwrap_or(&cleaned);
    let short = stripped.split('@').next().unwrap_or(stripped).trim();
    if short.is_empty() {
        "@user".to_owned()
    } else {
        format!("@{short}")
    }
}

fn principal_matches_whoami(principal: &str, whoami: Option<&CallerWhoamiDto>) -> bool {
    let Some(w) = whoami else {
        return false;
    };
    let candidate = principal.trim();
    if candidate.is_empty() {
        return false;
    }
    if candidate.eq_ignore_ascii_case(w.principal.trim()) {
        return true;
    }
    if let Some(login) = w.user_login.as_deref().map(str::trim)
        && !login.is_empty()
        && candidate.eq_ignore_ascii_case(login)
    {
        return true;
    }
    false
}

/// Pure derived UI state for the Rio terminal multi-user floor-control collaboration pill.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaneControlUiState {
    pub pill_label: String,
    pub tone: SignalTone,
    pub show_acquire: bool,
    pub show_release: bool,
    pub show_takeover: bool,
    pub is_controller: bool,
}

/// Format remaining pane-control lease duration for the Rio collaboration pill
/// (e.g. `4m12s`, `45s`, `0s`, or `1h02m`).
#[must_use]
pub fn format_pane_lease_remaining(expires_ms: u64, now_ms: u64) -> String {
    let remaining_ms = expires_ms.saturating_sub(now_ms);
    if remaining_ms == 0 {
        return "0s".to_owned();
    }
    let total_secs = remaining_ms.div_ceil(1_000);
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    if mins >= 60 {
        let hours = mins / 60;
        let rem_mins = mins % 60;
        format!("{hours}h{rem_mins:02}m")
    } else if mins > 0 {
        format!("{mins}m{secs:02}s")
    } else {
        format!("{secs}s")
    }
}

/// Decide whether the cockpit tick loop should trigger an automatic background pane-control
/// renewal (`acquire_pane_control(..., force = false)`) for the currently open Rio pane.
///
/// Requires:
/// - no renewal request already in flight,
/// - pane control is currently held by the active caller (`whoami` matches `controller`),
/// - `kiln_fleet_core::renewal::should_renew_pane_lease(expires_ms, DEFAULT_PANE_LEASE_MS, now_ms)`.
#[must_use]
pub fn should_auto_renew_pane_control(
    state: Option<&PaneControlStateDto>,
    whoami: Option<&CallerWhoamiDto>,
    now_ms: u64,
    renew_in_flight: bool,
) -> bool {
    if renew_in_flight {
        return false;
    }
    let Some(ctrl) = state else {
        return false;
    };
    let Some(holder) = ctrl
        .controller
        .as_deref()
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    if !principal_matches_whoami(&holder, whoami) {
        return false;
    }
    should_renew_pane_lease(ctrl.expires_ms, DEFAULT_PANE_LEASE_MS, now_ms)
}

/// Derive the collaboration pill label, badge tone, and visible action buttons
/// (`ACQUIRE CTRL` / `RELEASE CTRL` / `TAKE CTRL`) from [`PaneControlStateDto`] and [`CallerWhoamiDto`].
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn derive_pane_control_ui(
    state: Option<&PaneControlStateDto>,
    whoami: Option<&CallerWhoamiDto>,
) -> PaneControlUiState {
    derive_pane_control_ui_at(state, whoami, None)
}

/// Derive the collaboration pill label (including live remaining lease countdown when `now_ms`
/// and `expires_ms` are available, switching to amber when `< 1m` remains), badge tone, and
/// visible action buttons from [`PaneControlStateDto`] and [`CallerWhoamiDto`].
#[must_use]
pub fn derive_pane_control_ui_at(
    state: Option<&PaneControlStateDto>,
    whoami: Option<&CallerWhoamiDto>,
    now_ms: Option<u64>,
) -> PaneControlUiState {
    let perms = CallerPermissions::from_whoami(whoami);
    let Some(ctrl) = state else {
        return PaneControlUiState {
            pill_label: "UNLEASED · 0 watching".to_owned(),
            tone: SignalTone::Queued,
            show_acquire: perms.can_control_panes,
            show_release: false,
            show_takeover: false,
            is_controller: false,
        };
    };
    let watchers = ctrl.observer_count.max(ctrl.observers.len());
    match ctrl
        .controller
        .as_deref()
        .map(clean_inline_text)
        .filter(|s| !s.is_empty())
    {
        Some(holder) => {
            let is_self = principal_matches_whoami(&holder, whoami);
            let handle = format_user_handle(&holder);
            let (pill_label, self_tone) = match (ctrl.expires_ms, now_ms) {
                (Some(exp_ms), Some(now)) => {
                    let rem_ms = exp_ms.saturating_sub(now);
                    let ttl = format_pane_lease_remaining(exp_ms, now);
                    let tone = if rem_ms < PANE_LEASE_WARNING_MS {
                        SignalTone::Warning
                    } else {
                        SignalTone::Success
                    };
                    (
                        format!("CTRL: {handle} ({ttl}) · {watchers} watching"),
                        tone,
                    )
                }
                _ => (
                    format!("CTRL: {handle} · {watchers} watching"),
                    SignalTone::Success,
                ),
            };
            if is_self {
                PaneControlUiState {
                    pill_label,
                    tone: self_tone,
                    show_acquire: false,
                    show_release: true,
                    show_takeover: false,
                    is_controller: true,
                }
            } else {
                PaneControlUiState {
                    pill_label,
                    tone: SignalTone::Warning,
                    show_acquire: false,
                    show_release: false,
                    show_takeover: perms.is_admin,
                    is_controller: false,
                }
            }
        }
        None => PaneControlUiState {
            pill_label: format!("UNLEASED · {watchers} watching"),
            tone: SignalTone::Info,
            show_acquire: perms.can_control_panes,
            show_release: false,
            show_takeover: false,
            is_controller: false,
        },
    }
}

/// Build a [`PresenceHeartbeatRequest`] reflecting the operator's currently viewed tab, pane, or Cairn change.
#[must_use]
pub fn build_presence_heartbeat_request(
    tab: CockpitTab,
    active_pane: Option<(&str, &str)>,
    active_cairn: Option<(&str, &str)>,
) -> PresenceHeartbeatRequest {
    PresenceHeartbeatRequest {
        view: tab.as_str().to_owned(),
        machine: active_pane.map(|(m, _)| m.to_owned()),
        pane_id: active_pane.map(|(_, p)| p.to_owned()),
        repository: active_cairn.map(|(r, _)| r.to_owned()),
        change_id: active_cairn.map(|(_, c)| c.to_owned()),
    }
}

/// Parse `GET /v1/presence` JSON (`{ "entries": [...] }` or bare array) into [`PresenceEntryDto`] rows.
#[must_use]
pub fn parse_presence_list_json(value: &Value) -> Vec<PresenceEntryDto> {
    let entries_val = value.get("entries").unwrap_or(value);
    serde_json::from_value::<Vec<PresenceEntryDto>>(entries_val.clone()).unwrap_or_default()
}

/// Collect other users currently viewing `(machine, pane_id)` from active presence entries.
#[must_use]
pub fn viewers_for_pane(
    presence: &[PresenceEntryDto],
    machine: &str,
    pane_id: &str,
    whoami: Option<&CallerWhoamiDto>,
) -> Vec<String> {
    let mut handles = Vec::new();
    for entry in presence {
        if entry.target_machine.as_deref() == Some(machine)
            && entry.pane_id.as_deref() == Some(pane_id)
            && !principal_matches_whoami(&entry.principal, whoami)
        {
            let h = format_user_handle(&entry.principal);
            if !handles.contains(&h) {
                handles.push(h);
            }
        }
    }
    handles
}

/// Collect other users currently inspecting Cairn change `(repository, change_id)`.
#[must_use]
pub fn viewers_for_cairn_change(
    presence: &[PresenceEntryDto],
    repository: &str,
    change_id: &str,
    whoami: Option<&CallerWhoamiDto>,
) -> Vec<String> {
    let mut handles = Vec::new();
    for entry in presence {
        if entry.repository.as_deref() == Some(repository)
            && entry.change_id.as_deref() == Some(change_id)
            && !principal_matches_whoami(&entry.principal, whoami)
        {
            let h = format_user_handle(&entry.principal);
            if !handles.contains(&h) {
                handles.push(h);
            }
        }
    }
    handles
}

/// Format a subtle `"viewing: @bob"` indicator when other users match an item's presence.
#[must_use]
pub fn format_viewing_indicator(viewers: &[String]) -> Option<String> {
    let first = viewers.first()?;
    match viewers.len() {
        1 => Some(format!("viewing: {first}")),
        2 => {
            let second = viewers.get(1).map_or("", String::as_str);
            Some(format!("viewing: {first}, {second}"))
        }
        n => {
            let second = viewers.get(1).map_or("", String::as_str);
            Some(format!(
                "viewing: {first}, {second} +{}",
                n.saturating_sub(2)
            ))
        }
    }
}

/// Compute lowercase 64-char hex BLAKE3 digest of a Cairn artifact body for CAS `expected_blake3`.
#[must_use]
pub fn compute_artifact_blake3(content: &str) -> String {
    blake3::hash(content.as_bytes()).to_hex().to_string()
}

/// Classification of HTTP `409 Conflict` responses from `kiln-fleet`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictKind {
    FleetCas,
    CairnCas,
    PaneControlLease,
    Other,
}

/// Structured amber UI banner rendered when a mutation hits HTTP `409 Conflict`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConflictBanner {
    pub kind: ConflictKind,
    pub title: String,
    pub detail: String,
    pub current_rv: Option<u64>,
    pub current_blake3: Option<String>,
    pub holder: Option<String>,
}

/// Classify an HTTP response status + body into a [`ConflictBanner`] when `status == 409`.
#[must_use]
pub fn classify_conflict_response(status: u16, body: &str) -> Option<ConflictBanner> {
    if status != 409 {
        return None;
    }
    let parsed = serde_json::from_str::<Value>(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|v| {
            v.get("code")
                .or_else(|| v.get("error_code"))
                .and_then(Value::as_str)
        })
        .map(str::to_ascii_lowercase);
    let current_rv = parsed
        .as_ref()
        .and_then(|v| v.get("current_rv").and_then(Value::as_u64));
    let current_blake3 = parsed
        .as_ref()
        .and_then(|v| v.get("current_blake3").and_then(Value::as_str))
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    let holder = parsed
        .as_ref()
        .and_then(|v| {
            v.get("holder")
                .or_else(|| v.get("controller"))
                .and_then(Value::as_str)
        })
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    let server_msg = parsed
        .as_ref()
        .and_then(|v| {
            v.get("message")
                .or_else(|| v.get("error"))
                .and_then(Value::as_str)
        })
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());

    let lower_body = body.to_ascii_lowercase();
    if code.as_deref() == Some("fleet_cas_conflict")
        || current_rv.is_some()
        || lower_body.contains("fleet_cas_conflict")
    {
        let rv_hint = current_rv.map_or_else(String::new, |rv| format!(" (server RV {rv})"));
        let detail = server_msg.unwrap_or_else(|| {
            format!(
                "Fleet state changed concurrently{rv_hint}. Click RELOAD LATEST before retrying."
            )
        });
        return Some(ConflictBanner {
            kind: ConflictKind::FleetCas,
            title: "CAS CONFLICT (409)".to_owned(),
            detail,
            current_rv,
            current_blake3: None,
            holder: None,
        });
    }

    if code.as_deref() == Some("cairn_cas_conflict")
        || current_blake3.is_some()
        || lower_body.contains("cairn_cas_conflict")
    {
        let digest_hint = current_blake3.as_deref().map_or_else(String::new, |h| {
            format!(" (latest digest {})", abbreviate_id(h, 12))
        });
        let detail = server_msg.unwrap_or_else(|| {
            format!("Cairn artifact changed concurrently{digest_hint}. Click RELOAD LATEST before saving.")
        });
        return Some(ConflictBanner {
            kind: ConflictKind::CairnCas,
            title: "CAIRN CAS CONFLICT (409)".to_owned(),
            detail,
            current_rv: None,
            current_blake3,
            holder: None,
        });
    }

    if code.as_deref() == Some("pane_control_conflict")
        || holder.is_some()
        || lower_body.contains("pane_control")
        || lower_body.contains("pane lease")
    {
        let detail = match (&server_msg, &holder) {
            (Some(msg), _) => msg.clone(),
            (None, Some(h)) => format!(
                "Pane control is held by {}. Release or admin-takeover control before typing.",
                format_user_handle(h)
            ),
            (None, None) => {
                "Pane control lease conflict. Reload latest control state before retrying."
                    .to_owned()
            }
        };
        return Some(ConflictBanner {
            kind: ConflictKind::PaneControlLease,
            title: "PANE LEASE CONFLICT (409)".to_owned(),
            detail,
            current_rv: None,
            current_blake3: None,
            holder,
        });
    }

    let fallback_detail = server_msg.unwrap_or_else(|| {
        let cleaned = clean_inline_text(body);
        if cleaned.is_empty() {
            "Concurrent modification detected (HTTP 409). Click RELOAD LATEST to sync.".to_owned()
        } else {
            cleaned
        }
    });
    Some(ConflictBanner {
        kind: ConflictKind::Other,
        title: "CONFLICT (409)".to_owned(),
        detail: fallback_detail,
        current_rv,
        current_blake3,
        holder,
    })
}

/// Parse `GET /v1/fairness` JSON into [`FairnessStatusDto`].
#[must_use]
pub fn parse_fairness_status_json(value: &Value) -> Option<FairnessStatusDto> {
    if value.get("tenants").and_then(Value::as_array).is_none()
        && value.get("total_attempt_slots").is_none()
    {
        return None;
    }
    serde_json::from_value::<FairnessStatusDto>(value.clone()).ok()
}

/// One compact tenant pill rendered in View 3's Tenant Fair-Share strip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TenantFairnessPill {
    pub tenant: String,
    pub slots_label: String,
    pub share_pct: u8,
    pub gpu_label: Option<String>,
    pub queued: usize,
    pub tone: SignalTone,
}

/// Summary view model for View 3's Tenant Fair-Share strip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FairnessStripSummary {
    pub total_label: String,
    pub tenant_pills: Vec<TenantFairnessPill>,
}

/// Build View 3's compact Tenant Fair-Share strip summary from [`FairnessStatusDto`].
#[must_use]
pub fn summarize_fairness_strip(status: &FairnessStatusDto) -> FairnessStripSummary {
    let cluster_has_gpu = status.total_gpu_slots > 0 || status.active_gpu_slots > 0;
    let total_label = if cluster_has_gpu {
        format!(
            "SLOTS {}/{} · GPU {}/{}",
            status.active_attempts,
            status.total_attempt_slots,
            status.active_gpu_slots,
            status.total_gpu_slots
        )
    } else {
        format!(
            "SLOTS {}/{}",
            status.active_attempts, status.total_attempt_slots
        )
    };
    let mut tenant_pills: Vec<TenantFairnessPill> = status
        .tenants
        .iter()
        .map(|t| {
            let at_cap = t.max_active_attempts > 0 && t.active_attempts >= t.max_active_attempts;
            let tone = if t.dominant_share_pct >= 85 || at_cap {
                SignalTone::Danger
            } else if t.dominant_share_pct >= 50 {
                SignalTone::Warning
            } else if t.active_attempts > 0 {
                SignalTone::Success
            } else {
                SignalTone::Queued
            };
            let gpu_label = (cluster_has_gpu && (t.max_gpu_slots > 0 || t.active_gpu_slots > 0))
                .then(|| format!("GPU {}/{}", t.active_gpu_slots, t.max_gpu_slots));
            TenantFairnessPill {
                tenant: clean_inline_text(&t.tenant),
                slots_label: format!("{}/{}", t.active_attempts, t.max_active_attempts),
                share_pct: t.dominant_share_pct.min(100),
                gpu_label,
                queued: t.queued_work,
                tone,
            }
        })
        .collect();
    tenant_pills.sort_by(|a, b| {
        b.share_pct
            .cmp(&a.share_pct)
            .then_with(|| a.tenant.cmp(&b.tenant))
    });
    FairnessStripSummary {
        total_label,
        tenant_pills,
    }
}

/// Client-side `MINE ONLY` predicate matching a queued work item against [`CallerWhoamiDto`].
#[must_use]
pub fn work_matches_mine(
    row: &WorkRow,
    meta: Option<&WorkItemMeta>,
    whoami: Option<&CallerWhoamiDto>,
) -> bool {
    let Some(w) = whoami else {
        return true;
    };
    let mut needles = Vec::new();
    let push_needle = |out: &mut Vec<String>, raw: &str| {
        let lower = raw.trim().to_ascii_lowercase();
        if !lower.is_empty() && !out.contains(&lower) {
            out.push(lower.clone());
        }
        if let Some(short) = lower.split('@').next()
            && !short.is_empty()
            && !out.iter().any(|s| s == short)
        {
            out.push(short.to_owned());
        }
    };
    if let Some(login) = &w.user_login {
        push_needle(&mut needles, login);
    }
    push_needle(&mut needles, &w.principal);
    push_needle(&mut needles, &w.machine);
    if needles.is_empty() {
        return true;
    }

    let matches_field = |field: &str| {
        let lower = field.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        let short = lower.split('@').next().unwrap_or(&lower);
        needles.iter().any(|n| lower == *n || short == *n)
    };

    if let Some(m) = meta {
        if m.owner.as_deref().is_some_and(matches_field)
            || m.tenant.as_deref().is_some_and(matches_field)
        {
            return true;
        }
        if m.sources.iter().any(|s| {
            let lower = s.to_ascii_lowercase();
            needles.iter().any(|n| lower.contains(n.as_str()))
        }) {
            return true;
        }
        // If explicit owner/tenant metadata exists and didn't match, exclude it.
        if m.owner.is_some() || m.tenant.is_some() {
            return false;
        }
    }

    // Fallback when server work items do not carry owner/tenant metadata yet: match allowed_repos scope.
    let repo_lower = row.repository.to_ascii_lowercase();
    if !w.allowed_repos.is_empty() && !w.allowed_repos.iter().any(|pat| pat == "*") {
        return w.allowed_repos.iter().any(|pat| {
            let pat_lower = pat.to_ascii_lowercase();
            if let Some(prefix) = pat_lower.strip_suffix('*') {
                repo_lower.starts_with(prefix)
            } else {
                repo_lower == pat_lower
            }
        });
    }
    false
}

/// Filter and sort queued work items with optional `MINE ONLY` caller scoping
/// (`mine_for = Some(whoami)` restricts results to the caller's work).
#[must_use]
pub fn filter_and_sort_work_scoped<'a>(
    work: &'a [WorkRow],
    meta: &BTreeMap<String, WorkItemMeta>,
    status_filter: WorkStatusFilter,
    repo_filter: Option<&str>,
    text_filter: &str,
    sort_mode: WorkSortMode,
    mine_for: Option<&CallerWhoamiDto>,
) -> Vec<&'a WorkRow> {
    let base = filter_and_sort_work(
        work,
        meta,
        status_filter,
        repo_filter,
        text_filter,
        sort_mode,
    );
    let Some(whoami) = mine_for else {
        return base;
    };
    base.into_iter()
        .filter(|w| {
            let item_meta = meta.get(&work_meta_key(&w.repository, &w.title));
            work_matches_mine(w, item_meta, Some(whoami))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Claim TTL urgency, batch session renewal & Slurm cluster pure helpers
// ---------------------------------------------------------------------------

fn parse_claim_item_meta_from_value(item: &Value) -> Option<ClaimItemMeta> {
    if !item.is_object() {
        return None;
    }
    let expires_ms = item.get("expires_ms").and_then(Value::as_u64);
    let session = item
        .pointer("/holder/session")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    let tool = item
        .pointer("/holder/tool")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    let host = item
        .pointer("/holder/host")
        .and_then(Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    if expires_ms.is_none() && session.is_none() && tool.is_none() && host.is_none() {
        return None;
    }
    Some(ClaimItemMeta {
        expires_ms,
        session,
        tool,
        host,
    })
}

/// Parse claim side-map metadata (`expires_ms`, `holder.{session,tool,host}`) from
/// `/v1/claims` or `/v1/snapshot` `claims` JSON (`{ "claims": [...] }` or bare `[...]`).
#[must_use]
pub fn parse_claim_meta_json(value: &Value) -> BTreeMap<String, ClaimItemMeta> {
    let mut map = BTreeMap::new();
    let Some(items) = value
        .get("claims")
        .and_then(Value::as_array)
        .or_else(|| value.as_array())
    else {
        return map;
    };
    for item in items {
        let Some(identity) = item
            .get("identity")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if let Some(meta) = parse_claim_item_meta_from_value(item) {
            map.insert(identity.to_owned(), meta);
        }
    }
    map
}

/// Derived TTL urgency pill for one active claim row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaimTtlBadge {
    pub label: String,
    pub tone: SignalTone,
    pub urgency: LeaseUrgency,
}

/// Classify a claim's remaining lease TTL using `kiln_fleet_core::renewal::classify_lease_urgency`
/// into a compact live pill (`42m`, `8m!`, `1m!!`, `EXPIRED`) and semantic [`SignalTone`].
#[must_use]
pub fn classify_claim_ttl_badge(expires_ms: u64, now_ms: u64) -> ClaimTtlBadge {
    let urgency = classify_lease_urgency(expires_ms, now_ms);
    if urgency == LeaseUrgency::Expired {
        return ClaimTtlBadge {
            label: "EXPIRED".to_owned(),
            tone: SignalTone::Danger,
            urgency,
        };
    }
    let remaining_ms = expires_ms.saturating_sub(now_ms);
    let duration = if remaining_ms >= 3_600_000 {
        let hours = remaining_ms / 3_600_000;
        let rem_mins = (remaining_ms % 3_600_000) / 60_000;
        if rem_mins > 0 {
            format!("{hours}h{rem_mins:02}m")
        } else {
            format!("{hours}h")
        }
    } else if remaining_ms >= 60_000 {
        let mins = remaining_ms / 60_000;
        format!("{mins}m")
    } else {
        let secs = remaining_ms.div_ceil(1_000);
        format!("{secs}s")
    };
    match urgency {
        LeaseUrgency::Healthy => ClaimTtlBadge {
            label: duration,
            tone: SignalTone::Success,
            urgency,
        },
        LeaseUrgency::ExpiringSoon => ClaimTtlBadge {
            label: format!("{duration}!"),
            tone: SignalTone::Warning,
            urgency,
        },
        LeaseUrgency::Critical => ClaimTtlBadge {
            label: format!("{duration}!!"),
            tone: SignalTone::Danger,
            urgency,
        },
        LeaseUrgency::Expired => ClaimTtlBadge {
            label: "EXPIRED".to_owned(),
            tone: SignalTone::Danger,
            urgency,
        },
    }
}

/// Collect distinct non-empty session identifiers from active claims in deterministic order.
#[must_use]
pub fn active_claim_sessions(
    claims: &[ClaimRow],
    meta: &BTreeMap<String, ClaimItemMeta>,
) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for c in claims {
        if let Some(session) = meta
            .get(&c.identity)
            .and_then(|m| m.session.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            *counts.entry(session.to_owned()).or_insert(0) += 1;
        }
    }
    counts.into_iter().collect()
}

/// Validate and build a [`RenewSessionRequest`] for `POST /v1/claims/renew-session`.
pub fn build_renew_session_request(
    session: &str,
    tool: Option<&str>,
    lease_minutes: Option<u64>,
) -> Result<RenewSessionRequest, String> {
    let trimmed = session.trim();
    if trimmed.is_empty() {
        return Err("Session identifier is required for batch renewal.".to_owned());
    }
    if trimmed.len() > MAX_SESSION_ID_BYTES || trimmed.bytes().any(|b| b.is_ascii_control()) {
        return Err(
            "Session identifier contains invalid characters or exceeds 128 bytes.".to_owned(),
        );
    }
    let cleaned_tool = match tool.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => {
            if t.len() > MAX_SESSION_ID_BYTES || t.bytes().any(|b| b.is_ascii_control()) {
                return Err("Tool filter contains invalid characters.".to_owned());
            }
            Some(t.to_owned())
        }
        None => None,
    };
    if let Some(mins) = lease_minutes
        && mins == 0
    {
        return Err("Lease minutes must be at least 1.".to_owned());
    }
    Ok(RenewSessionRequest {
        session: trimmed.to_owned(),
        tool: cleaned_tool,
        lease_minutes,
    })
}

/// Parse `POST /v1/claims/renew-session` JSON into [`RenewSessionResponse`].
#[must_use]
pub fn parse_renew_session_response_json(value: &Value) -> Option<RenewSessionResponse> {
    serde_json::from_value::<RenewSessionResponse>(value.clone()).ok()
}

/// Format a crisp notice banner summarizing a [`RenewSessionResponse`].
#[must_use]
pub fn format_renew_session_notice(resp: &RenewSessionResponse) -> String {
    if resp.renewed.is_empty() {
        return format!(
            "Session '{}': 0 claims renewed ({} skipped).",
            resp.session,
            resp.skipped.len()
        );
    }
    if let [single] = resp.renewed.as_slice() {
        return format!(
            "Renewed session '{}': {} (fence {} -> {}).",
            resp.session, single.scope, single.previous_fence, single.fence
        );
    }
    let max_fence = resp.renewed.iter().map(|c| c.fence).max().unwrap_or(0);
    if resp.skipped.is_empty() {
        format!(
            "Renewed session '{}': {} claims renewed (max fence {}).",
            resp.session,
            resp.renewed.len(),
            max_fence
        )
    } else {
        format!(
            "Renewed session '{}': {} claims renewed (max fence {}, {} skipped).",
            resp.session,
            resp.renewed.len(),
            max_fence,
            resp.skipped.len()
        )
    }
}

/// Extract the bumped fence token returned by `POST /v1/claims/{id}/renew`.
#[must_use]
pub fn parse_renew_claim_bumped_fence(value: &Value) -> Option<u64> {
    value
        .pointer("/claim/fence")
        .or_else(|| value.get("fence"))
        .and_then(Value::as_u64)
}

/// Format a single-claim renew notice banner reporting the bumped fence when present.
#[must_use]
pub fn format_renew_claim_notice(
    scope: &str,
    old_fence: u64,
    bumped_fence: Option<u64>,
    lease_minutes: u64,
) -> String {
    match bumped_fence {
        Some(new_fence) => {
            format!("Renewed claim {scope} (+{lease_minutes}m, fence {old_fence} -> {new_fence}).")
        }
        None => format!("Renewed claim {scope} (+{lease_minutes}m, fence {old_fence})."),
    }
}

/// Parse `GET /v1/slurm/status` JSON into [`SlurmClusterStatusDto`].
#[must_use]
pub fn parse_slurm_status_json(value: &Value) -> Option<SlurmClusterStatusDto> {
    if !value.is_object() {
        return None;
    }
    serde_json::from_value::<SlurmClusterStatusDto>(value.clone()).ok()
}

/// Parse `POST /v1/slurm/submit` JSON (either bare [`SlurmJobSummaryDto`] or `{ "job": ... }`).
#[must_use]
pub fn parse_slurm_job_summary_json(value: &Value) -> Option<SlurmJobSummaryDto> {
    let target = value.get("job").unwrap_or(value);
    serde_json::from_value::<SlurmJobSummaryDto>(target.clone()).ok()
}

/// Active sub-view within `03 WORK QUEUE`: queued work items vs. live Slurm cluster monitor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkQueueSubView {
    #[default]
    WorkItems,
    LiveSlurm,
}

/// Filter chips for the Live Slurm jobs table.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SlurmJobFilter {
    #[default]
    All,
    Running,
    Pending,
    Terminal,
}

impl SlurmJobFilter {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Running => "RUNNING",
            Self::Pending => "PENDING",
            Self::Terminal => "TERMINAL",
        }
    }
}

/// Stream filter for the Live Slurm job log tail inspector.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SlurmLogStream {
    #[default]
    Both,
    Stdout,
    Stderr,
}

impl SlurmLogStream {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Both => "BOTH",
            Self::Stdout => "STDOUT",
            Self::Stderr => "STDERR",
        }
    }
}

/// Decoded live Slurm job detail returned by `GET /v1/slurm/jobs/{id}`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SlurmJobDetailView {
    pub job: SlurmJobSummaryDto,
    #[serde(default)]
    pub stdout_tail: Option<String>,
    #[serde(default)]
    pub stderr_tail: Option<String>,
}

/// Parse `GET /v1/slurm/jobs/{id}` JSON into [`SlurmJobDetailView`].
#[must_use]
pub fn parse_slurm_job_detail_json(value: &Value) -> Option<SlurmJobDetailView> {
    if let Ok(detail) = serde_json::from_value::<SlurmJobDetailView>(value.clone()) {
        return Some(detail);
    }
    let job = parse_slurm_job_summary_json(value)?;
    let stdout_tail = value
        .get("stdout_tail")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let stderr_tail = value
        .get("stderr_tail")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    Some(SlurmJobDetailView {
        job,
        stdout_tail,
        stderr_tail,
    })
}

/// Build a validated `/slurm/jobs/{id}` subpath for `GET /v1/slurm/jobs/{id}`.
pub fn build_slurm_job_detail_subpath(id: &str) -> Result<String, String> {
    let valid = validate_slurm_job_id(id)?;
    Ok(format!("/slurm/jobs/{valid}"))
}

/// Classify whether a Slurm job belongs to a [`SlurmJobFilter`] bucket.
#[must_use]
pub fn slurm_job_matches_filter(
    job: &SlurmJobSummaryDto,
    filter: SlurmJobFilter,
    query: &str,
) -> bool {
    let phase = job.phase.to_ascii_lowercase();
    let state = job.state.to_ascii_lowercase();
    let phase_ok = match filter {
        SlurmJobFilter::All => true,
        SlurmJobFilter::Running => {
            phase == "running" || state.starts_with("run") || state == "completing"
        }
        SlurmJobFilter::Pending => {
            phase == "queued" || phase == "pending" || state.starts_with("pend")
        }
        SlurmJobFilter::Terminal => {
            matches!(
                phase.as_str(),
                "completed" | "failed" | "cancelled" | "canceled" | "timeout"
            ) || state.starts_with("comp")
                || state.starts_with("fail")
                || state.starts_with("cancel")
                || state.starts_with("time")
        }
    };
    if !phase_ok {
        return false;
    }
    if query.trim().is_empty() {
        return true;
    }
    matches_filter(query, &job.external_ref)
        || matches_filter(query, &job.correlation_id)
        || matches_filter(query, &job.name)
        || matches_filter(query, &job.partition)
        || matches_filter(query, &job.state)
        || matches_filter(query, &job.phase)
        || job
            .node_list
            .as_deref()
            .is_some_and(|n| matches_filter(query, n))
        || job
            .work_id
            .as_deref()
            .is_some_and(|w| matches_filter(query, w))
}

/// Count active (running + pending) jobs in a Slurm cluster snapshot.
#[must_use]
pub fn count_slurm_active_jobs(status: Option<&SlurmClusterStatusDto>) -> (usize, usize) {
    let Some(s) = status.filter(|s| s.enabled) else {
        return (0, 0);
    };
    let active = s
        .jobs
        .iter()
        .filter(|j| {
            slurm_job_matches_filter(j, SlurmJobFilter::Running, "")
                || slurm_job_matches_filter(j, SlurmJobFilter::Pending, "")
        })
        .count();
    (active, s.jobs.len())
}

/// Strip ANSI CSI/OSC escape sequences and unsafe control bytes while
/// preserving newlines and tabs for clean terminal log display.
#[must_use]
pub fn strip_ansi_escape_sequences(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    let _ = chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    let _ = chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            let _ = chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    let _ = chars.next();
                }
                None => {}
            }
        } else if ch == '\n' || ch == '\t' || !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

/// Render bounded, ANSI-stripped log text for the Live Slurm terminal panel.
#[must_use]
pub fn format_slurm_job_log_text(detail: &SlurmJobDetailView, stream: SlurmLogStream) -> String {
    let clean = |raw: &str| -> String {
        let stripped = strip_ansi_escape_sequences(raw);
        let trimmed = stripped.trim_end();
        const MAX_CHARS: usize = 24_000;
        if trimmed.chars().count() > MAX_CHARS {
            let tail: String = trimmed
                .chars()
                .rev()
                .take(MAX_CHARS)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            format!("...(truncated earlier output)...\n{tail}")
        } else {
            trimmed.to_owned()
        }
    };
    let stdout = detail
        .stdout_tail
        .as_deref()
        .map(clean)
        .filter(|s| !s.is_empty());
    let stderr = detail
        .stderr_tail
        .as_deref()
        .map(clean)
        .filter(|s| !s.is_empty());
    match stream {
        SlurmLogStream::Stdout => {
            stdout.unwrap_or_else(|| "(no stdout output captured yet)".to_owned())
        }
        SlurmLogStream::Stderr => {
            stderr.unwrap_or_else(|| "(no stderr output captured yet)".to_owned())
        }
        SlurmLogStream::Both => match (stdout, stderr) {
            (Some(out), Some(err)) => format!("=== STDOUT ===\n{out}\n\n=== STDERR ===\n{err}"),
            (Some(out), None) => out,
            (None, Some(err)) => format!("=== STDERR ===\n{err}"),
            (None, None) => {
                "(no stdout/stderr output captured yet — waiting for job logs)".to_owned()
            }
        },
    }
}

/// Validate a Slurm job / Kiln correlation path segment (`[A-Za-z0-9_-]`, `1..=128` bytes).
pub fn validate_slurm_job_id(id: &str) -> Result<String, String> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_SLURM_JOB_ID_BYTES {
        return Err("Slurm job ID must be 1..=128 characters.".to_owned());
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!(
            "Slurm job ID '{trimmed}' contains disallowed characters."
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate and build `(subpath, SlurmCancelRequest)` for `POST /v1/slurm/jobs/{id}/cancel`.
pub fn build_slurm_cancel_request(
    job_id: &str,
    reason: Option<&str>,
) -> Result<(String, SlurmCancelRequest), String> {
    let valid_id = validate_slurm_job_id(job_id)?;
    let cleaned_reason = match reason.map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => {
            if r.len() > MAX_SLURM_CANCEL_REASON_BYTES || r.bytes().any(|b| b.is_ascii_control()) {
                return Err(format!(
                    "Cancel reason must be <= {MAX_SLURM_CANCEL_REASON_BYTES} bytes without control chars."
                ));
            }
            Some(r.to_owned())
        }
        None => None,
    };
    Ok((
        format!("/slurm/jobs/{valid_id}/cancel"),
        SlurmCancelRequest {
            reason: cleaned_reason,
        },
    ))
}

/// Validate the inline `SUBMIT BATCH JOB` form and build a [`SlurmSubmitRequest`].
pub fn build_slurm_submit_request(
    form: &SlurmSubmitForm,
    expected_rv: Option<u64>,
) -> Result<SlurmSubmitRequest, String> {
    let partition = form.partition.trim();
    if partition.is_empty() || partition.len() > MAX_SLURM_PARTITION_BYTES {
        return Err("Slurm partition must be 1..=64 characters.".to_owned());
    }
    if !partition
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!(
            "Slurm partition '{partition}' contains invalid characters."
        ));
    }
    let cpus: u32 = form
        .cpus
        .trim()
        .parse()
        .map_err(|_| "CPUs must be a positive integer.".to_owned())?;
    if cpus == 0 {
        return Err("CPUs must be at least 1.".to_owned());
    }
    let memory_mb: u64 = form
        .mem_mb
        .trim()
        .parse()
        .map_err(|_| "Memory (MiB) must be a positive integer.".to_owned())?;
    if memory_mb < MIN_SLURM_MEM_MB {
        return Err(format!("Memory must be at least {MIN_SLURM_MEM_MB} MiB."));
    }
    let gpus_raw = form.gpus.trim();
    let gpus: u32 = if gpus_raw.is_empty() {
        0
    } else {
        gpus_raw
            .parse()
            .map_err(|_| "GPUs must be a non-negative integer.".to_owned())?
    };
    let time_limit_minutes: u32 = form
        .time_min
        .trim()
        .parse()
        .map_err(|_| "Time limit (minutes) must be a positive integer.".to_owned())?;
    if time_limit_minutes == 0 {
        return Err("Time limit must be at least 1 minute.".to_owned());
    }
    if form.command.bytes().any(|b| b.is_ascii_control()) {
        return Err("Command must not contain control characters.".to_owned());
    }
    let command: Vec<String> = form
        .command
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect();
    if command.is_empty() {
        return Err("Batch job command is required.".to_owned());
    }
    if command.len() > MAX_SLURM_COMMAND_ARGS {
        return Err(format!(
            "Batch job command exceeds {MAX_SLURM_COMMAND_ARGS} arguments."
        ));
    }
    if command.iter().any(|arg| arg.len() > MAX_SLURM_ARG_BYTES) {
        return Err(format!(
            "Batch job command argument exceeds {MAX_SLURM_ARG_BYTES} bytes."
        ));
    }
    Ok(SlurmSubmitRequest {
        partition: partition.to_owned(),
        cpus,
        memory_mb,
        gpus,
        time_limit_minutes,
        command,
        work_id: None,
        tenant: None,
        job_label: None,
        expected_rv,
        depends_on_job_ids: Vec::new(),
        working_dir: None,
        repository: None,
        change_id: None,
    })
}

/// Map a Slurm partition state string (`up`, `drain`, `down`, …) to a semantic [`SignalTone`].
#[must_use]
pub fn classify_slurm_partition_tone(state: &str) -> SignalTone {
    let lower = state.trim().to_ascii_lowercase();
    if lower.starts_with("up") || lower == "idle" || lower == "mix" || lower == "mixed" {
        SignalTone::Success
    } else if lower.contains("drain") || lower.starts_with("alloc") {
        SignalTone::Warning
    } else if lower.contains("down") || lower.contains("inact") {
        SignalTone::Danger
    } else {
        SignalTone::Info
    }
}

/// Map a Slurm job phase string to a semantic [`SignalTone`].
#[must_use]
pub fn classify_slurm_phase_tone(phase: &str) -> SignalTone {
    let lower = phase.trim().to_ascii_lowercase();
    match lower.as_str() {
        "running" | "completed" | "succeeded" | "active" => SignalTone::Success,
        "pending" | "queued" | "configuring" => SignalTone::Queued,
        "completing" | "suspended" | "preempted" | "cancelling" => SignalTone::Warning,
        "failed" | "cancelled" | "canceled" | "timeout" | "node_fail" | "out_of_memory"
        | "boot_fail" => SignalTone::Danger,
        _ => SignalTone::Info,
    }
}

/// Format a Slurm job's elapsed runtime and wall-clock time limit (e.g. `12m05s / 60m`).
#[must_use]
pub fn format_slurm_elapsed_limit(elapsed_secs: Option<u64>, limit_minutes: Option<u32>) -> String {
    let elapsed = match elapsed_secs {
        Some(secs) if secs >= 3_600 => {
            let h = secs / 3_600;
            let m = (secs % 3_600) / 60;
            format!("{h}h{m:02}m")
        }
        Some(secs) if secs >= 60 => {
            let m = secs / 60;
            let s = secs % 60;
            format!("{m}m{s:02}s")
        }
        Some(secs) => format!("{secs}s"),
        None => "-".to_owned(),
    };
    let limit = match limit_minutes {
        Some(mins) if mins >= 60 && mins.is_multiple_of(60) => format!("{}h", mins / 60),
        Some(mins) if mins >= 60 => format!("{}h{:02}m", mins / 60, mins % 60),
        Some(mins) => format!("{mins}m"),
        None => "inf".to_owned(),
    };
    format!("{elapsed} / {limit}")
}

/// Format a Slurm partition's optional max wall-clock time limit (`max_time_minutes`).
#[must_use]
pub fn format_slurm_max_time(max_time_minutes: Option<u32>) -> String {
    match max_time_minutes {
        Some(mins) if mins >= 1_440 && mins.is_multiple_of(1_440) => {
            format!("{}d", mins / 1_440)
        }
        Some(mins) if mins >= 60 && mins.is_multiple_of(60) => format!("{}h", mins / 60),
        Some(mins) if mins >= 60 => format!("{}h{:02}m", mins / 60, mins % 60),
        Some(mins) => format!("{mins}m"),
        None => "UNLIMITED".to_owned(),
    }
}

/// RBAC gate for Slurm job submission and cancellation (`can_mutate_work || is_admin`).
#[cfg(test)]
#[must_use]
pub const fn slurm_mutation_allowed(perms: CallerPermissions) -> bool {
    perms.can_mutate_work || perms.is_admin
}

/// Build a validated [`ProjectsSyncCairnsRequest`] for `POST /v1/projects/sync-cairns`.
pub fn build_projects_sync_cairns_request(
    repository: Option<&str>,
    include_incomplete: bool,
) -> Result<ProjectsSyncCairnsRequest, String> {
    let repo = match repository.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(validate_repo_slug(raw)?.into_inner()),
        None => None,
    };
    Ok(ProjectsSyncCairnsRequest {
        repository: repo,
        include_incomplete,
    })
}

/// Parse `POST /v1/projects/sync-cairns` JSON into [`ProjectsSyncCairnsResponse`].
#[must_use]
pub fn parse_projects_sync_cairns_response_json(
    value: &Value,
) -> Option<ProjectsSyncCairnsResponse> {
    if !value.is_object() {
        return None;
    }
    serde_json::from_value::<ProjectsSyncCairnsResponse>(value.clone()).ok()
}

/// Format the operator notice banner for a completed Cairn auto-import sync.
#[must_use]
pub fn format_projects_sync_cairns_notice(resp: &ProjectsSyncCairnsResponse) -> String {
    if resp.total_failed > 0 {
        format!(
            "Synced Cairns: +{} imported, {} skipped, {} failed",
            resp.total_imported, resp.total_skipped, resp.total_failed
        )
    } else {
        format!(
            "Synced Cairns: +{} imported, {} skipped",
            resp.total_imported, resp.total_skipped
        )
    }
}

/// Parse `POST /v1/slurm/cairn-dag/launch` JSON into [`SlurmCairnDagLaunchResponse`].
#[must_use]
pub fn parse_slurm_cairn_dag_launch_response_json(
    value: &Value,
) -> Option<SlurmCairnDagLaunchResponse> {
    if !value.is_object() {
        return None;
    }
    serde_json::from_value::<SlurmCairnDagLaunchResponse>(value.clone()).ok()
}

/// Compute the effective planned node count for a Slurm Cairn DAG wave.
///
/// On `dry_run: true`, coordinators report `submitted_count: 0` (since no jobs were
/// submitted), so the planned count is the number of non-skipped wave nodes.
#[must_use]
pub fn slurm_cairn_dag_planned_count(resp: &SlurmCairnDagLaunchResponse) -> usize {
    if resp.dry_run && resp.submitted_count == 0 {
        resp.nodes
            .iter()
            .filter(|n| {
                n.skipped_reason
                    .as_deref()
                    .is_none_or(|reason| reason.trim().is_empty())
            })
            .count()
    } else {
        resp.submitted_count
    }
}

/// Extract a validated Cairn `change_id` from a queued work item's title (`cairn:<id>`) or
/// `cairn_artifact` source metadata, if the work item originated from a Cairn change.
#[must_use]
pub fn extract_cairn_change_id_from_work(
    work: &WorkRow,
    meta: Option<&WorkItemMeta>,
) -> Option<String> {
    if let Some(rest) = work.title.trim().strip_prefix("cairn:") {
        let candidate = rest.split_whitespace().next().unwrap_or("").trim();
        if let Ok(valid) = validate_cairn_change_id(candidate) {
            return Some(valid.into_inner());
        }
    }
    if let Some(m) = meta {
        for src in &m.sources {
            if let Some(after) = src.strip_prefix("cairn_artifact:") {
                let candidate = after
                    .split(['/', ':', ' '])
                    .find(|seg| !seg.trim().is_empty())
                    .unwrap_or("")
                    .trim();
                if let Ok(valid) = validate_cairn_change_id(candidate) {
                    return Some(valid.into_inner());
                }
            }
        }
    }
    None
}

/// Format the operator notice banner for a Slurm Cairn DAG preview or launch wave.
#[must_use]
pub fn format_slurm_cairn_dag_launch_notice(resp: &SlurmCairnDagLaunchResponse) -> String {
    if resp.dry_run {
        let planned = slurm_cairn_dag_planned_count(resp);
        format!(
            "Slurm DAG dry-run {} on {} ({}/{}): {} planned, {} skipped",
            resp.wave_id,
            resp.repository,
            resp.agent_kind,
            resp.partition,
            planned,
            resp.skipped_count
        )
    } else {
        format!(
            "Launched Slurm DAG {} on {} ({}/{}): {} submitted, {} skipped",
            resp.wave_id,
            resp.repository,
            resp.agent_kind,
            resp.partition,
            resp.submitted_count,
            resp.skipped_count
        )
    }
}

/// Validate [`SlurmCairnDagForm`] inputs and build a typed [`SlurmCairnDagLaunchRequest`].
pub fn build_slurm_cairn_dag_launch_request(
    form: &SlurmCairnDagForm,
) -> Result<SlurmCairnDagLaunchRequest, String> {
    let repo_raw = form.repository.trim();
    if repo_raw.is_empty() {
        return Err("Target repository is required (e.g. owner/repo).".to_owned());
    }
    let repository = validate_repo_slug(repo_raw)?.into_inner();

    let root_change_id = match form
        .root_change_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(validate_cairn_change_id(raw)?.into_inner()),
        None => None,
    };

    let agent_clean = form.agent_kind.trim().to_ascii_lowercase();
    let agent_kind = if agent_clean.is_empty() {
        None
    } else if SLURM_CAIRN_DAG_AGENTS.contains(&agent_clean.as_str()) {
        Some(agent_clean)
    } else {
        return Err(format!(
            "Unsupported agent '{agent_clean}' (expected one of: {}).",
            SLURM_CAIRN_DAG_AGENTS.join(", ")
        ));
    };

    let part_clean = form.partition.trim();
    let partition = if part_clean.is_empty() {
        None
    } else if part_clean.len() > MAX_SLURM_PARTITION_BYTES
        || !part_clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!(
            "Slurm partition '{part_clean}' must be 1..={MAX_SLURM_PARTITION_BYTES} safe characters."
        ));
    } else {
        Some(part_clean.to_owned())
    };

    let cpus_raw = form.cpus.trim();
    let cpus = if cpus_raw.is_empty() {
        None
    } else {
        let parsed: u32 = cpus_raw
            .parse()
            .map_err(|_| "CPUs must be a positive integer.".to_owned())?;
        if parsed == 0 || parsed > MAX_SLURM_CAIRN_DAG_CPUS {
            return Err(format!(
                "CPUs must be between 1 and {MAX_SLURM_CAIRN_DAG_CPUS}."
            ));
        }
        Some(parsed)
    };

    Ok(SlurmCairnDagLaunchRequest {
        repository,
        root_change_id,
        agent_kind,
        partition,
        cpus,
        memory_mb: None,
        time_limit_minutes: None,
        dry_run: form.dry_run,
    })
}

/// Deduplicated, sorted list of candidate repositories for the Slurm Cairn DAG launcher
/// (union of enrolled projects and loaded Cairn changes).
#[must_use]
pub fn slurm_cairn_dag_candidate_repos(
    projects: &[ProjectRecordView],
    changes: &[CairnChangeSummaryView],
) -> Vec<String> {
    let mut repos: Vec<String> = projects
        .iter()
        .map(|p| p.repository.clone())
        .chain(changes.iter().map(|c| c.repository.clone()))
        .filter(|r| !r.trim().is_empty())
        .collect();
    repos.sort();
    repos.dedup();
    repos
}

/// True when an active Cairn change has a non-empty task checklist with every
/// task already marked complete (`task_total > 0 && task_done >= task_total`).
#[must_use]
pub fn cairn_change_tasks_complete(change: &CairnChangeSummaryView) -> bool {
    kiln_fleet_core::cairn_dag::cairn_change_tasks_complete(change.task_done, change.task_total)
}

/// Evaluate live Slurm Cairn DAG launchability by delegating directly to the
/// single-source-of-truth `kiln_fleet_core::cairn_dag::evaluate_cairn_dag_launchability`.
#[must_use]
pub fn evaluate_cairn_dag_launchability(
    changes: &[CairnChangeSummaryView],
    repository: &str,
    root_change_id: Option<&str>,
) -> CairnDagLaunchability {
    let candidates = cairn_launch_candidates(changes);
    kiln_fleet_core::cairn_dag::evaluate_cairn_dag_launchability(
        &candidates,
        repository,
        root_change_id,
    )
}

/// Count how many active Cairn nodes in `repository` (optionally rooted at
/// `root_change_id`) would be submitted by a live Slurm Cairn DAG launch (`0`
/// if blocked by completion, archive, missing root, or dependency cycle).
#[must_use]
pub fn slurm_cairn_dag_launchable_count(
    changes: &[CairnChangeSummaryView],
    repository: &str,
    root_change_id: Option<&str>,
) -> usize {
    evaluate_cairn_dag_launchability(changes, repository, root_change_id).launchable_nodes()
}

/// Sorted non-archived, launchable Cairn change IDs belonging to `repository`
/// for optional DAG root selection. Excludes standalone changes whose tasks
/// are already 100% complete so the launcher never offers a doomed root.
#[must_use]
pub fn slurm_cairn_dag_candidate_changes(
    changes: &[CairnChangeSummaryView],
    repository: &str,
) -> Vec<String> {
    let repo = repository.trim();
    let mut ids: Vec<String> = changes
        .iter()
        .filter(|c| {
            !c.archived
                && c.repository.eq_ignore_ascii_case(repo)
                && slurm_cairn_dag_launchable_count(changes, repo, Some(&c.change_id)) > 0
        })
        .map(|c| c.change_id.clone())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Synthetic built-in `"all"` fleet connection profile returned as a graceful 404 fallback
/// when talking to older coordinators without `/v1/hc/connections`.
#[must_use]
pub fn synthetic_all_hc_connection_profile() -> HcConnectionProfileDto {
    HcConnectionProfileDto {
        id: HC_CONNECTION_ALL_ID.to_owned(),
        owner: HC_CONNECTION_ALL_ID.to_owned(),
        label: "All Fleet Hosts".to_owned(),
        scope: HcConnectionScope::All,
        backend: "herdr".to_owned(),
        machine: None,
        socket_path: None,
        herdr_machine: None,
        active: true,
        source: "builtin".to_owned(),
        created_at_ms: 0,
    }
}

/// Synthetic `HcConnectionsListResponse` containing only the built-in `"all"` profile.
#[must_use]
pub fn synthetic_all_hc_connections_response() -> HcConnectionsListResponse {
    HcConnectionsListResponse {
        rv: 0,
        active_principal: String::new(),
        connections: vec![synthetic_all_hc_connection_profile()],
    }
}

/// Parse `GET /v1/hc/connections` JSON into [`HcConnectionsListResponse`].
#[must_use]
pub fn parse_hc_connections_json(value: &Value) -> Option<HcConnectionsListResponse> {
    if !value.is_object() {
        return None;
    }
    value.get("connections").and_then(Value::as_array)?;
    serde_json::from_value::<HcConnectionsListResponse>(value.clone()).ok()
}

/// Parse `POST /v1/hc/connections/register` JSON (either bare [`HcConnectionProfileDto`]
/// or `{ "connection": ... }` / `{ "profile": ... }`).
#[must_use]
pub fn parse_hc_connection_profile_json(value: &Value) -> Option<HcConnectionProfileDto> {
    let target = value
        .get("connection")
        .or_else(|| value.get("profile"))
        .unwrap_or(value);
    serde_json::from_value::<HcConnectionProfileDto>(target.clone()).ok()
}

/// Return the ordered list of `hc` connections for the View 2 selector strip,
/// always ensuring the built-in `"all"` fleet profile appears first without duplicates.
#[must_use]
pub fn effective_hc_connections(
    connections: &[HcConnectionProfileDto],
) -> Vec<HcConnectionProfileDto> {
    let all_profile = connections
        .iter()
        .find(|c| {
            c.scope == HcConnectionScope::All || c.id.eq_ignore_ascii_case(HC_CONNECTION_ALL_ID)
        })
        .cloned()
        .unwrap_or_else(synthetic_all_hc_connection_profile);
    let mut out = Vec::with_capacity(connections.len().saturating_add(1));
    out.push(all_profile);
    for conn in connections {
        if conn.scope == HcConnectionScope::All
            || conn.id.eq_ignore_ascii_case(HC_CONNECTION_ALL_ID)
        {
            continue;
        }
        out.push(conn.clone());
    }
    out
}

/// Normalize an optional `hc` connection selector into `Ok(None)` for `"all"`/empty,
/// or `Ok(Some(HcConnectionId))` for a validated per-user connection ID.
pub fn normalize_hc_connection_param(
    connection: Option<&str>,
) -> Result<Option<HcConnectionId>, String> {
    let Some(raw) = connection else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(HC_CONNECTION_ALL_ID) {
        return Ok(None);
    }
    let parsed = HcConnectionId::parse(trimmed)?;
    if parsed.is_all() {
        Ok(None)
    } else {
        Ok(Some(parsed))
    }
}

/// Resolve `active_id` against the latest `connections` list, falling back cleanly
/// to `"all"` when a previously selected per-user connection is removed or unavailable.
#[must_use]
pub fn resolve_active_hc_connection(
    active_id: &str,
    connections: &[HcConnectionProfileDto],
) -> String {
    let trimmed = active_id.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(HC_CONNECTION_ALL_ID) {
        return HC_CONNECTION_ALL_ID.to_owned();
    }
    if let Some(found) = connections
        .iter()
        .find(|c| c.id.eq_ignore_ascii_case(trimmed))
    {
        found.id.clone()
    } else {
        HC_CONNECTION_ALL_ID.to_owned()
    }
}

/// Look up the [`HcConnectionProfileDto`] matching `active_id` (case-insensitive).
#[must_use]
pub fn find_hc_connection_profile<'a>(
    active_id: &str,
    connections: &'a [HcConnectionProfileDto],
) -> Option<&'a HcConnectionProfileDto> {
    let trimmed = active_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    connections
        .iter()
        .find(|c| c.id.eq_ignore_ascii_case(trimmed))
}

/// Format the clickable chip text for View 2's `HC CONNECTION` selector strip:
/// `ALL (FLEET)` for `"all"` or `<label> · @<owner>` for per-user profiles.
#[must_use]
pub fn format_hc_connection_chip_label(profile: &HcConnectionProfileDto) -> String {
    if profile.scope == HcConnectionScope::All
        || profile.id.eq_ignore_ascii_case(HC_CONNECTION_ALL_ID)
    {
        return "ALL (FLEET)".to_owned();
    }
    let label = clean_inline_text(&profile.label);
    let display = if label.is_empty() {
        profile.id.clone()
    } else {
        label
    };
    let owner = clean_inline_text(&profile.owner);
    if owner.is_empty() {
        display
    } else {
        format!("{display} · @{owner}")
    }
}

/// Format the Rio terminal header badge for the active `hc` connection:
/// `HC: ALL` vs `HC: <label>`.
#[must_use]
pub fn format_hc_connection_header_badge(
    active_id: &str,
    connections: &[HcConnectionProfileDto],
) -> String {
    let trimmed = active_id.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(HC_CONNECTION_ALL_ID) {
        return "HC: ALL".to_owned();
    }
    if let Some(profile) = find_hc_connection_profile(trimmed, connections) {
        let label = clean_inline_text(&profile.label);
        if !label.is_empty() {
            return format!("HC: {label}");
        }
    }
    format!("HC: {trimmed}")
}

/// Returns `true` when `profile` is a dynamic per-user connection eligible for `REMOVE`.
#[must_use]
pub fn is_removable_hc_connection(profile: &HcConnectionProfileDto) -> bool {
    profile.scope == HcConnectionScope::User
        && profile.source.eq_ignore_ascii_case("dynamic")
        && !profile.id.eq_ignore_ascii_case(HC_CONNECTION_ALL_ID)
}

/// Build validated relative subpath for `GET {prefix}/windows[?connection=<id>]`.
pub fn build_windows_list_subpath(connection: &str) -> Result<String, String> {
    match normalize_hc_connection_param(Some(connection))? {
        None => Ok("/windows".to_owned()),
        Some(id) => Ok(format!("/windows?connection={id}")),
    }
}

/// Build validated relative subpath for `GET {prefix}/machines/{machine}/windows[?connection=<id>]`.
pub fn build_machine_windows_subpath(machine: &str, connection: &str) -> Result<String, String> {
    let m = MachineLabel::parse(machine.trim())?;
    match normalize_hc_connection_param(Some(connection))? {
        None => Ok(format!("/machines/{m}/windows")),
        Some(id) => Ok(format!("/machines/{m}/windows?connection={id}")),
    }
}

/// Build validated capture subpath with optional `&connection=<id>` query parameter.
pub fn build_pane_capture_subpath_for_connection(
    machine: &str,
    pane_id: &str,
    lines: u16,
    connection: &str,
) -> Result<String, String> {
    let base = build_pane_capture_subpath(machine, pane_id, lines)?;
    match normalize_hc_connection_param(Some(connection))? {
        None => Ok(base),
        Some(id) => Ok(format!("{base}&connection={id}")),
    }
}

/// Build validated ANSI capture subpath with optional `&connection=<id>` query parameter.
pub fn build_pane_capture_ansi_subpath_for_connection(
    machine: &str,
    pane_id: &str,
    lines: u16,
    connection: &str,
) -> Result<String, String> {
    let base = build_pane_capture_ansi_subpath(machine, pane_id, lines)?;
    match normalize_hc_connection_param(Some(connection))? {
        None => Ok(base),
        Some(id) => Ok(format!("{base}&connection={id}")),
    }
}

/// Build validated SSE stream subpath with optional `&connection=<id>` query parameter.
pub fn build_pane_stream_subpath_for_connection(
    machine: &str,
    pane_id: &str,
    history: u16,
    observe: bool,
    connection: &str,
) -> Result<String, String> {
    let base = build_pane_stream_subpath(machine, pane_id, history, observe)?;
    match normalize_hc_connection_param(Some(connection))? {
        None => Ok(base),
        Some(id) => Ok(format!("{base}&connection={id}")),
    }
}

/// Build `(subpath, WindowSendTextRequest)` with optional `?connection=<id>`.
pub fn build_window_send_typed_for_connection(
    machine: &str,
    pane_id: &str,
    text: &str,
    connection: &str,
) -> Result<(String, WindowSendTextRequest), String> {
    let (base, req) = build_window_send_typed(machine, pane_id, text)?;
    let path = match normalize_hc_connection_param(Some(connection))? {
        None => base,
        Some(id) => format!("{base}?connection={id}"),
    };
    Ok((path, req))
}

/// Build `(subpath, WindowSendKeysRequest)` with optional `?connection=<id>`.
pub fn build_window_keys_typed_for_connection(
    machine: &str,
    pane_id: &str,
    keys: &[String],
    connection: &str,
) -> Result<(String, WindowSendKeysRequest), String> {
    let (base, req) = build_window_keys_typed(machine, pane_id, keys)?;
    let path = match normalize_hc_connection_param(Some(connection))? {
        None => base,
        Some(id) => format!("{base}?connection={id}"),
    };
    Ok((path, req))
}

/// Build `(subpath, payload)` for pane interrupt with optional `?connection=<id>`.
pub fn build_window_interrupt_request_for_connection(
    machine: &str,
    pane_id: &str,
    connection: &str,
) -> Result<(String, Value), String> {
    let (base, body) = build_window_interrupt_request(machine, pane_id)?;
    let path = match normalize_hc_connection_param(Some(connection))? {
        None => base,
        Some(id) => format!("{base}?connection={id}"),
    };
    Ok((path, body))
}

/// Validate the inline `+ CONNECT HC` form and build [`HcConnectionRegisterRequest`].
pub fn build_hc_connection_register_request(
    form: &HcConnectionRegisterForm,
    expected_rv: Option<u64>,
) -> Result<HcConnectionRegisterRequest, String> {
    let label = form.label.trim();
    if label.is_empty() || label.len() > MAX_HC_CONNECTION_LABEL_BYTES {
        return Err(format!(
            "Connection label must be 1..={MAX_HC_CONNECTION_LABEL_BYTES} characters."
        ));
    }
    if label.chars().any(char::is_control) {
        return Err("Connection label must not contain control characters.".to_owned());
    }

    let socket_raw = form.socket_path.trim();
    let socket_path = if socket_raw.is_empty() {
        None
    } else {
        if socket_raw.len() > MAX_HC_SOCKET_PATH_BYTES {
            return Err(format!(
                "Socket path must be <= {MAX_HC_SOCKET_PATH_BYTES} bytes."
            ));
        }
        if !socket_raw.starts_with('/') {
            return Err("Socket path must be an absolute path starting with '/'.".to_owned());
        }
        if socket_raw.contains("..") || socket_raw.chars().any(char::is_control) {
            return Err(
                "Socket path must not contain '..' traversal or control characters.".to_owned(),
            );
        }
        Some(socket_raw.to_owned())
    };

    let hm_raw = form.herdr_machine.trim();
    let herdr_machine = if hm_raw.is_empty() {
        None
    } else {
        if hm_raw.len() > MAX_HC_HERDR_MACHINE_BYTES {
            return Err(format!(
                "herdr_machine alias must be <= {MAX_HC_HERDR_MACHINE_BYTES} bytes."
            ));
        }
        if !hm_raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(format!(
                "herdr_machine alias '{hm_raw}' contains disallowed characters."
            ));
        }
        Some(hm_raw.to_owned())
    };

    let machine_raw = form.machine.trim();
    let machine = if machine_raw.is_empty() {
        None
    } else {
        Some(MachineLabel::parse(machine_raw)?)
    };

    Ok(HcConnectionRegisterRequest {
        id: None,
        label: label.to_owned(),
        owner: None,
        machine,
        socket_path,
        herdr_machine,
        expected_rv,
    })
}

/// Validate a connection ID and build [`HcConnectionRemoveRequest`] (rejecting `"all"`).
pub fn build_hc_connection_remove_request(
    id: &str,
    expected_rv: Option<u64>,
) -> Result<HcConnectionRemoveRequest, String> {
    let parsed = HcConnectionId::parse(id.trim())?;
    if parsed.is_all() {
        return Err("Cannot remove the built-in 'all' fleet connection.".to_owned());
    }
    Ok(HcConnectionRemoveRequest {
        id: parsed,
        expected_rv,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_peer_admin_auth() -> CallerAuthContext<'static> {
        CallerAuthContext {
            connected: true,
            role: TokenRole::Admin,
            is_peer_operator: true,
            principal: "britton",
            machine: "britton-desktop",
            allowed_repos: &[],
        }
    }

    fn test_kiln_project() -> ProjectRecordView {
        ProjectRecordView {
            repository: "onixresearch/kiln".to_owned(),
            project: "kiln".to_owned(),
            checkout: Some("/home/brittonr/git/OnixResearch/kiln".to_owned()),
            mode: "dispatchable".to_owned(),
            source: "dynamic".to_owned(),
            enabled: true,
            cairn_detected: true,
            added_at_ms: 0,
        }
    }

    #[test]
    fn freshness_guard_blocks_stale_and_unobserved_snapshots() {
        assert!(check_freshness(0, 10_000).is_err());
        assert_eq!(check_freshness(10_000, 25_000), Ok(15_000));
        assert!(check_freshness(10_000, 45_000).is_err());
    }

    #[test]
    fn parses_machines_claims_work_and_osc7501_pane_status() {
        let m = serde_json::json!({
            "machines": [{
                "machine": "aspen3",
                "health": "available",
                "draining": false,
                "pressure": { "cpu_permille": 297, "memory_permille": 643, "overloaded": false },
                "slots": { "omp": { "free": 2, "capacity": 2 } }
            }]
        });
        let rows = parse_machines_json(&m);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows.first().and_then(|r| r.cpu_pct), Some(29));
        assert_eq!(rows.first().map(|r| r.free_slots), Some(2));

        let pane =
            "build output\x1b]7501;state=blocked:kind=permission:app=omp:msg=QXBwcm92ZT8=\x1b\\";
        assert_eq!(
            summarize_pane_osc7501(pane),
            Some("OSC 7501: omp:blocked (Approve?)".to_owned())
        );

        // Control char in decoded msg ("a\nb" -> "YQpi") rejected fail-closed
        assert_eq!(
            summarize_pane_osc7501("\x1b]7501;state=working:msg=YQpi\x1b\\"),
            None
        );
    }

    #[test]
    fn offline_egglog_verifier_proves_equivalence_and_catches_merge_drift() {
        let ok_wf = verify_egglog_offline(SAMPLE_EGGLOG_WORKFLOW).unwrap_or_default();
        assert!(ok_wf.contains("\"verified\""));

        let ok_merge = verify_egglog_offline(SAMPLE_EGGLOG_MERGE).unwrap_or_default();
        assert!(ok_merge.contains("\"verified\""));

        let bad_merge = verify_egglog_offline(
            r#"{"mode":"semantic_merge","base":{"a":1},"variant_a":{"a":2},"variant_b":{"a":1},"candidate":{"a":1}}"#,
        )
        .unwrap_or_default();
        assert!(bad_merge.contains("\"counterexample\""));
    }

    #[test]
    fn gauge_animator_eases_at_60fps_and_settles_to_zero_idle() {
        let mut anim = GaugeAnimator::default();
        let initial = vec![MachineRow {
            name: "aspen3".into(),
            cpu_pct: Some(10),
            mem_pct: Some(50),
            ..MachineRow::default()
        }];
        anim.set_targets(&initial);
        assert!(!anim.is_animating());

        let updated = vec![MachineRow {
            name: "aspen3".into(),
            cpu_pct: Some(80),
            mem_pct: Some(50),
            ..MachineRow::default()
        }];
        anim.set_targets(&updated);
        assert!(anim.is_animating());
        anim.step(TARGET_FRAME_SECS);
        let mid = anim.display("aspen3", "cpu", 80);
        assert!(mid > 10.0 && mid < 80.0);

        for _ in 0..40 {
            anim.step(TARGET_FRAME_SECS);
        }
        assert!(!anim.is_animating());
        assert!((anim.display("aspen3", "cpu", 80) - 80.0).abs() < 0.01);
    }

    #[test]
    fn parses_unified_snapshot_drift_pause_taints_slots_and_finalizers() {
        let raw = r#"{
            "head_rv": 42,
            "machines": {
                "machines": [
                    {
                        "machine": "aspen3",
                        "health": "available",
                        "draining": true,
                        "pressure": { "cpu_permille": 350, "memory_permille": 610, "overloaded": false },
                        "slots": { "omp": { "free": 1, "capacity": 4 } },
                        "pause": { "Paused": { "reason": "deploying kernel", "since_ms": 1, "drain_deadline_ms": 2 } },
                        "taints": [{ "key": "gpu", "value": "rocm", "effect": "NoSchedule" }]
                    },
                    {
                        "machine": "aspen1",
                        "health": "available",
                        "draining": false,
                        "slots": { "omp": { "free": 2, "capacity": 2 } }
                    }
                ]
            },
            "drift": {
                "aspen3": { "drift": { "state": "drifted" } },
                "aspen1": { "drift": { "state": "in_sync" } }
            },
            "claims": { "claims": [] },
            "work": { "ranked": [], "blocked": [] },
            "attempts": {
                "attempts": [{
                    "attempt": "att-1",
                    "repository": "onixresearch/kiln",
                    "phase": "running",
                    "fence": 9,
                    "session": { "machine": "aspen1", "agent_name": "eco", "kind": "omp" }
                }]
            },
            "finalizers": {
                "att-2": {
                    "phase": {
                        "phase": "finalizer_stuck",
                        "stuck_key": "worktree_pruned",
                        "last_error": "dirty tree"
                    },
                    "pending": ["worktree_pruned"]
                }
            }
        }"#;

        let snap = parse_snapshot_json(raw, 12_345);
        assert!(snap.is_some());
        let Some(snap) = snap else {
            return;
        };
        assert_eq!(snap.head_rv, 42);
        assert_eq!(snap.observed_at_ms, 12_345);
        assert_eq!(snap.machines.len(), 2);
        assert_eq!(snap.attempts.len(), 1);
        assert_eq!(snap.finalizers.len(), 1);

        let Some(aspen3) = snap.machines.first() else {
            return;
        };
        assert_eq!(aspen3.name, "aspen3");
        assert_eq!(aspen3.drift_state.as_deref(), Some("drifted"));
        assert_eq!(aspen3.pause_reason.as_deref(), Some("deploying kernel"));
        assert_eq!(aspen3.taint_count, 1);
        assert_eq!(aspen3.free_slots, 1);
        assert_eq!(aspen3.cap_slots, 4);

        let Some(aspen1) = snap.machines.get(1) else {
            return;
        };
        assert_eq!(aspen1.drift_state.as_deref(), Some("in_sync"));
        assert_eq!(aspen1.pause_reason, None);
        assert_eq!(aspen1.taint_count, 0);

        let Some(fin) = snap.finalizers.first() else {
            return;
        };
        assert_eq!(fin.attempt, "att-2");
        assert_eq!(fin.phase, "finalizer_stuck");
        assert_eq!(fin.pending_count, 1);
        assert_eq!(fin.stuck_key.as_deref(), Some("worktree_pruned"));
        assert_eq!(fin.last_error.as_deref(), Some("dirty tree"));

        let auth = test_peer_admin_auth();
        let pause_witness = prove_machine_pause(&auth, "aspen3", &[], &BTreeSet::new())
            .unwrap_or_else(|_| unreachable!());
        let pause_msg = PendingMutation::PauseMachine {
            witness: pause_witness,
            reason: "maintenance".to_owned(),
        };
        assert!(pause_msg.summary().contains("PAUSE host 'aspen3'"));
    }

    #[test]
    fn parses_watch_batches_and_410_resync_required() {
        let unchanged_raw = r#"{"head_rv":42,"events":[]}"#;
        let unchanged = parse_watch_poll_batch(unchanged_raw);
        assert!(unchanged.is_some());
        if let Some(batch) = unchanged {
            assert!(!batch.resync_required);
            assert_eq!(batch.head_rv, 42);
            assert_eq!(batch.bookmark_rv, 42);
            assert!(batch.events.is_empty());
        }

        let delta_raw = r#"{"head_rv":43,"events":[{"rv":43,"kind":"modified","resource":"machine_scheduling","key":"aspen3","payload_json":"\"Active\""}]}"#;
        let delta = parse_watch_poll_batch(delta_raw);
        assert!(delta.is_some());
        if let Some(batch) = delta {
            assert!(!batch.resync_required);
            assert_eq!(batch.head_rv, 43);
            assert_eq!(batch.events.len(), 1);
            assert_eq!(
                batch.events.first().and_then(|e| e.payload_json.as_deref()),
                Some("\"Active\"")
            );
        }

        let gone_raw = r#"{"code":"resync_required","current_head_rv":99}"#;
        let gone = parse_watch_poll_batch(gone_raw);
        assert!(gone.is_some());
        if let Some(batch) = gone {
            assert!(batch.resync_required);
            assert_eq!(batch.head_rv, 99);
        }
    }

    #[test]
    fn parses_reconcile_plan_summary_including_halt_and_finalizer_counts() {
        let plan_json = serde_json::json!({
            "observed_ms": 999,
            "dry_run": true,
            "drift_plan": {
                "actions": [
                    { "acquire_deploy_claim": { "machine": "aspen3", "target_rev": "abc", "spec_generation": 2 } },
                    { "halt_rollout": { "reason": { "degraded_hosts": { "hosts": ["aspen2"] } } } }
                ],
                "in_sync_hosts": ["aspen1"],
                "drifted_hosts": ["aspen3"],
                "degraded_hosts": ["aspen2"],
                "unknown_hosts": []
            },
            "finalizer_plan": {
                "actions": [
                    { "execute_cleanup": { "attempt_id": "att-1", "key": "worktree_pruned", "attempt_number": 1 } }
                ],
                "terminating_attempts": 1,
                "stuck_attempts": 2
            }
        });

        let summary = parse_reconcile_plan_json(&plan_json);
        assert_eq!(
            summary,
            Some(ReconcilePlanSummary {
                dry_run: true,
                drift_action_count: 2,
                halted: true,
                halt_reason: Some("degraded hosts: aspen2".to_owned()),
                finalizer_action_count: 1,
                terminating_attempts: 1,
                stuck_attempts: 2,
                in_sync_count: 1,
                drifted_count: 1,
                degraded_count: 1,
            })
        );

        assert_eq!(
            parse_reconcile_plan_json(&serde_json::json!({"ok": true})),
            None
        );
    }

    #[test]
    fn parses_api_tokens_redacted_and_rejects_malformed() {
        let valid = serde_json::json!({
            "tokens": [
                {
                    "token_id": "tok_01",
                    "label": "deploy-bot",
                    "owner": "britton",
                    "role": "admin",
                    "allowed_repos": ["onixresearch/*", "brittonr/aspen"],
                    "digest_blake3": "should-never-be-stored",
                    "token": "kiln_secret_should_be_ignored",
                    "created_ms": 1_000,
                    "expires_ms": 2_000,
                    "revoked_at_ms": null
                },
                {
                    "token_id": "tok_02",
                    "label": "old-ci",
                    "owner": "ci-runner",
                    "role": "read_only",
                    "allowed_repos": [],
                    "created_ms": 500,
                    "expires_ms": 1_500,
                    "revoked_at_ms": 1_200
                },
                {
                    "token_id": "",
                    "owner": "bad",
                    "role": "admin"
                },
                {
                    "token_id": "tok_missing_role",
                    "owner": "bad"
                },
                "not-an-object"
            ]
        });

        let parsed = parse_tokens_json(&valid);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed.first(),
            Some(&ApiTokenView {
                token_id: "tok_01".to_owned(),
                label: "deploy-bot".to_owned(),
                owner: "britton".to_owned(),
                role: "admin".to_owned(),
                allowed_repos: vec!["onixresearch/*".to_owned(), "brittonr/aspen".to_owned()],
                created_ms: 1_000,
                expires_ms: 2_000,
                revoked_at_ms: None,
            })
        );
        assert_eq!(parsed.get(1).and_then(|t| t.revoked_at_ms), Some(1_200));

        let serialized = serde_json::to_string(&parsed).unwrap_or_default();
        assert!(!serialized.contains("should-never-be-stored"));
        assert!(!serialized.contains("kiln_secret_should_be_ignored"));

        // Empty / malformed payloads fail closed.
        assert!(parse_tokens_json(&serde_json::json!({})).is_empty());
        assert!(parse_tokens_json(&serde_json::json!({"tokens": "bad"})).is_empty());
        assert!(parse_tokens_json(&serde_json::json!({"tokens": [{}]})).is_empty());

        let auth = test_peer_admin_auth();
        let revoke_witness =
            prove_token_revoke(&auth, "tok_01", false).unwrap_or_else(|_| unreachable!());
        let revoke = PendingMutation::RevokeToken {
            witness: revoke_witness,
        };
        assert!(revoke.summary().contains("REVOKE API token 'tok_01'"));
    }

    #[test]
    fn parses_pr_approvals_and_rejects_malformed() {
        let valid = serde_json::json!({
            "approvals": [
                {
                    "approval_id": "apr_01",
                    "repository": "onixresearch/kiln",
                    "pull_request_number": 77,
                    "candidate_id": "cand-abc",
                    "revision": "deadbeef1234",
                    "author": "ext-dev",
                    "association": "first_time_contributor",
                    "status": "pending",
                    "decided_by": null,
                    "reason": null
                },
                {
                    "approval_id": "apr_02",
                    "repository": "onixresearch/kiln",
                    "pull_request_number": 78,
                    "candidate_id": "cand-def",
                    "revision": "cafebabe5678",
                    "author": "contrib",
                    "status": "approved",
                    "decided_by": "britton-desktop",
                    "reason": "reviewed diff"
                },
                {
                    "approval_id": "apr_missing_pr_num",
                    "repository": "onixresearch/kiln",
                    "candidate_id": "cand-bad",
                    "status": "pending"
                },
                {}
            ]
        });

        let parsed = parse_approvals_json(&valid);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed.first(),
            Some(&PrApprovalView {
                approval_id: "apr_01".to_owned(),
                repository: "onixresearch/kiln".to_owned(),
                pull_request_number: 77,
                candidate_id: "cand-abc".to_owned(),
                revision: "deadbeef1234".to_owned(),
                author: "ext-dev".to_owned(),
                status: "pending".to_owned(),
                decided_by: None,
                reason: None,
            })
        );
        assert_eq!(
            parsed.get(1).and_then(|a| a.decided_by.as_deref()),
            Some("britton-desktop")
        );
        assert_eq!(
            parsed.get(1).and_then(|a| a.reason.as_deref()),
            Some("reviewed diff")
        );

        // Empty / malformed payloads fail closed.
        assert!(parse_approvals_json(&serde_json::json!({})).is_empty());
        assert!(parse_approvals_json(&serde_json::json!({"approvals": null})).is_empty());

        let auth = test_peer_admin_auth();
        let approve_witness = prove_pr_approval_decision(
            &auth,
            "apr_01",
            Some("onixresearch/kiln"),
            "cand-abc",
            true,
            true,
            Some("lgtm"),
        )
        .unwrap_or_else(|_| unreachable!());
        let approve = PendingMutation::DecidePrApproval {
            witness: approve_witness,
        };
        assert!(approve.summary().contains("APPROVE PR gate 'apr_01'"));
        assert!(approve.summary().contains("cand-abc"));

        let reject_witness = prove_pr_approval_decision(
            &auth,
            "apr_01",
            Some("onixresearch/kiln"),
            "cand-abc",
            true,
            false,
            None,
        )
        .unwrap_or_else(|_| unreachable!());
        let reject = PendingMutation::DecidePrApproval {
            witness: reject_witness,
        };
        assert!(reject.summary().contains("REJECT PR gate 'apr_01'"));
    }

    #[test]
    fn parses_workload_identity_discovery_and_jwks_fail_closed() {
        let discovery = serde_json::json!({
            "issuer": "https://kiln.blr.dev",
            "jwks_uri": "https://kiln.blr.dev/.well-known/jwks.json",
            "id_token_signing_alg_values_supported": ["EdDSA"]
        });
        let jwks = serde_json::json!({
            "keys": [
                {
                    "kty": "OKP",
                    "crv": "Ed25519",
                    "use": "sig",
                    "alg": "EdDSA",
                    "kid": "0123456789abcdef",
                    "x": "abc"
                },
                {
                    "kty": "OKP",
                    "crv": "Ed25519",
                    "use": "sig",
                    "alg": "EdDSA",
                    "kid": "fedcba9876543210",
                    "x": "def"
                }
            ]
        });

        assert_eq!(
            parse_workload_identity_json(&discovery, &jwks),
            Some(WorkloadIdentityView {
                issuer: "https://kiln.blr.dev".to_owned(),
                jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
                key_count: 2,
                active_kid: Some("0123456789abcdef".to_owned()),
            })
        );

        // Empty keys array is still a valid JWKS document with 0 keys.
        assert_eq!(
            parse_workload_identity_json(&discovery, &serde_json::json!({ "keys": [] })),
            Some(WorkloadIdentityView {
                issuer: "https://kiln.blr.dev".to_owned(),
                jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
                key_count: 0,
                active_kid: None,
            })
        );

        // Malformed / missing / non-http discovery or JWKS fails closed.
        assert_eq!(
            parse_workload_identity_json(&serde_json::json!({}), &jwks),
            None
        );
        assert_eq!(
            parse_workload_identity_json(
                &serde_json::json!({ "issuer": "ftp://bad", "jwks_uri": "https://kiln.blr.dev/jwks" }),
                &jwks
            ),
            None
        );
        assert_eq!(
            parse_workload_identity_json(&discovery, &serde_json::json!({})),
            None
        );
        assert_eq!(
            parse_workload_identity_json(&discovery, &serde_json::json!({ "keys": ["bad"] })),
            None
        );
    }

    #[test]
    fn parses_remediation_plan_decisions_and_rejects_malformed() {
        let enqueue = serde_json::json!({
            "fingerprint": "blake3:abcd1234",
            "decision": {
                "outcome": "enqueue_repair_work",
                "fingerprint": "blake3:abcd1234",
                "repository": "onixresearch/kiln",
                "branch": "main",
                "revision": "rev1",
                "candidate_id": "cand1",
                "attempt_number": 1,
                "prompt_summary": "Fix Nix eval error in flake.nix",
                "priority_label": "high"
            }
        });
        assert_eq!(
            parse_remediation_plan_json(&enqueue),
            Some(RemediationPreview {
                fingerprint: "blake3:abcd1234".to_owned(),
                action: "enqueue_repair_work".to_owned(),
                reason: "attempt #1 (high): Fix Nix eval error in flake.nix".to_owned(),
            })
        );

        let escalate = serde_json::json!({
            "fingerprint": "blake3:deadbeef",
            "decision": {
                "outcome": "escalate_operator",
                "fingerprint": "blake3:deadbeef",
                "reason": "deploy guard degraded on aspen3",
                "attempts_exhausted": 3
            }
        });
        assert_eq!(
            parse_remediation_plan_json(&escalate),
            Some(RemediationPreview {
                fingerprint: "blake3:deadbeef".to_owned(),
                action: "escalate_operator".to_owned(),
                reason: "deploy guard degraded on aspen3 (attempts exhausted: 3)".to_owned(),
            })
        );

        let cooldown = serde_json::json!({
            "fingerprint": "blake3:1111",
            "decision": {
                "outcome": "defer_cooldown",
                "fingerprint": "blake3:1111",
                "retry_after_ms": 120_000
            }
        });
        assert_eq!(
            parse_remediation_plan_json(&cooldown).map(|p| (p.action, p.reason)),
            Some((
                "defer_cooldown".to_owned(),
                "cooldown active (retry after 120s)".to_owned()
            ))
        );

        let duplicate = serde_json::json!({
            "fingerprint": "blake3:2222",
            "decision": {
                "outcome": "skip_active_duplicate",
                "fingerprint": "blake3:2222",
                "active_candidate_id": "cand-99"
            }
        });
        assert!(
            parse_remediation_plan_json(&duplicate).is_some_and(|p| p.action
                == "skip_active_duplicate"
                && p.reason.contains("cand-99"))
        );

        let branch_ineligible = serde_json::json!({
            "fingerprint": "blake3:3333",
            "decision": {
                "outcome": "branch_not_eligible",
                "branch": "wip/experiment"
            }
        });
        assert!(
            parse_remediation_plan_json(&branch_ineligible).is_some_and(|p| p.action
                == "branch_not_eligible"
                && p.reason.contains("wip/experiment"))
        );

        let disabled = serde_json::json!({
            "fingerprint": "blake3:4444",
            "decision": { "outcome": "disabled" }
        });
        assert!(parse_remediation_plan_json(&disabled).is_some_and(|p| p.action == "disabled"));

        // Malformed / missing / unknown outcome payloads fail closed.
        assert_eq!(parse_remediation_plan_json(&serde_json::json!({})), None);
        assert_eq!(
            parse_remediation_plan_json(
                &serde_json::json!({ "fingerprint": "fp", "decision": {} })
            ),
            None
        );
        assert_eq!(
            parse_remediation_plan_json(&serde_json::json!({
                "fingerprint": "fp",
                "decision": { "outcome": "unknown_variant" }
            })),
            None
        );
        assert_eq!(
            parse_remediation_plan_json(&serde_json::json!({
                "fingerprint": "",
                "decision": { "outcome": "disabled" }
            })),
            None
        );
    }

    #[test]
    fn sanitizes_bearer_token_and_rejects_crlf_and_control_chars() {
        assert_eq!(
            sanitize_bearer_token("  kiln_0123456789abcdef01234567  "),
            Some("kiln_0123456789abcdef01234567".to_owned())
        );
        assert_eq!(sanitize_bearer_token(""), None);
        assert_eq!(sanitize_bearer_token("   \t  "), None);
        assert_eq!(sanitize_bearer_token("kiln_abc\r\nX-Injected: 1"), None);
        assert_eq!(sanitize_bearer_token("kiln_abc\n"), None);
        assert_eq!(sanitize_bearer_token("kiln_abc\x00def"), None);
        assert_eq!(sanitize_bearer_token("kiln_abc def"), None);
    }

    #[test]
    fn cockpit_snapshot_serde_defaults_backward_compatible() {
        let legacy_json = serde_json::json!({
            "machines": [],
            "claims": [],
            "work": [],
            "attempts": [],
            "panes": [],
            "dispatch_state": "running",
            "error": null,
            "observed_at_ms": 123,
            "head_rv": 7,
            "finalizers": [],
            "reconcile_plan": null
        });
        let decoded: Result<CockpitSnapshot, _> = serde_json::from_value(legacy_json);
        assert!(decoded.is_ok());
        if let Ok(snap) = decoded {
            assert!(snap.tokens.is_empty());
            assert!(snap.approvals.is_empty());
            assert_eq!(snap.workload_identity, None);
        }
    }

    #[test]
    fn parses_live_policy_json_and_rejects_malformed() {
        let envelope = serde_json::json!({
            "policy": {
                "generation": 4,
                "autonomous_reconcile": true,
                "auto_remediate": false,
                "machine_slot_overrides": {
                    "aspen3": 6,
                    "aspen1": 2
                },
                "tick_ms": 5_000,
                "updated_ms": 123_456
            }
        });
        let mut expected_overrides = BTreeMap::new();
        expected_overrides.insert("aspen1".to_owned(), 2);
        expected_overrides.insert("aspen3".to_owned(), 6);
        assert_eq!(
            parse_live_policy_json(&envelope),
            Some(LivePolicyView {
                generation: 4,
                autonomous_reconcile: true,
                auto_remediate: false,
                machine_slot_overrides: expected_overrides,
            })
        );

        // Direct policy object without overrides defaults machine_slot_overrides to empty.
        let direct = serde_json::json!({
            "generation": 0,
            "autonomous_reconcile": false,
            "auto_remediate": true
        });
        assert_eq!(
            parse_live_policy_json(&direct),
            Some(LivePolicyView {
                generation: 0,
                autonomous_reconcile: false,
                auto_remediate: true,
                machine_slot_overrides: BTreeMap::new(),
            })
        );

        // Negative cases fail closed.
        assert_eq!(parse_live_policy_json(&serde_json::json!({})), None);
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({ "policy": "not-an-object" })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true
                }
            })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true,
                    "auto_remediate": false,
                    "machine_slot_overrides": { "aspen3": 999 }
                }
            })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true,
                    "auto_remediate": false,
                    "machine_slot_overrides": { "": 2 }
                }
            })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true,
                    "auto_remediate": false,
                    "machine_slot_overrides": ["bad"]
                }
            })),
            None
        );
    }

    #[test]
    fn parses_autoscale_decision_variants_and_rejects_malformed() {
        let scale_up = serde_json::json!({
            "decision": {
                "action": "scale_up",
                "pool_id": "nix-builders",
                "delta": 2,
                "current_workers": 1,
                "target_workers": 3,
                "estimated_hourly_cents": 300,
                "reason": "scaling up by 2 to 3 workers"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&scale_up),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "scale_up".to_owned(),
                delta: 2,
                current_workers: 1,
                target_workers: 3,
                reason: "scaling up by 2 to 3 workers".to_owned(),
            })
        );

        let apply_scale_down = serde_json::json!({
            "report": {
                "pool_id": "nix-builders",
                "provider": "micro_vm_pool",
                "applied": true,
                "provisioned": [],
                "retired": ["w-1", "w-2"],
                "decision": {
                    "action": "scale_down",
                    "pool_id": "nix-builders",
                    "delta": 2,
                    "current_workers": 3,
                    "target_workers": 1,
                    "estimated_hourly_cents": 100,
                    "reason": "scaling down 2 idle workers to 1"
                }
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&apply_scale_down),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "scale_down".to_owned(),
                delta: 2,
                current_workers: 3,
                target_workers: 1,
                reason: "scaling down 2 idle workers to 1".to_owned(),
            })
        );

        let hold = serde_json::json!({
            "decision": {
                "action": "hold",
                "pool_id": "nix-builders",
                "current_workers": 2,
                "reason": "holding at 2 workers"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&hold),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "hold".to_owned(),
                delta: 0,
                current_workers: 2,
                target_workers: 2,
                reason: "holding at 2 workers".to_owned(),
            })
        );

        let cooldown = serde_json::json!({
            "decision": {
                "action": "cooldown_active",
                "pool_id": "nix-builders",
                "retry_after_ms": 20_000,
                "reason": "scale-up cooldown active"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&cooldown),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "cooldown_active".to_owned(),
                delta: 0,
                current_workers: 0,
                target_workers: 0,
                reason: "scale-up cooldown active".to_owned(),
            })
        );

        let budget_capped = serde_json::json!({
            "decision": {
                "action": "budget_capped",
                "pool_id": "nix-builders",
                "current_workers": 1,
                "max_affordable_workers": 1,
                "max_hourly_budget_cents": 100,
                "reason": "exceeds hourly budget ceiling"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&budget_capped),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "budget_capped".to_owned(),
                delta: 0,
                current_workers: 1,
                target_workers: 1,
                reason: "exceeds hourly budget ceiling".to_owned(),
            })
        );

        // Negative cases fail closed.
        assert_eq!(parse_autoscale_decision_json(&serde_json::json!({})), None);
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({ "decision": "bad" })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "unknown_action",
                    "pool_id": "nix-builders",
                    "reason": "nope"
                }
            })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "scale_up",
                    "pool_id": "nix-builders",
                    "reason": "missing delta/workers"
                }
            })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "cooldown_active",
                    "pool_id": "nix-builders",
                    "reason": "missing retry_after_ms"
                }
            })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "hold",
                    "pool_id": "",
                    "current_workers": 1,
                    "reason": "empty pool"
                }
            })),
            None
        );
    }

    #[test]
    fn formats_live_sdlc_mutation_summaries_and_scale_payload() {
        let auth = test_peer_admin_auth();
        let reload_disk = PendingMutation::ReloadConfig {
            witness: prove_live_policy_reload(&auth, LivePolicyReloadMode::ReloadDisk)
                .unwrap_or_else(|_| unreachable!()),
            machine_slot: None,
            autonomous_reconcile: None,
            auto_remediate: None,
            reload_from_disk: true,
        };
        assert!(reload_disk.summary().contains("reload from disk"));

        let reload_inline = PendingMutation::ReloadConfig {
            witness: prove_live_policy_reload(&auth, LivePolicyReloadMode::Reconcile)
                .unwrap_or_else(|_| unreachable!()),
            machine_slot: Some(("aspen3".to_owned(), 6)),
            autonomous_reconcile: Some(true),
            auto_remediate: Some(false),
            reload_from_disk: false,
        };
        let inline_summary = reload_inline.summary();
        assert!(inline_summary.contains("aspen3"));
        assert!(inline_summary.contains("max_slots=6"));
        assert!(inline_summary.contains("autonomous_reconcile=true"));
        assert!(inline_summary.contains("auto_remediate=false"));

        let reload_noop = PendingMutation::ReloadConfig {
            witness: prove_live_policy_reload(&auth, LivePolicyReloadMode::Remediate)
                .unwrap_or_else(|_| unreachable!()),
            machine_slot: None,
            autonomous_reconcile: None,
            auto_remediate: None,
            reload_from_disk: false,
        };
        assert!(reload_noop.summary().contains("no-op"));

        let apply_rem = PendingMutation::ApplyRemediation {
            witness: prove_remediation_apply(&auth, "onixresearch/kiln:cand-42:cargo-test")
                .unwrap_or_else(|_| unreachable!()),
            repository: "onixresearch/kiln".to_owned(),
            branch: "main".to_owned(),
            revision: "0123456789abcdef0123456789".to_owned(),
            candidate_id: "cand-42".to_owned(),
            gate_name: "cargo-test".to_owned(),
            error_summary: "assertion failed in smoke test".to_owned(),
        };
        let rem_summary = apply_rem.summary();
        assert!(rem_summary.contains("APPLY REMEDIATION"));
        assert!(rem_summary.contains("onixresearch/kiln"));
        assert!(rem_summary.contains("cand-42"));
        assert!(rem_summary.contains("cargo-test"));

        let apply_scale = PendingMutation::ApplyComputeScale {
            witness: prove_compute_scale_apply(
                &auth,
                "nix-builders",
                ComputeProviderKind::MicroVmPool,
                false,
            )
            .unwrap_or_else(|_| unreachable!()),
            min_workers: 1,
            max_workers: 8,
            queue_depth: 6,
            active_workers: 1,
            idle_workers: 0,
            pressure_permille: 840,
        };
        let scale_summary = apply_scale.summary();
        assert!(scale_summary.contains("APPLY COMPUTE SCALE"));
        assert!(scale_summary.contains("nix-builders"));
        assert!(scale_summary.contains("1..=8"));
        assert!(scale_summary.contains("queue=6"));
        assert!(scale_summary.contains("pressure=84%"));

        let payload = build_compute_scale_payload(&ComputeScaleInput {
            pool_id: "nix-builders",
            provider: "micro_vm_pool",
            min_workers: 10,
            max_workers: 8,
            queue_depth: 4,
            active_workers: 2,
            idle_workers: 1,
            pressure_permille: 1_500,
        });
        assert_eq!(
            payload.pointer("/spec/min_workers").and_then(Value::as_u64),
            Some(8)
        );
        assert_eq!(
            payload
                .pointer("/observation/pressure_permille")
                .and_then(Value::as_u64),
            Some(1_000)
        );
    }

    #[test]
    fn force_clear_finalizer_validation_routing_and_clearable_keys() {
        let (subpath, payload) =
            build_force_clear_request("att-42", "worktree_pruned", "  verified clean  ")
                .unwrap_or_default();
        assert_eq!(subpath, "/finalizers/att-42/force-clear");
        assert_eq!(
            payload,
            serde_json::json!({
                "key": "worktree_pruned",
                "reason": "verified clean"
            })
        );

        let auth = test_peer_admin_auth();
        let mutation = PendingMutation::ForceClearFinalizer {
            witness: prove_finalizer_force_clear(
                &auth,
                "att-42",
                "finalizer_stuck",
                &["claim_released"],
                "claim_released",
                "stale fence cleared",
            )
            .unwrap_or_else(|_| unreachable!()),
        };
        let summary = mutation.summary();
        assert!(summary.contains("FORCE-CLEAR"));
        assert!(summary.contains("claim_released"));
        assert!(summary.contains("att-42"));
        assert!(summary.contains("stale fence cleared"));

        // Negative cases fail closed.
        assert!(build_force_clear_request("", "worktree_pruned", "ok").is_err());
        assert!(build_force_clear_request("att/bad", "worktree_pruned", "ok").is_err());
        assert!(build_force_clear_request("att-42", "bogus_key", "ok").is_err());
        assert!(build_force_clear_request("att-42", "worktree_pruned", "   ").is_err());
        assert!(build_force_clear_request("att-42", "worktree_pruned", "line1\nline2").is_err());
        let too_long = "x".repeat(MAX_FORCE_CLEAR_REASON_BYTES + 1);
        assert!(build_force_clear_request("att-42", "worktree_pruned", &too_long).is_err());

        // Clearable key ordering prioritizes stuck_key, deduplicates pending keys,
        // and returns empty for terminal attempts.
        let mut pending_map = BTreeMap::new();
        pending_map.insert(
            "att-stuck".to_owned(),
            vec!["claim_released".to_owned(), "worktree_pruned".to_owned()],
        );
        pending_map.insert("att-term".to_owned(), vec!["worktree_pruned".to_owned()]);
        let stuck_row = FinalizerRow {
            attempt: "att-stuck".to_owned(),
            phase: "finalizer_stuck".to_owned(),
            pending_count: 2,
            stuck_key: Some("worktree_pruned".to_owned()),
            last_error: Some("dirty".to_owned()),
        };
        assert_eq!(
            finalizer_clearable_keys(&stuck_row, &pending_map),
            vec!["worktree_pruned".to_owned(), "claim_released".to_owned()]
        );
        let term_row = FinalizerRow {
            attempt: "att-term".to_owned(),
            phase: "terminal".to_owned(),
            pending_count: 0,
            stuck_key: None,
            last_error: None,
        };
        assert!(finalizer_clearable_keys(&term_row, &pending_map).is_empty());
    }

    #[test]
    fn machine_conditions_parse_format_tone_and_filter() {
        let raw = r#"{
            "head_rv": 88,
            "machines": {
                "machines": [
                    {
                        "machine": "aspen3",
                        "health": "available",
                        "draining": false,
                        "slots": { "omp": { "free": 2, "capacity": 4 } }
                    }
                ]
            },
            "drift": {
                "aspen3": {
                    "machine": "aspen3",
                    "drift": {
                        "state": "drifted",
                        "expected_rev": "abcdef1234567890",
                        "observed_rev": "1111222233334444",
                        "expected_generation": 9,
                        "observed_generation": 8
                    },
                    "status": {
                        "machine": "aspen3",
                        "observed_generation": 8,
                        "conditions": [
                            { "kind": "ready", "status": "true", "observed_generation": 8, "reason": "all units active", "updated_ms": 100 },
                            { "kind": "synced", "status": "false", "observed_generation": 8, "reason": "generation mismatch", "updated_ms": 100 },
                            { "kind": "smoke_passed", "status": "unknown", "observed_generation": 8, "reason": "", "updated_ms": 100 },
                            { "kind": "degraded", "status": "false", "observed_generation": 8, "reason": "", "updated_ms": 100 }
                        ]
                    }
                }
            },
            "claims": { "claims": [] },
            "work": { "ranked": [], "blocked": [] },
            "attempts": { "attempts": [] },
            "finalizers": {}
        }"#;

        let Some(snap) = parse_snapshot_json(raw, 5_000) else {
            assert!(parse_snapshot_json(raw, 5_000).is_some());
            return;
        };
        let Some(m) = snap.machines.first() else {
            assert!(!snap.machines.is_empty());
            return;
        };
        assert_eq!(m.drift_state.as_deref(), Some("drifted"));
        assert_eq!(
            m.drift_detail.as_deref(),
            Some("rev 11112222->abcdef12 gen 8/9")
        );
        assert_eq!(m.conditions.len(), 4);

        let labels: Vec<String> = m
            .conditions
            .iter()
            .map(format_condition_badge_label)
            .collect();
        assert_eq!(
            labels,
            vec!["READY=T", "SYNCED=F", "SMOKE_PASSED=?", "DEGRADED=F"]
        );

        let tones: Vec<SignalTone> = m.conditions.iter().map(condition_signal_tone).collect();
        assert_eq!(
            tones,
            vec![
                SignalTone::Success,
                SignalTone::Warning,
                SignalTone::Queued,
                SignalTone::Success
            ]
        );
        let degraded_true = MachineConditionSummary {
            kind: "degraded".to_owned(),
            status: "true".to_owned(),
            observed_generation: Some(9),
            reason: "systemd failed".to_owned(),
        };
        assert_eq!(condition_signal_tone(&degraded_true), SignalTone::Danger);

        let summary = format_machine_conditions_summary(&m.conditions);
        assert_eq!(
            summary,
            "ready=true, synced=false (generation mismatch), smoke_passed=unknown, degraded=false"
        );
        assert!(machine_matches_filter(m, "generation mismatch"));
        assert!(machine_matches_filter(m, "smoke_passed"));
        assert!(!machine_matches_filter(m, "nonexistent-host"));

        let plain = format_plain_snapshot("http://127.0.0.1:8095", &snap);
        assert!(plain.contains("cond[ready=true, synced=false (generation mismatch)"));
    }

    #[test]
    fn watch_deltas_and_bookmark_rv_apply_in_place_and_410_triggers_resync() {
        let mut snap = CockpitSnapshot {
            machines: vec![MachineRow {
                name: "aspen3".into(),
                health: "available".into(),
                drift_state: Some("in_sync".into()),
                ..MachineRow::default()
            }],
            head_rv: 10,
            observed_at_ms: 1_000,
            dispatch_state: "running".into(),
            ..CockpitSnapshot::default()
        };

        // 1. Bookmark-only advancement updates head_rv & observed_at_ms in-place without resync.
        let bm_raw = r#"{
            "head_rv": 14,
            "since_rv": 10,
            "events": [
                { "rv": 14, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
            ],
            "bookmark": { "rv": 14, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
        }"#;
        let Some(bm_batch) = parse_watch_poll_batch(bm_raw) else {
            assert!(parse_watch_poll_batch(bm_raw).is_some());
            return;
        };
        assert_eq!(
            apply_watch_batch(&mut snap, 10, &bm_batch, 2_000),
            DeltaApplyOutcome::Applied {
                cursor_rv: 14,
                deltas_applied: 0,
                bookmark_updated: true,
            }
        );
        assert_eq!(snap.head_rv, 14);
        assert_eq!(snap.observed_at_ms, 2_000);

        // 2. Multi-resource incremental delta batch: claim add + pause + drift/conditions + finalizer.
        let claim_payload = serde_json::json!({
            "identity": "clm-1",
            "scope": { "target": { "repository": "onixresearch/kiln" } },
            "holder": { "tool": "antigravity", "host": "aspen3" },
            "fence": 77,
            "purpose": "verify watch"
        })
        .to_string();
        let pause_payload = serde_json::json!({
            "Paused": { "reason": "kernel deploy", "since_ms": 1, "drain_deadline_ms": 2 }
        })
        .to_string();
        let drift_payload = serde_json::json!({
            "machine": "aspen3",
            "status": {
                "conditions": [
                    { "kind": "ready", "status": "false", "reason": "rebooting" },
                    { "kind": "degraded", "status": "true", "reason": "kernel switch" }
                ]
            },
            "drift": {
                "state": "degraded",
                "reason": "rebooting"
            }
        })
        .to_string();
        let fin_payload = serde_json::json!({
            "phase": {
                "phase": "finalizer_stuck",
                "stuck_key": "worktree_pruned",
                "last_error": "permission denied"
            },
            "pending": ["worktree_pruned"]
        })
        .to_string();
        let delta_raw = serde_json::json!({
            "head_rv": 18,
            "events": [
                { "rv": 15, "kind": "added", "resource": "claim", "key": "clm-1", "payload_json": claim_payload },
                { "rv": 16, "kind": "modified", "resource": "machine_scheduling", "key": "aspen3", "payload_json": pause_payload },
                { "rv": 17, "kind": "modified", "resource": "machine_drift", "key": "aspen3", "payload_json": drift_payload },
                { "rv": 18, "kind": "added", "resource": "finalizer", "key": "att-9", "payload_json": fin_payload }
            ],
            "bookmark": { "rv": 19, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
        })
        .to_string();
        let Some(delta_batch) = parse_watch_poll_batch(&delta_raw) else {
            assert!(parse_watch_poll_batch(&delta_raw).is_some());
            return;
        };
        assert_eq!(
            apply_watch_batch(&mut snap, 14, &delta_batch, 3_000),
            DeltaApplyOutcome::Applied {
                cursor_rv: 19,
                deltas_applied: 4,
                bookmark_updated: true,
            }
        );
        assert_eq!(snap.head_rv, 19);
        assert_eq!(snap.claims.len(), 1);
        assert_eq!(
            snap.claims.first().map(|c| c.scope.as_str()),
            Some("onixresearch/kiln")
        );
        assert_eq!(
            snap.machines
                .first()
                .and_then(|m| m.pause_reason.as_deref()),
            Some("kernel deploy")
        );
        assert_eq!(
            snap.machines.first().and_then(|m| m.drift_state.as_deref()),
            Some("degraded")
        );
        assert_eq!(
            snap.machines
                .first()
                .and_then(|m| m.drift_detail.as_deref()),
            Some("rebooting")
        );
        assert_eq!(snap.machines.first().map(|m| m.conditions.len()), Some(2));
        assert_eq!(snap.finalizers.len(), 1);
        assert_eq!(
            snap.finalizer_pending_keys.get("att-9"),
            Some(&vec!["worktree_pruned".to_owned()])
        );

        // 3. Delete claim + resume + force-clear finalizer terminal transition in-place.
        let terminal_fin = serde_json::json!({
            "phase": {
                "phase": "terminal",
                "outcome": "succeeded",
                "completed_ms": 3500,
                "force_cleared": true
            },
            "pending": []
        })
        .to_string();
        let cleanup_raw = serde_json::json!({
            "head_rv": 22,
            "events": [
                { "rv": 20, "kind": "deleted", "resource": "claim", "key": "clm-1" },
                { "rv": 21, "kind": "modified", "resource": "machine_scheduling", "key": "aspen3", "payload_json": "\"Active\"" },
                { "rv": 22, "kind": "modified", "resource": "finalizer", "key": "att-9", "payload_json": terminal_fin }
            ],
            "bookmark": { "rv": 22, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
        })
        .to_string();
        let Some(cleanup_batch) = parse_watch_poll_batch(&cleanup_raw) else {
            assert!(parse_watch_poll_batch(&cleanup_raw).is_some());
            return;
        };
        assert_eq!(
            apply_watch_batch(&mut snap, 19, &cleanup_batch, 4_000),
            DeltaApplyOutcome::Applied {
                cursor_rv: 22,
                deltas_applied: 3,
                bookmark_updated: true,
            }
        );
        assert!(snap.claims.is_empty());
        assert_eq!(
            snap.machines
                .first()
                .and_then(|m| m.pause_reason.as_deref()),
            None
        );
        assert!(!snap.finalizer_pending_keys.contains_key("att-9"));
        assert_eq!(
            snap.finalizers.first().map(|f| f.phase.as_str()),
            Some("terminal")
        );

        // 4. 410 resync_required, RV regression, and unsupported resource fail closed atomically.
        let gone_raw = r#"{"code":"resync_required","current_head_rv":200}"#;
        let Some(gone_batch) = parse_watch_poll_batch(gone_raw) else {
            assert!(parse_watch_poll_batch(gone_raw).is_some());
            return;
        };
        assert!(matches!(
            apply_watch_batch(&mut snap, 22, &gone_batch, 5_000),
            DeltaApplyOutcome::FullResyncRequired { .. }
        ));
        assert_eq!(snap.head_rv, 22);

        let regressed = WatchPollBatch {
            head_rv: 5,
            bookmark_rv: 5,
            events: Vec::new(),
            resync_required: false,
        };
        assert!(matches!(
            apply_watch_batch(&mut snap, 22, &regressed, 5_000),
            DeltaApplyOutcome::FullResyncRequired { .. }
        ));

        let unsupported = WatchPollBatch {
            head_rv: 24,
            bookmark_rv: 24,
            events: vec![WatchEventFrame {
                rv: 23,
                kind: "added".to_owned(),
                resource: "work".to_owned(),
                key: "wk-1".to_owned(),
                payload_json: None,
            }],
            resync_required: false,
        };
        assert!(matches!(
            apply_watch_batch(&mut snap, 22, &unsupported, 5_000),
            DeltaApplyOutcome::FullResyncRequired { .. }
        ));
        assert_eq!(snap.head_rv, 22);
    }

    #[test]
    fn prompt_capture_endpoint_pane_work_egglog_and_claim_delta_helpers() {
        // Attempt prompt uses kiln-fleet's exact `{"text": ...}` wire field and rejects empty/control chars.
        let prompt_payload = build_attempt_prompt_payload("  status update?  ");
        assert_eq!(
            prompt_payload,
            Ok(serde_json::json!({ "text": "status update?" }))
        );
        assert!(build_attempt_prompt_payload("   ").is_err());
        assert!(build_attempt_prompt_payload("bad\x00ctrl").is_err());

        // Pane capture puts `lines` in query string (empty JSON body `{}`) and rejects traversal/invalid IDs.
        assert_eq!(
            build_pane_capture_subpath("aspen3", "w1:p1", DEFAULT_PANE_CAPTURE_LINES),
            Ok("/machines/aspen3/windows/w1:p1/capture?lines=40".to_owned())
        );
        assert_eq!(
            build_pane_capture_subpath("aspen3", "w1:p1", 0),
            Ok("/machines/aspen3/windows/w1:p1/capture?lines=1".to_owned())
        );
        assert!(build_pane_capture_subpath("bad/host", "w1:p1", 40).is_err());
        assert!(build_pane_capture_subpath("aspen3", "bad/pane", 40).is_err());

        // Egglog URL respects custom web-service endpoints while routing local :8095 to remote console.
        assert_eq!(
            resolve_egglog_url(DEFAULT_LOCAL_URL),
            format!("{DEFAULT_REMOTE_URL}/api/verify/egglog")
        );
        assert_eq!(
            resolve_egglog_url("https://staging.kiln.dev/"),
            "https://staging.kiln.dev/api/verify/egglog"
        );

        // Endpoint label never mislabels custom URLs as KILN.BLR.DEV.
        assert_eq!(format_endpoint_label(DEFAULT_LOCAL_URL), "LOCAL :8095");
        assert_eq!(format_endpoint_label(DEFAULT_REMOTE_URL), "KILN.BLR.DEV");
        assert_eq!(
            format_endpoint_label("http://100.110.43.11:8095"),
            "100.110.43.11:8095"
        );

        // Pane subtitle omits empty separators on live Herdr windows.
        assert_eq!(
            format_pane_subtitle("", ""),
            "Observed Herdr pane (click CAPTURE for live output)"
        );
        assert_eq!(format_pane_subtitle("bash", ""), "bash");
        assert_eq!(format_pane_subtitle("", "editor"), "editor");
        assert_eq!(format_pane_subtitle("omp", "omp"), "omp");
        assert_eq!(format_pane_subtitle("omp", "kiln"), "omp  —  kiln");

        // Work filter matches status and priority as well as repo and title.
        let blocked_work = WorkRow {
            repository: "onixresearch/kiln".to_owned(),
            title: "fix race".to_owned(),
            priority: 50,
            blocked: true,
            interactive: false,
            ..WorkRow::default()
        };
        assert!(work_matches_filter(&blocked_work, None, "blocked"));
        assert!(work_matches_filter(&blocked_work, None, "p50"));
        assert!(!work_matches_filter(&blocked_work, None, "ready"));

        // Egglog output classifier distinguishes verified, counterexample, and error.
        assert_eq!(
            classify_egglog_output(r#"{"receipt":{"verdict":"verified"}}"#),
            (SignalTone::Success, "VERIFIED")
        );
        assert_eq!(
            classify_egglog_output(r#"{"verdict":"counterexample"}"#),
            (SignalTone::Warning, "COUNTEREXAMPLE")
        );
        assert_eq!(
            classify_egglog_output("Invalid JSON: EOF"),
            (SignalTone::Danger, "ERROR")
        );

        // Watch claim delta preserves narrow path scope (`target path`) and whole scope (`target .`).
        let narrow = serde_json::json!({
            "identity": "c-narrow",
            "scope": { "target": { "repository": "onixresearch/kiln" }, "path": { "path": "crates/kiln-fleet" } },
            "holder": { "tool": "antigravity", "host": "britton-desktop" },
            "fence": 77,
            "purpose": "test narrow"
        });
        let row = parse_claim_row_from_value(&narrow, "c-narrow");
        assert_eq!(
            row.as_ref().map(|r| r.scope.as_str()),
            Some("onixresearch/kiln crates/kiln-fleet")
        );

        let whole = serde_json::json!({
            "identity": "c-whole",
            "scope": { "target": { "machine": "aspen3" }, "path": "whole" },
            "holder": { "tool": "onix-deploy", "host": "britton-desktop" },
            "fence": 78,
            "purpose": "deploy"
        });
        let row_whole = parse_claim_row_from_value(&whole, "c-whole");
        assert_eq!(
            row_whole.as_ref().map(|r| r.scope.as_str()),
            Some("aspen3 .")
        );
    }

    #[test]
    fn work_queue_badges_meta_extraction_fallback_and_filters_work() {
        // 1. Rich /v1/work JSON extraction populates WorkItemMeta and WorkQueueSummary.
        let rich_work_json = serde_json::json!({
            "ready_unclaimed": 1,
            "total_ranked": 105,
            "total_blocked": 1,
            "truncated": true,
            "ranked": [
                {
                    "identity": "id-fleet",
                    "priority": 10,
                    "repository": "onixresearch/kiln",
                    "title": "implement-gate",
                    "permitted_paths": ["crates/kiln-fleet", "src/"],
                    "sources": [{ "kind": "cairn_task" }],
                    "interactive": true,
                    "exhausted": false,
                    "attempt_count": 0,
                    "budget_attempts": 2,
                    "dispatch_target": "fleet",
                    "deferral_reason": null
                },
                {
                    "identity": "id-exh",
                    "priority": 20,
                    "repository": "onixresearch/kiln",
                    "title": "greet-by-name",
                    "permitted_paths": ["src/"],
                    "sources": [{ "kind": "cairn_task" }],
                    "interactive": true,
                    "exhausted": true,
                    "attempt_count": 2,
                    "budget_attempts": 2,
                    "dispatch_target": "fleet",
                    "deferral_reason": "attempt budget exhausted"
                },
                {
                    "identity": "id-lat",
                    "priority": 30,
                    "repository": "onixresearch/lattice",
                    "title": "non-interactive-job",
                    "permitted_paths": ["docs/"],
                    "sources": [{ "kind": "github_issue" }],
                    "interactive": false,
                    "exhausted": false,
                    "attempt_count": 0,
                    "budget_attempts": 2,
                    "dispatch_target": "lattice",
                    "deferral_reason": "work does not permit interactive_agent; left for Lattice"
                }
            ],
            "blocked": [
                {
                    "identity": "id-blk",
                    "repository": "onixresearch/kiln",
                    "title": "blocked-work",
                    "sources": [{ "kind": "cairn_task" }],
                    "reasons": ["waiting on dependency"]
                }
            ]
        });

        let work_rows = parse_work_json(&rich_work_json);
        let (meta_map, summary) = parse_work_meta_and_summary(&rich_work_json);
        assert_eq!(summary.ready_unclaimed, 1);
        assert_eq!(summary.total_ranked, 105);
        assert_eq!(summary.total_blocked, 1);
        assert!(summary.truncated);

        let fleet_row = work_rows.first().unwrap_or_else(|| unreachable!());
        let exh_row = work_rows.get(1).unwrap_or_else(|| unreachable!());
        let lat_row = work_rows.get(2).unwrap_or_else(|| unreachable!());
        let blk_row = work_rows.get(3).unwrap_or_else(|| unreachable!());

        let fleet_meta = meta_map.get(&work_meta_key(&fleet_row.repository, &fleet_row.title));
        let exh_meta = meta_map.get(&work_meta_key(&exh_row.repository, &exh_row.title));
        let lat_meta = meta_map.get(&work_meta_key(&lat_row.repository, &lat_row.title));
        let blk_meta = meta_map.get(&work_meta_key(&blk_row.repository, &blk_row.title));

        assert_eq!(
            classify_work_badge(fleet_row, fleet_meta),
            ("INT", SignalTone::Success)
        );
        assert_eq!(
            classify_work_badge(exh_row, exh_meta),
            ("EXH", SignalTone::Danger)
        );
        assert_eq!(
            classify_work_badge(lat_row, lat_meta),
            ("LAT", SignalTone::Queued)
        );
        assert_eq!(
            classify_work_badge(blk_row, blk_meta),
            ("BLK", SignalTone::Warning)
        );

        let counts = summarize_work_queue(&work_rows, &meta_map, &summary);
        assert_eq!(
            counts,
            WorkQueueCounts {
                total: 106,
                fleet_ready: 1,
                lattice: 1,
                exhausted: 1,
                blocked: 1,
                truncated: true,
            }
        );

        // Secondary metadata rendering.
        assert_eq!(
            format_work_secondary_meta(exh_row, exh_meta).as_deref(),
            Some("2/2 attempts  ·  cairn_task  ·  attempt budget exhausted")
        );
        assert_eq!(
            format_work_secondary_meta(fleet_row, fleet_meta).as_deref(),
            Some("cairn_task  ·  paths: crates/kiln-fleet, src/")
        );

        // Filter matching covers INT/Fleet, EXH/Exhausted, LAT/Lattice, BLK/Blocked, and deferral reasons.
        assert!(work_matches_filter(fleet_row, fleet_meta, "int"));
        assert!(work_matches_filter(fleet_row, fleet_meta, "fleet"));
        assert!(!work_matches_filter(fleet_row, fleet_meta, "lattice"));
        assert!(work_matches_filter(exh_row, exh_meta, "exh"));
        assert!(work_matches_filter(exh_row, exh_meta, "exhausted"));
        assert!(work_matches_filter(exh_row, exh_meta, "budget"));
        assert!(work_matches_filter(exh_row, exh_meta, "fleet"));
        assert!(!work_matches_filter(exh_row, exh_meta, "lattice"));
        assert!(work_matches_filter(lat_row, lat_meta, "lat"));
        assert!(work_matches_filter(lat_row, lat_meta, "lattice"));
        assert!(work_matches_filter(lat_row, lat_meta, "interactive_agent"));
        assert!(!work_matches_filter(lat_row, lat_meta, "ready"));
        assert!(work_matches_filter(blk_row, blk_meta, "blk"));
        assert!(work_matches_filter(blk_row, blk_meta, "dependency"));

        // 2. Fallback inference from legacy /v1/work + /v1/attempts + /v1/dispatch/status.
        let legacy_work_json = serde_json::json!({
            "ready_unclaimed": 1,
            "ranked": [
                {
                    "identity": "id-legacy-exh",
                    "priority": 10,
                    "repository": "onixresearch/kiln",
                    "title": "greet-by-name",
                    "interactive": true
                },
                {
                    "identity": "id-legacy-lat",
                    "priority": 20,
                    "repository": "onixresearch/lattice",
                    "title": "sweeper",
                    "interactive": false
                },
                {
                    "identity": "id-legacy-deferred",
                    "priority": 30,
                    "repository": "onixresearch/kiln",
                    "title": "waiting-slot",
                    "interactive": true
                }
            ],
            "blocked": []
        });
        let legacy_rows = parse_work_json(&legacy_work_json);
        let (mut legacy_meta, legacy_summary) = parse_work_meta_and_summary(&legacy_work_json);
        assert_eq!(legacy_summary.total_ranked, 3);
        assert!(!legacy_summary.truncated);

        let attempts_json = serde_json::json!({
            "attempts": [
                { "work": "id-legacy-exh", "repository": "onixresearch/kiln", "title": "greet-by-name", "phase": "blocked" },
                { "work": "id-legacy-exh", "repository": "onixresearch/kiln", "title": "greet-by-name", "phase": "failed" }
            ]
        });
        let dispatch_json = serde_json::json!({
            "state": "running",
            "last_tick": {
                "deferred": [
                    { "work": "id-legacy-deferred", "reason": "all available machines are draining" }
                ]
            }
        });
        enrich_work_meta_with_fallbacks(
            &legacy_rows,
            &mut legacy_meta,
            Some(&attempts_json),
            Some(&dispatch_json),
        );

        let legacy_exh = legacy_meta
            .get(&work_meta_key("onixresearch/kiln", "greet-by-name"))
            .unwrap_or_else(|| unreachable!());
        assert!(legacy_exh.exhausted);
        assert_eq!(legacy_exh.attempt_count, 2);
        assert_eq!(
            legacy_exh.deferral_reason.as_deref(),
            Some("attempt budget exhausted")
        );

        let legacy_lat = legacy_meta
            .get(&work_meta_key("onixresearch/lattice", "sweeper"))
            .unwrap_or_else(|| unreachable!());
        assert!(!legacy_lat.exhausted);
        assert_eq!(legacy_lat.dispatch_target, "lattice");
        assert_eq!(
            legacy_lat.deferral_reason.as_deref(),
            Some("work does not permit interactive_agent; left for Lattice")
        );

        let legacy_def = legacy_meta
            .get(&work_meta_key("onixresearch/kiln", "waiting-slot"))
            .unwrap_or_else(|| unreachable!());
        assert!(!legacy_def.exhausted);
        assert_eq!(
            legacy_def.deferral_reason.as_deref(),
            Some("all available machines are draining")
        );
    }

    #[test]
    fn herdr_five_state_badges_and_attention_ranking_match_herdr_app() {
        assert_eq!(
            classify_herdr_pane_badge(Some("blocked"), true),
            ("BLOCKED", SignalTone::Danger)
        );
        assert_eq!(
            classify_herdr_pane_badge(Some("Blocked"), false),
            ("BLOCKED", SignalTone::Danger)
        );
        assert_eq!(
            classify_herdr_pane_badge(Some("working"), true),
            ("WORKING", SignalTone::Warning)
        );
        assert_eq!(
            classify_herdr_pane_badge(Some("idle"), false),
            ("DONE", SignalTone::Info)
        );
        assert_eq!(
            classify_herdr_pane_badge(Some("done"), true),
            ("DONE", SignalTone::Info)
        );
        assert_eq!(
            classify_herdr_pane_badge(Some("idle"), true),
            ("IDLE", SignalTone::Success)
        );
        assert_eq!(
            classify_herdr_pane_badge(Some("unknown"), true),
            ("SHELL", SignalTone::Queued)
        );
        assert_eq!(
            classify_herdr_pane_badge(None, true),
            ("SHELL", SignalTone::Queued)
        );

        let ranks = [
            herdr_attention_rank(Some("blocked"), true),
            herdr_attention_rank(Some("working"), true),
            herdr_attention_rank(Some("idle"), false),
            herdr_attention_rank(Some("done"), true),
            herdr_attention_rank(Some("idle"), true),
            herdr_attention_rank(Some("unknown"), true),
            herdr_attention_rank(None, true),
        ];
        assert_eq!(ranks, [0, 1, 2, 2, 3, 4, 4]);
    }

    #[test]
    fn parses_rich_herdr_pane_meta_and_legacy_three_field_fallback() {
        let rich_json = serde_json::json!({
            "machine": "aspen3",
            "windows": [
                {
                    "pane_id": "w1:p1",
                    "workspace_id": "ws-kiln",
                    "tab_id": "tab-build",
                    "agent_status": "working",
                    "agent": "codex",
                    "name": "kiln-worker-1",
                    "pane_label": "Build runner",
                    "cwd": "/home/brittonr/git/OnixResearch/kiln",
                    "foreground_cwd": "/home/brittonr/git/OnixResearch/kiln/crates/kiln-fleet",
                    "focused": true,
                    "seen": true,
                    "terminal_title_stripped": "cargo test -p kiln-fleet",
                    "scroll": {
                        "offset_from_bottom": 18,
                        "max_offset_from_bottom": 400,
                        "viewport_rows": 42
                    },
                    "revision": 77,
                    "terminal_id": "term-9"
                },
                {
                    "pane_id": "w1:p2",
                    "workspace_id": "ws-kiln",
                    "tab_id": "tab-build",
                    "label": "Reviewer pane",
                    "agent_status": "idle",
                    "seen": false
                },
                {
                    "pane_id": "w2:p1",
                    "workspace_id": "ws-legacy",
                    "tab_id": "tab-0"
                }
            ]
        });

        let parsed = parse_windows_meta_json("aspen3", &rich_json);
        assert_eq!(parsed.len(), 3);

        let Some(first) = parsed.first() else {
            assert_eq!(parsed.len(), 3);
            return;
        };
        assert_eq!(first.machine, "aspen3");
        assert_eq!(first.pane_id, "w1:p1");
        assert_eq!(first.workspace_id, "ws-kiln");
        assert_eq!(first.tab_id, "tab-build");
        assert_eq!(first.agent_status.as_deref(), Some("working"));
        assert_eq!(first.agent.as_deref(), Some("codex"));
        assert_eq!(first.name.as_deref(), Some("kiln-worker-1"));
        assert_eq!(first.pane_label.as_deref(), Some("Build runner"));
        assert!(first.focused);
        assert!(first.seen);
        assert_eq!(first.revision, Some(77));
        assert_eq!(first.terminal_id.as_deref(), Some("term-9"));
        assert_eq!(
            first.scroll,
            Some(HerdrScrollMetrics {
                offset_from_bottom: 18,
                max_offset_from_bottom: 400,
                viewport_rows: 42,
            })
        );

        let subtitle = format_herdr_pane_subtitle(Some(first), "", "");
        assert!(subtitle.contains("cargo test -p kiln-fleet"));
        assert!(subtitle.contains("codex"));
        assert!(subtitle.contains("~/…/crates/kiln-fleet"));
        assert!(!subtitle.contains("FOCUSED"));
        assert!(subtitle.contains("UP:18"));

        // Label alias + unseen idle => DONE.
        let Some(second) = parsed.get(1) else {
            assert_eq!(parsed.len(), 3);
            return;
        };
        assert_eq!(second.pane_label.as_deref(), Some("Reviewer pane"));
        assert!(!second.seen);
        assert_eq!(
            classify_herdr_pane_badge(second.agent_status.as_deref(), second.seen),
            ("DONE", SignalTone::Info)
        );

        // Legacy 3-field fallback defaults to seen=true and SHELL badge.
        let Some(legacy) = parsed.get(2) else {
            assert_eq!(parsed.len(), 3);
            return;
        };
        assert_eq!(legacy.workspace_id, "ws-legacy");
        assert_eq!(legacy.tab_id, "tab-0");
        assert!(legacy.seen);
        assert!(!legacy.focused);
        assert_eq!(legacy.agent_status, None);
        assert_eq!(
            classify_herdr_pane_badge(legacy.agent_status.as_deref(), legacy.seen),
            ("SHELL", SignalTone::Queued)
        );
        assert_eq!(
            format_herdr_pane_subtitle(Some(legacy), "", ""),
            "Observed Herdr pane (click CAPTURE for live output)"
        );
    }

    #[test]
    fn ansi_sgr_parser_handles_colors_styles_osc7501_stripping_and_malformed_escapes() {
        assert_eq!(
            build_pane_capture_ansi_subpath("aspen3", "w1:p1", DEFAULT_ANSI_CAPTURE_LINES),
            Ok(
                "/machines/aspen3/windows/w1:p1/capture?lines=500&format=ansi&source=visible"
                    .to_owned()
            )
        );
        assert!(build_pane_capture_ansi_subpath("bad/host", "w1:p1", 500).is_err());

        // Raw ANSI stream carrying OSC 7501 + 16-color + 256-color + 24-bit RGB + styles + CSI cursor ops.
        let raw = concat!(
            "\x1b]7501;app=codex:state=working:msg=Y29tcGlsaW5n\x1b\\",
            "\x1b[?25l\x1b[1;31mERR\x1b[0m ",
            "\x1b[2;3;38;5;196mhot\x1b[0m ",
            "\x1b[38;2;10;20;30;48;2;40;50;60mrgb\x1b[m\n",
            "\x1b]0;Window Title\x07\x1b[92mOK\x1b[0m"
        );

        // OSC 7501 must extract cleanly from the raw ANSI stream BEFORE escape stripping.
        assert_eq!(
            summarize_pane_osc7501(raw),
            Some("OSC 7501: codex:working (compiling)".to_owned())
        );

        let lines = parse_ansi_styled_lines(raw, 40);
        assert_eq!(lines.len(), 2);

        let Some(line0) = lines.first() else {
            assert_eq!(lines.len(), 2);
            return;
        };
        let plain0: String = line0.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(plain0, "ERR hot rgb");
        assert!(!plain0.contains("7501"));
        assert!(!plain0.contains("?25l"));

        let Some(err_span) = line0.first() else {
            assert!(!line0.is_empty());
            return;
        };
        assert_eq!(err_span.text, "ERR");
        assert!(err_span.bold);
        assert_eq!(err_span.fg, Some(AnsiRgb::new(243, 139, 168)));

        let Some(hot_span) = line0.get(2) else {
            assert!(line0.len() >= 5);
            return;
        };
        assert_eq!(hot_span.text, "hot");
        assert!(hot_span.dim);
        assert!(hot_span.italic);
        assert_eq!(hot_span.fg, Some(AnsiRgb::new(255, 0, 0)));

        let Some(rgb_span) = line0.get(4) else {
            assert!(line0.len() >= 5);
            return;
        };
        assert_eq!(rgb_span.text, "rgb");
        assert_eq!(rgb_span.fg, Some(AnsiRgb::new(10, 20, 30)));
        assert_eq!(rgb_span.bg, Some(AnsiRgb::new(40, 50, 60)));

        let Some(line1) = lines.get(1) else {
            assert_eq!(lines.len(), 2);
            return;
        };
        let Some(ok_span) = line1.first() else {
            assert!(!line1.is_empty());
            return;
        };
        assert_eq!(ok_span.text, "OK");
        assert_eq!(ok_span.fg, Some(AnsiRgb::new(137, 216, 139)));

        // Colon-separated RGB and 256-color grayscale + max_lines tail truncation.
        let tail_lines =
            parse_ansi_styled_lines("l1\nl2\n\x1b[38:2:12:34:56mcol\x1b[38;5;240mgray", 2);
        assert_eq!(tail_lines.len(), 2);
        let Some(last_line) = tail_lines.get(1) else {
            assert_eq!(tail_lines.len(), 2);
            return;
        };
        assert_eq!(
            last_line.first().and_then(|s| s.fg),
            Some(AnsiRgb::new(12, 34, 56))
        );
        assert_eq!(
            last_line.get(1).and_then(|s| s.fg),
            Some(AnsiRgb::new(88, 88, 88))
        );

        // Malformed / unterminated escapes must never panic.
        for malformed in [
            "\x1b",
            "\x1b[",
            "\x1b[38;2;255",
            "\x1b[38;5",
            "\x1b[99999999999999999999mhi",
            "\x1b]7501;unterminated",
            "\x1bPdcsterminatorless",
            "\x1b(",
        ] {
            let _ = parse_ansi_styled_lines(malformed, 10);
        }
        assert!(parse_ansi_styled_lines("abc", 0).is_empty());
    }

    #[test]
    fn links_attempts_to_panes_groups_by_hierarchy_orders_by_attention_and_filters() {
        let attempts = parse_attempts_json(&serde_json::json!({
            "attempts": [
                {
                    "attempt": "att-pane-direct",
                    "repository": "onixresearch/kiln",
                    "phase": "running",
                    "fence": 11,
                    "session": {
                        "machine": "aspen3",
                        "agent_name": "kiln-alpha",
                        "kind": "codex",
                        "workspace": {
                            "herdr_workspace": "ws-kiln",
                            "pane": "w1:p2"
                        }
                    }
                },
                {
                    "attempt": "att-name-link",
                    "repository": "onixresearch/herdr",
                    "phase": "blocked",
                    "fence": 12,
                    "session": {
                        "machine": "aspen3",
                        "agent_name": "kiln-beta",
                        "kind": "claude"
                    }
                },
                {
                    "attempt": "att-unlinked",
                    "repository": "onixresearch/lattice",
                    "phase": "starting",
                    "fence": 13,
                    "session": {
                        "machine": "aspen4",
                        "agent_name": "kiln-gamma",
                        "kind": "codex"
                    }
                }
            ]
        }));

        let windows_json = serde_json::json!({
            "windows": [
                {
                    "pane_id": "w1:p1",
                    "workspace_id": "ws-kiln",
                    "tab_id": "tab-main",
                    "agent_status": "idle",
                    "seen": true,
                    "cwd": "/home/brittonr/git/OnixResearch/kiln",
                    "terminal_title_stripped": "zsh shell"
                },
                {
                    "pane_id": "w1:p2",
                    "workspace_id": "ws-kiln",
                    "tab_id": "tab-main",
                    "agent_status": "working",
                    "agent": "codex",
                    "seen": true,
                    "cwd": "/home/brittonr/git/OnixResearch/kiln",
                    "terminal_title_stripped": "cargo clippy"
                },
                {
                    "pane_id": "w2:p1",
                    "workspace_id": "ws-herdr",
                    "tab_id": "tab-ui",
                    "agent_status": "blocked",
                    "agent": "claude",
                    "name": "kiln-beta",
                    "seen": false,
                    "cwd": "/home/brittonr/git/herdr",
                    "terminal_title_stripped": "approval needed"
                }
            ]
        });

        let panes = parse_windows_json("aspen3", &windows_json);
        let mut pane_meta = BTreeMap::new();
        for m in parse_windows_meta_json("aspen3", &windows_json) {
            pane_meta.insert(pane_meta_key(&m.machine, &m.pane_id), m);
        }

        let model = build_panes_view_model(&attempts, &panes, &pane_meta, "");
        assert_eq!(model.groups.len(), 2);
        assert_eq!(model.unlinked_attempts.len(), 1);
        assert_eq!(
            model
                .unlinked_attempts
                .first()
                .map(|a| a.attempt_id.as_str()),
            Some("att-unlinked")
        );

        // Group with BLOCKED pane must sort ahead of group with WORKING/IDLE panes.
        let Some(first_group) = model.groups.first() else {
            assert_eq!(model.groups.len(), 2);
            return;
        };
        assert_eq!(first_group.machine, "aspen3");
        assert_eq!(first_group.workspace_id, "ws-herdr");
        assert_eq!(first_group.tab_id, "tab-ui");
        assert_eq!(
            first_group
                .items
                .first()
                .and_then(|i| i.attempt)
                .map(|a| a.attempt_id.as_str()),
            Some("att-name-link")
        );

        // Within ws-kiln/tab-main, WORKING linked pane (w1:p2) sorts before IDLE pane (w1:p1).
        let Some(second_group) = model.groups.get(1) else {
            assert_eq!(model.groups.len(), 2);
            return;
        };
        assert_eq!(second_group.workspace_id, "ws-kiln");
        assert_eq!(second_group.items.len(), 2);
        assert_eq!(
            second_group.items.first().map(|i| i.pane.pane_id.as_str()),
            Some("w1:p2")
        );
        assert_eq!(
            second_group
                .items
                .first()
                .and_then(|i| i.attempt)
                .map(|a| a.attempt_id.as_str()),
            Some("att-pane-direct")
        );
        assert_eq!(
            second_group.items.get(1).map(|i| i.pane.pane_id.as_str()),
            Some("w1:p1")
        );
        assert!(second_group.items.get(1).and_then(|i| i.attempt).is_none());

        // Filter by workspace_id, tab_id, agent, agent_status, cwd, and terminal_title_stripped.
        for (query, expected_pane) in [
            ("ws-herdr", "w2:p1"),
            ("tab-ui", "w2:p1"),
            ("claude", "w2:p1"),
            ("blocked", "w2:p1"),
            ("approval needed", "w2:p1"),
            ("cargo clippy", "w1:p2"),
            ("git/herdr", "w2:p1"),
            ("idle", "w1:p1"),
        ] {
            let filtered = build_panes_view_model(&attempts, &panes, &pane_meta, query);
            let matched: Vec<&str> = filtered
                .groups
                .iter()
                .flat_map(|g| g.items.iter().map(|i| i.pane.pane_id.as_str()))
                .collect();
            assert_eq!(matched, vec![expected_pane], "filter query={query}");
        }
    }

    #[test]
    fn filters_terminal_attempts_from_panes_and_active_counts_with_legacy_compat() {
        let attempts = parse_attempts_json(&serde_json::json!({
            "attempts": [
                {
                    "attempt": "att-active",
                    "repository": "onixresearch/kiln",
                    "phase": "executing",
                    "state": "active",
                    "fence": 20,
                    "session": {
                        "machine": "aspen3",
                        "agent_name": "kiln-live",
                        "kind": "codex",
                        "workspace": { "pane": "t2p" }
                    }
                },
                {
                    "attempt": "att-dead-terminal",
                    "repository": "onixresearch/kiln",
                    "phase": "blocked",
                    "state": "terminal",
                    "fence": 21,
                    "session": {
                        "machine": "aspen3",
                        "agent_name": "kiln-zombie",
                        "kind": "claude"
                    }
                },
                {
                    "attempt": "att-dead-upper",
                    "repository": "onixresearch/kiln",
                    "phase": "failed",
                    "state": "TERMINAL",
                    "fence": 22,
                    "session": {
                        "machine": "aspen3",
                        "agent_name": "kiln-zombie-2",
                        "kind": "omp",
                        "workspace": { "pane": "t2p" }
                    }
                },
                {
                    "attempt": "att-legacy-missing-state",
                    "repository": "onixresearch/herdr",
                    "phase": "running",
                    "fence": 23,
                    "session": {
                        "machine": "aspen4",
                        "agent_name": "kiln-legacy",
                        "kind": "codex"
                    }
                }
            ]
        }));

        assert_eq!(attempts.len(), 4);
        assert_eq!(active_attempt_count(&attempts), 2);
        assert!(is_attempt_active(
            attempts.first().unwrap_or_else(|| unreachable!())
        ));
        assert!(!is_attempt_active(
            attempts.get(1).unwrap_or_else(|| unreachable!())
        ));
        assert!(!is_attempt_active(
            attempts.get(2).unwrap_or_else(|| unreachable!())
        ));
        assert!(is_attempt_active(
            attempts.get(3).unwrap_or_else(|| unreachable!())
        ));

        let panes = vec![PaneRow {
            machine: "aspen3".to_owned(),
            pane_id: "t2p".to_owned(),
            title: "kiln".to_owned(),
            command: "codex".to_owned(),
            ..PaneRow::default()
        }];
        let empty_meta = BTreeMap::new();
        let model = build_panes_view_model(&attempts, &panes, &empty_meta, "");
        assert_eq!(model.groups.len(), 1);
        assert_eq!(
            model
                .groups
                .first()
                .and_then(|g| g.items.first())
                .and_then(|i| i.attempt)
                .map(|a| a.attempt_id.as_str()),
            Some("att-active")
        );
        // Only the legacy missing-state attempt remains unlinked; terminal attempts are completely excluded.
        let unlinked_ids: Vec<&str> = model
            .unlinked_attempts
            .iter()
            .map(|a| a.attempt_id.as_str())
            .collect();
        assert_eq!(unlinked_ids, vec!["att-legacy-missing-state"]);
    }

    #[test]
    fn deduplicates_pane_subtitle_and_omits_focused_text() {
        let dup_home = HerdrPaneMeta {
            machine: "aspen3".to_owned(),
            pane_id: "t2p".to_owned(),
            terminal_title_stripped: Some("~".to_owned()),
            cwd: Some("/home/brittonr".to_owned()),
            focused: true,
            ..HerdrPaneMeta::default()
        };
        assert_eq!(format_herdr_pane_subtitle(Some(&dup_home), "", ""), "~");

        let dup_raw_path = HerdrPaneMeta {
            machine: "aspen3".to_owned(),
            pane_id: "t3p".to_owned(),
            pane_label: Some("/home/brittonr".to_owned()),
            foreground_cwd: Some("/home/brittonr".to_owned()),
            focused: true,
            ..HerdrPaneMeta::default()
        };
        assert_eq!(
            format_herdr_pane_subtitle(Some(&dup_raw_path), "", ""),
            "/home/brittonr"
        );

        let distinct = HerdrPaneMeta {
            machine: "aspen3".to_owned(),
            pane_id: "t4p".to_owned(),
            terminal_title_stripped: Some("cargo test".to_owned()),
            agent: Some("codex".to_owned()),
            cwd: Some("/home/brittonr/git/kiln".to_owned()),
            focused: true,
            ..HerdrPaneMeta::default()
        };
        let sub = format_herdr_pane_subtitle(Some(&distinct), "", "");
        assert_eq!(sub, "cargo test  ·  codex  ·  ~/git/kiln");
        assert!(!sub.contains("FOCUSED"));
    }

    #[test]
    fn classifies_attempt_phase_tones_and_validates_hc_pane_ids() {
        for phase in ["blocked", "FAILED", "Error", " blocked "] {
            assert_eq!(classify_attempt_phase_tone(phase), SignalTone::Danger);
        }
        for phase in ["working", "RUNNING", "executing"] {
            assert_eq!(classify_attempt_phase_tone(phase), SignalTone::Warning);
        }
        for phase in ["done", "Completed", "SUCCEEDED"] {
            assert_eq!(classify_attempt_phase_tone(phase), SignalTone::Success);
        }
        for phase in ["starting", "claimed", "unknown", ""] {
            assert_eq!(classify_attempt_phase_tone(phase), SignalTone::Info);
        }

        // Positive hc terminal IDs and legacy Herdr w1:p1 IDs.
        assert_eq!(
            build_pane_capture_subpath("britton-desktop", "t2p", 40),
            Ok("/machines/britton-desktop/windows/t2p/capture?lines=40".to_owned())
        );
        assert_eq!(
            build_pane_capture_ansi_subpath("aspen3", "t2p", DEFAULT_ANSI_CAPTURE_LINES),
            Ok(
                "/machines/aspen3/windows/t2p/capture?lines=500&format=ansi&source=visible"
                    .to_owned()
            )
        );
        assert_eq!(
            build_pane_capture_ansi_subpath("aspen3", "w1:p1", 120),
            Ok(
                "/machines/aspen3/windows/w1:p1/capture?lines=120&format=ansi&source=visible"
                    .to_owned()
            )
        );

        // Negative pane/machine IDs fail closed.
        for bad in [
            "",
            "   ",
            "../etc",
            "a/b",
            "t2p?foo=1",
            "t2p#frag",
            "bad\nid",
        ] {
            assert!(build_pane_capture_subpath("aspen3", bad, 40).is_err());
            assert!(build_pane_capture_ansi_subpath("aspen3", bad, 40).is_err());
            assert!(build_pane_capture_ansi_subpath(bad, "t2p", 40).is_err());
        }
    }

    #[test]
    fn parses_merge_train_status_json_positive_and_negative_cases() {
        // Exact wire payload with nested QueuedEntryView, active batch, bisect, and metrics.
        let wire = serde_json::json!({
            "schema_version": 1,
            "repository": "onixresearch/kiln",
            "target_branch": "dev",
            "target_base_sha": "deadbeef12345678",
            "paused": false,
            "paused_by": null,
            "paused_reason": null,
            "paused_at_ms": null,
            "active_batch": {
                "batch_id": "batch-7",
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "base_sha": "deadbeef12345678",
                "entries": [
                    {
                        "pr_number": 101,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "1111aaaa2222bbbb",
                        "change_id": "chg-101",
                        "author": "brittonr",
                        "reviewed": true,
                        "last_green_ms": 1000,
                        "enqueued_at_ms": 1001
                    }
                ],
                "planned_at_ms": 1002,
                "is_bisect_probe": false,
                "conflict_iterations": 0
            },
            "bisect": {
                "root_batch_id": "batch-6",
                "base_sha": "deadbeef12345678",
                "phase": { "kind": "probing_left", "left": [], "right": [] },
                "deferred": []
            },
            "queue": [
                {
                    "position": 1,
                    "entry": {
                        "pr_number": 102,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "abcdef0123456789",
                        "change_id": "chg-102",
                        "author": "brittonr",
                        "reviewed": true,
                        "last_green_ms": 2000,
                        "enqueued_at_ms": 2001
                    }
                },
                {
                    "position": 2,
                    "pr_number": 103,
                    "head_sha": "fedcba9876543210",
                    "author": "alice",
                    "status": "testing"
                }
            ],
            "metrics": {
                "enqueued_total": 5,
                "landed_total": 2,
                "auto_dequeued_sync_total": 1,
                "mechanical_autofix_total": 3,
                "logic_kickback_total": 1,
                "batch_ci_runs_total": 4,
                "bisect_ejected_total": 1,
                "interacting_pair_ejected_total": 0,
                "target_drift_invalidations_total": 0,
                "total_wait_ms": 9000,
                "conflict_iterations_total": 2
            }
        });

        let parsed = parse_merge_train_status_json(&wire).unwrap_or_else(|| unreachable!());
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.repository.as_deref(), Some("onixresearch/kiln"));
        assert_eq!(parsed.target_branch, "dev");
        assert_eq!(parsed.target_base_sha.as_deref(), Some("deadbeef12345678"));
        assert!(!parsed.paused);
        assert_eq!(parsed.active_batch_id.as_deref(), Some("batch-7"));
        assert_eq!(parsed.active_batch_prs, vec![101]);
        assert!(!parsed.active_batch_is_bisect);
        assert_eq!(parsed.bisect_phase.as_deref(), Some("probing_left"));
        assert_eq!(parsed.bisect_root_batch_id.as_deref(), Some("batch-6"));
        assert_eq!(parsed.queue.len(), 2);
        assert_eq!(parsed.metrics.enqueued_total, 5);
        assert_eq!(parsed.metrics.landed_total, 2);
        assert_eq!(parsed.metrics.mechanical_autofix_total, 3);
        assert_eq!(parsed.metrics.bisect_ejected_total, 1);
        assert_eq!(parsed.metrics.logic_kickback_total, 1);

        let first = parsed.queue.first().unwrap_or_else(|| unreachable!());
        assert_eq!(first.position, 1);
        assert_eq!(first.pr_number, 102);
        assert_eq!(first.head_sha, "abcdef0123456789");
        assert_eq!(first.status, "queued");
        assert!(merge_train_entry_matches_filter(first, "#102"));
        assert!(merge_train_entry_matches_filter(first, "abcdef01"));
        assert!(merge_train_entry_matches_filter(first, "brittonr"));
        assert!(!merge_train_entry_matches_filter(first, "alice"));

        let second = parsed.queue.get(1).unwrap_or_else(|| unreachable!());
        assert_eq!(second.position, 2);
        assert_eq!(second.pr_number, 103);
        assert_eq!(second.status, "testing");
        assert_eq!(
            classify_merge_train_status_tone(&second.status),
            SignalTone::Info
        );
        assert_eq!(
            classify_merge_train_status_tone("landed"),
            SignalTone::Success
        );
        assert_eq!(
            classify_merge_train_status_tone("bisecting"),
            SignalTone::Warning
        );
        assert_eq!(
            classify_merge_train_status_tone("ejected"),
            SignalTone::Danger
        );
        assert_eq!(
            classify_merge_train_status_tone("queued"),
            SignalTone::Queued
        );

        // Mutation summaries.
        let auth = test_peer_admin_auth();
        assert!(
            PendingMutation::MergeTrainPause {
                witness: prove_merge_train_pause(&auth, "alice", false)
                    .unwrap_or_else(|_| unreachable!()),
                reason: Some("deploy window".to_owned()),
            }
            .summary()
            .contains("PAUSE")
        );
        assert!(
            PendingMutation::MergeTrainResume {
                witness: prove_merge_train_resume(&auth, "alice", true)
                    .unwrap_or_else(|_| unreachable!()),
            }
            .summary()
            .contains("RESUME")
        );
        assert!(
            PendingMutation::MergeTrainDequeue {
                witness: prove_merge_train_dequeue(&auth, "alice", 102)
                    .unwrap_or_else(|_| unreachable!()),
                reason: "flaky test".to_owned(),
                cancels_in_flight: false,
                active_batch_id: None,
            }
            .summary()
            .contains("PR #102")
        );
        let unwind_summary = PendingMutation::MergeTrainDequeue {
            witness: prove_merge_train_dequeue(&auth, "alice", 101)
                .unwrap_or_else(|_| unreachable!()),
            reason: "bad migration".to_owned(),
            cancels_in_flight: true,
            active_batch_id: Some("mtb-9f12c0".to_owned()),
        }
        .summary();
        assert!(unwind_summary.contains("CANCELS active batch"));
        assert!(unwind_summary.contains("PR #101"));
        assert!(
            PendingMutation::MergeTrainFlush {
                witness: prove_merge_train_flush(&auth, false, false, false, 2, true)
                    .unwrap_or_else(|_| unreachable!()),
                actor: Some("alice".to_owned()),
            }
            .summary()
            .contains("FLUSH")
        );
        assert!(
            PendingMutation::MergeTrainReorder {
                witness: prove_merge_train_reorder(&auth, "alice", 102, Some(2), 1, 3)
                    .unwrap_or_else(|_| unreachable!()),
            }
            .summary()
            .contains("position #1")
        );

        // Negative cases fail closed.
        assert_eq!(parse_merge_train_status_json(&serde_json::json!({})), None);
        assert_eq!(
            parse_merge_train_status_json(&serde_json::json!({
                "target_branch": "",
                "paused": false
            })),
            None
        );
        assert_eq!(
            parse_merge_train_status_json(&serde_json::json!({
                "target_branch": "dev",
                "paused": "nope"
            })),
            None
        );
        assert_eq!(
            parse_merge_train_status_json(&serde_json::json!({
                "target_branch": "dev",
                "paused": false,
                "queue": "not-an-array"
            })),
            None
        );
        assert_eq!(
            parse_merge_train_status_json(&serde_json::json!({
                "target_branch": "dev",
                "paused": false,
                "metrics": "not-an-object"
            })),
            None
        );
    }

    #[test]
    fn parses_extended_work_meta_filters_repos_sorts_and_validates_admit_form() {
        let work_json = serde_json::json!({
            "ready_unclaimed": 2,
            "total_ranked": 3,
            "total_blocked": 1,
            "ranked": [
                {
                    "identity": "abcd1234abcd1234",
                    "priority": 40,
                    "repository": "onixresearch/kiln",
                    "title": "low-fleet",
                    "interactive": true,
                    "exhausted": false,
                    "attempt_count": 0,
                    "budget_attempts": 3,
                    "revision": 7,
                    "requested_outcome": "Fix the widget layout",
                    "permitted_paths": ["src/main.rs"],
                    "sources": [{ "kind": "cairn_task", "native_id": "greet-by-name/task-1" }]
                },
                {
                    "identity": "efgh5678efgh5678",
                    "priority": 90,
                    "repository": "onixresearch/aspen",
                    "title": "high-exh",
                    "interactive": true,
                    "exhausted": true,
                    "attempt_count": 2,
                    "budget_attempts": 2,
                    "sources": [{ "kind": "github_issue", "native_id": "onixresearch/aspen#12" }]
                },
                {
                    "identity": "ijkl9012ijkl9012",
                    "priority": 70,
                    "repository": "onixresearch/kiln",
                    "title": "mid-lattice",
                    "interactive": false,
                    "exhausted": false,
                    "attempt_count": 0
                }
            ],
            "blocked": [
                {
                    "identity": "mnop3456mnop3456",
                    "repository": "onixresearch/lattice",
                    "title": "blk-item",
                    "reasons": ["waiting on upstream"]
                }
            ]
        });

        let work_rows = parse_work_json(&work_json);
        let (meta_map, _) = parse_work_meta_and_summary(&work_json);
        let low_meta = meta_map
            .get(&work_meta_key("onixresearch/kiln", "low-fleet"))
            .unwrap_or_else(|| unreachable!());
        assert_eq!(low_meta.work_id, "abcd1234abcd1234");
        assert_eq!(low_meta.revision, Some(7));
        assert_eq!(
            low_meta.requested_outcome.as_deref(),
            Some("Fix the widget layout")
        );
        assert_eq!(
            low_meta.sources,
            vec!["cairn_task: greet-by-name/task-1".to_owned()]
        );

        let repo_summary = summarize_work_repos(&work_rows);
        assert_eq!(
            repo_summary,
            vec![
                ("onixresearch/kiln".to_owned(), 2),
                ("onixresearch/aspen".to_owned(), 1),
                ("onixresearch/lattice".to_owned(), 1),
            ]
        );

        // Priority sort puts P90 first.
        let by_prio = filter_and_sort_work(
            &work_rows,
            &meta_map,
            WorkStatusFilter::All,
            None,
            "",
            WorkSortMode::Priority,
        );
        assert_eq!(
            by_prio.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(),
            vec!["high-exh", "mid-lattice", "low-fleet", "blk-item"]
        );

        // State sort puts INT -> EXH -> BLK -> LAT.
        let by_state = filter_and_sort_work(
            &work_rows,
            &meta_map,
            WorkStatusFilter::All,
            None,
            "",
            WorkSortMode::State,
        );
        assert_eq!(
            by_state
                .iter()
                .map(|w| w.title.as_str())
                .collect::<Vec<_>>(),
            vec!["low-fleet", "high-exh", "blk-item", "mid-lattice"]
        );

        // Repo sort orders alphabetically by repo, then descending priority.
        let by_repo = filter_and_sort_work(
            &work_rows,
            &meta_map,
            WorkStatusFilter::All,
            None,
            "",
            WorkSortMode::Repository,
        );
        assert_eq!(
            by_repo.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(),
            vec!["high-exh", "mid-lattice", "low-fleet", "blk-item"]
        );

        // Status filter & repo chip filter combine cleanly.
        let exh_only = filter_and_sort_work(
            &work_rows,
            &meta_map,
            WorkStatusFilter::Exhausted,
            None,
            "",
            WorkSortMode::Priority,
        );
        assert_eq!(exh_only.len(), 1);
        assert_eq!(exh_only.first().map(|w| w.title.as_str()), Some("high-exh"));

        let kiln_lat = filter_and_sort_work(
            &work_rows,
            &meta_map,
            WorkStatusFilter::Lattice,
            Some("onixresearch/kiln"),
            "",
            WorkSortMode::Priority,
        );
        assert_eq!(kiln_lat.len(), 1);
        assert_eq!(
            kiln_lat.first().map(|w| w.title.as_str()),
            Some("mid-lattice")
        );

        // WorkAdmitForm positive + negative validation.
        let auth = test_peer_admin_auth();
        let projects = vec![test_kiln_project()];
        let valid_form = WorkAdmitForm {
            repository: "onixresearch/kiln".to_owned(),
            title: "new-task".to_owned(),
            requested_outcome: "Implement feature X".to_owned(),
            permitted_paths: "crates/kiln-fleet/src, src/main.rs".to_owned(),
            priority: "85".to_owned(),
            interactive: true,
            budget_attempts: "3".to_owned(),
        };
        let admitted = validate_work_admit_form(&auth, &projects, &valid_form)
            .unwrap_or_else(|_| unreachable!());
        assert!(matches!(
            admitted,
            PendingMutation::AdmitWork {
                ref witness,
                ref permitted_paths,
                interactive: true,
                ..
            } if witness.as_inner().repository.as_str() == "onixresearch/kiln"
                && witness.as_inner().title == "new-task"
                && witness.as_inner().priority.get() == 85
                && witness.as_inner().budget_attempts.get() == 3
                && permitted_paths == &vec!["crates/kiln-fleet/src".to_owned(), "src/main.rs".to_owned()]
        ));

        let bad_repo = WorkAdmitForm {
            repository: "noslash".to_owned(),
            ..valid_form.clone()
        };
        assert!(validate_work_admit_form(&auth, &projects, &bad_repo).is_err());

        let bad_prio = WorkAdmitForm {
            priority: "256".to_owned(),
            ..valid_form.clone()
        };
        assert!(validate_work_admit_form(&auth, &projects, &bad_prio).is_err());

        let bad_budget = WorkAdmitForm {
            budget_attempts: "0".to_owned(),
            ..valid_form
        };
        assert!(validate_work_admit_form(&auth, &projects, &bad_budget).is_err());
    }

    #[test]
    fn builds_work_and_window_mutation_payloads_and_resolves_hc_addresses() {
        let valid_work_id = "0123456789abcdef".repeat(4);

        // Positive payload builders.
        let admit = build_admit_work_payload(
            "onixresearch/kiln",
            "fix-bug",
            "Resolve crash",
            90,
            &["src/".to_owned()],
            true,
            4,
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(admit.get("priority"), Some(&serde_json::json!(90)));
        assert_eq!(admit.get("interactive"), Some(&serde_json::json!(true)));

        let (prio_path, prio_body) =
            build_reprioritize_work_request(&valid_work_id, 90).unwrap_or_else(|_| unreachable!());
        assert_eq!(prio_path, format!("/work/{valid_work_id}/priority"));
        assert_eq!(prio_body, serde_json::json!({ "priority": 90 }));

        let (reset_path, reset_body) =
            build_reset_work_budget_request(&valid_work_id, 2).unwrap_or_else(|_| unreachable!());
        assert_eq!(reset_path, format!("/work/{valid_work_id}/reset-budget"));
        assert_eq!(reset_body, serde_json::json!({ "add_attempts": 2 }));

        let (promote_path, promote_body) = build_promote_work_fleet_request(&valid_work_id, true)
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(promote_path, format!("/work/{valid_work_id}/promote-fleet"));
        assert_eq!(promote_body, serde_json::json!({ "interactive": true }));

        let (cancel_path, cancel_body) = build_cancel_work_request(&valid_work_id, "superseded")
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(cancel_path, format!("/work/{valid_work_id}/cancel"));
        assert_eq!(cancel_body, serde_json::json!({ "reason": "superseded" }));

        let (send_path, send_body) = build_window_send_request("britton-desktop", "w1:p1", "ls\n")
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(send_path, "/machines/britton-desktop/windows/w1:p1/send");
        assert_eq!(send_body, serde_json::json!({ "text": "ls\n" }));

        let (keys_path, keys_body) =
            build_window_keys_request("aspen3", "t2p", &["Escape".to_owned()])
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(keys_path, "/machines/aspen3/windows/t2p/keys");
        assert_eq!(keys_body, serde_json::json!({ "keys": ["Escape"] }));

        let (int_path, int_body) =
            build_window_interrupt_request("aspen3", "t2p").unwrap_or_else(|_| unreachable!());
        assert_eq!(int_path, "/machines/aspen3/windows/t2p/interrupt");
        assert_eq!(int_body, serde_json::json!({}));

        // PendingMutation summaries for all new work & window mutations.
        let auth = test_peer_admin_auth();
        assert!(
            PendingMutation::AdmitWork {
                witness: prove_work_admit(&auth, "onixresearch/kiln", true, "fix-bug", 90, 3)
                    .unwrap_or_else(|_| unreachable!()),
                requested_outcome: "Resolve crash".to_owned(),
                permitted_paths: vec![],
                interactive: true,
            }
            .summary()
            .contains("ADMIT WORK")
        );
        assert!(
            PendingMutation::ReprioritizeWork {
                witness: prove_work_reprioritize(
                    &auth,
                    &valid_work_id,
                    "onixresearch/kiln",
                    50,
                    90,
                )
                .unwrap_or_else(|_| unreachable!()),
                title: "t".to_owned(),
                expected_rv: None,
            }
            .summary()
            .contains("P90")
        );
        assert!(
            PendingMutation::ResetWorkBudget {
                witness: prove_work_budget_reset(&auth, &valid_work_id, "onixresearch/kiln", 3, 3)
                    .unwrap_or_else(|_| unreachable!()),
                title: "t".to_owned(),
                add_attempts: 2,
            }
            .summary()
            .contains("+2")
        );
        assert!(
            PendingMutation::PromoteWorkFleet {
                witness: prove_work_promote_fleet(&auth, &valid_work_id, "onixresearch/kiln")
                    .unwrap_or_else(|_| unreachable!()),
                title: "t".to_owned(),
                interactive: true,
            }
            .summary()
            .contains("PROMOTE")
        );
        assert!(
            PendingMutation::CancelWork {
                witness: prove_work_cancel(&auth, &valid_work_id, "onixresearch/kiln")
                    .unwrap_or_else(|_| unreachable!()),
                title: "t".to_owned(),
                reason: "done".to_owned(),
            }
            .summary()
            .contains("CANCEL")
        );
        assert!(
            PendingMutation::SendWindowText {
                witness: prove_pane_window_input(
                    &auth,
                    "aspen3",
                    "t2p",
                    None,
                    1_000,
                    PaneInputKind::SendText,
                    Some("ls"),
                )
                .unwrap_or_else(|_| unreachable!()),
            }
            .summary()
            .contains("SEND TEXT")
        );
        assert!(
            PendingMutation::SendWindowKeys {
                witness: prove_pane_window_input(
                    &auth,
                    "aspen3",
                    "t2p",
                    None,
                    1_000,
                    PaneInputKind::SendKeys,
                    Some("Escape"),
                )
                .unwrap_or_else(|_| unreachable!()),
                keys: vec!["Escape".to_owned()],
            }
            .summary()
            .contains("SEND KEYS")
        );
        assert!(
            PendingMutation::InterruptWindow {
                witness: prove_pane_window_input(
                    &auth,
                    "aspen3",
                    "t2p",
                    None,
                    1_000,
                    PaneInputKind::Interrupt,
                    None,
                )
                .unwrap_or_else(|_| unreachable!()),
            }
            .summary()
            .contains("INTERRUPT")
        );

        // Negative cases fail closed.
        assert!(build_reprioritize_work_request("../bad", 50).is_err());
        assert!(build_reprioritize_work_request("work-123", 50).is_err());
        assert!(build_reprioritize_work_request(&valid_work_id, 0).is_err());
        assert!(build_reprioritize_work_request(&valid_work_id, 256).is_err());
        assert!(build_reset_work_budget_request(&valid_work_id, 0).is_err());
        assert!(build_reset_work_budget_request(&valid_work_id, 11).is_err());
        assert!(build_cancel_work_request(&valid_work_id, "   ").is_err());
        assert!(build_window_send_request("bad host", "w1:p1", "hi").is_err());
        assert!(build_window_send_request("host", "pane-1", "hi").is_err());
        assert!(build_window_send_request("host", "w1:p1", "   ").is_err());
        assert!(build_window_keys_request("host", "t2p", &[]).is_err());

        // hc target address resolution.
        assert_eq!(
            resolve_hc_target_address(
                "aspen3",
                Some("britton-desktop"),
                "pane-9",
                Some("hc://aspen3/term-1")
            ),
            "hc://aspen3/term-1"
        );
        assert_eq!(
            resolve_hc_target_address("britton-desktop", Some("britton-desktop"), "pane-1", None),
            "pane-1"
        );
        assert_eq!(
            resolve_hc_target_address("aspen3", Some("britton-desktop"), "pane-2", None),
            "aspen3/pane-2"
        );
        assert_eq!(
            resolve_hc_target_address("aspen3", None, "pane-2", Some("  ")),
            "aspen3/pane-2"
        );
    }

    #[test]
    fn parses_projects_and_cairn_changes_detail_validation_positive_and_negative() {
        let proj_val = serde_json::json!({
            "projects": [
                {
                    "repository": "onixresearch/kiln",
                    "project": "kiln",
                    "checkout": "/home/brittonr/git/OnixResearch/kiln",
                    "mode": "dispatchable",
                    "source": "static",
                    "enabled": true,
                    "cairn_detected": true,
                    "added_at_ms": 1700
                },
                {
                    "repository": "onixresearch/noble-lang",
                    "checkout": null
                },
                {
                    "repository": "",
                    "project": "bad"
                },
                "malformed-entry"
            ]
        });
        let projects = parse_projects_json(&proj_val);
        assert_eq!(projects.len(), 2);
        let first = projects.first().unwrap_or_else(|| unreachable!());
        assert_eq!(first.repository, "onixresearch/kiln");
        assert_eq!(first.mode, "dispatchable");
        assert!(first.cairn_detected);
        let second = projects.get(1).unwrap_or_else(|| unreachable!());
        assert_eq!(second.project, "noble-lang");
        assert_eq!(second.mode, "observed");
        assert_eq!(second.source, "dynamic");

        // Negative project payloads gracefully yield empty list.
        assert!(parse_projects_json(&serde_json::json!({})).is_empty());
        assert!(parse_projects_json(&Value::Null).is_empty());

        let changes_val = serde_json::json!({
            "changes": [
                {
                    "repository": "onixresearch/kiln",
                    "change_id": "add-cairn-ui",
                    "stage": "ready",
                    "archived": false,
                    "has_proposal": true,
                    "has_design": true,
                    "has_tasks": true,
                    "task_done": 3,
                    "task_total": 3,
                    "depends_on": ["base-api"],
                    "summary": "Full Cairn UI",
                    "updated_ms": 200
                },
                {
                    "repository": "onixresearch/kiln",
                    "change_id": "draft-design",
                    "stage": "design",
                    "archived": false,
                    "has_proposal": true,
                    "has_design": true,
                    "has_tasks": false,
                    "task_done": 0,
                    "task_total": 0,
                    "depends_on": [],
                    "summary": "Design phase",
                    "updated_ms": 150
                },
                {
                    "repository": "onixresearch/noble-lang",
                    "change_id": "old-change",
                    "stage": "archived",
                    "archived": true,
                    "updated_ms": 100
                },
                {
                    "repository": "onixresearch/kiln"
                }
            ]
        });
        let changes = parse_cairn_changes_json(&changes_val);
        assert_eq!(changes.len(), 3);
        let counts = summarize_cairn_stages(&changes);
        assert_eq!(counts.total, 3);
        assert_eq!(counts.total_active, 2);
        assert_eq!(counts.ready, 1);
        assert_eq!(counts.design, 1);
        assert_eq!(counts.archived, 1);

        assert_eq!(
            classify_cairn_stage_tone("ready", false),
            SignalTone::Success
        );
        assert_eq!(classify_cairn_stage_tone("tasks", false), SignalTone::Info);
        assert_eq!(
            classify_cairn_stage_tone("design", false),
            SignalTone::Warning
        );
        assert_eq!(classify_cairn_stage_tone("ready", true), SignalTone::Queued);

        let ready_only = filter_cairn_changes(
            &changes,
            CairnStageFilter::Ready,
            Some("onixresearch/kiln"),
            "cairn",
        );
        assert_eq!(ready_only.len(), 1);
        assert_eq!(
            ready_only.first().map(|c| c.change_id.as_str()),
            Some("add-cairn-ui")
        );

        let archived_only = filter_cairn_changes(&changes, CairnStageFilter::Archived, None, "");
        assert_eq!(archived_only.len(), 1);
        assert_eq!(
            archived_only.first().map(|c| c.change_id.as_str()),
            Some("old-change")
        );

        let detail_val = serde_json::json!({
            "repository": "onixresearch/kiln",
            "change_id": "add-cairn-ui",
            "stage": "tasks",
            "archived": false,
            "proposal": "# Proposal\nWhy",
            "design": "# Design\nHow",
            "tasks": "- [x] Core\n- [ ] UI",
            "task_items": [
                {"index": 0, "done": true, "text": "Core"},
                {"index": 1, "done": false, "text": "UI"}
            ],
            "depends_on": ["base-api"],
            "specs": ["cairn-ui"]
        });
        let detail = parse_cairn_detail_json(&detail_val).unwrap_or_else(|| unreachable!());
        assert_eq!(detail.task_items.len(), 2);
        assert_eq!(detail.depends_on, vec!["base-api".to_owned()]);
        assert_eq!(detail.specs, vec!["cairn-ui".to_owned()]);
        assert!(parse_cairn_detail_json(&serde_json::json!({"repository": "a/b"})).is_none());

        let validation_val = serde_json::json!({
            "repository": "onixresearch/kiln",
            "change_id": "add-cairn-ui",
            "passed": false,
            "stage": "tasks",
            "errors": ["Missing tasks checklist item"],
            "warnings": ["No design risks section"],
            "task_done": 1,
            "task_total": 2
        });
        let validation =
            parse_cairn_validation_json(&validation_val).unwrap_or_else(|| unreachable!());
        assert!(!validation.passed);
        assert_eq!(validation.errors.len(), 1);
        assert_eq!(validation.warnings.len(), 1);
        assert!(
            parse_cairn_validation_json(
                &serde_json::json!({"repository": "a/b", "change_id": "x"})
            )
            .is_none()
        );
    }

    #[test]
    fn validates_project_and_cairn_forms_and_builds_mutation_payloads() {
        let tab = CockpitTab::parse("cairn").unwrap_or_else(|_| unreachable!());
        assert_eq!(tab, CockpitTab::Cairn);
        let editor_tab = CockpitTab::parse("editor").unwrap_or_else(|_| unreachable!());
        assert_eq!(editor_tab, CockpitTab::Editor);
        assert_eq!(CockpitTab::Panes.next(), CockpitTab::Cairn);
        assert_eq!(CockpitTab::Cairn.next(), CockpitTab::Editor);
        assert_eq!(CockpitTab::Editor.next(), CockpitTab::Egglog);
        assert!(CockpitTab::parse("nonexistent").is_err());

        let auth = test_peer_admin_auth();
        let projects = vec![test_kiln_project()];
        let enroll_ok = validate_project_enroll_form(
            &auth,
            &ProjectEnrollForm {
                repository: "onixresearch/kiln".to_owned(),
                project: "kiln".to_owned(),
                checkout: "/home/brittonr/git/OnixResearch/kiln".to_owned(),
                dispatchable: true,
            },
            None,
        )
        .unwrap_or_else(|_| unreachable!());
        assert!(enroll_ok.summary().contains("ENROLL"));

        let enroll_payload = build_enroll_project_payload(
            "onixresearch/kiln",
            "kiln",
            Some("/home/brittonr/git/OnixResearch/kiln"),
            "dispatchable",
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(
            enroll_payload.get("mode").and_then(Value::as_str),
            Some("dispatchable")
        );
        assert_eq!(
            build_remove_project_payload("onixresearch/kiln", true)
                .unwrap_or_else(|_| unreachable!())
                .get("cancel_queued_work")
                .and_then(Value::as_bool),
            Some(true)
        );

        let create_ok = validate_cairn_create_form(
            &auth,
            &projects,
            &[],
            &CairnCreateForm {
                repository: "onixresearch/kiln".to_owned(),
                change_id: "add-cairn-ui".to_owned(),
                request: "Build full Cairn management tab".to_owned(),
                domain: "cockpit".to_owned(),
            },
        )
        .unwrap_or_else(|_| unreachable!());
        assert!(create_ok.summary().contains("CREATE Cairn"));

        assert_eq!(
            build_cairn_detail_subpath("onixresearch/kiln", "add-cairn-ui", false)
                .unwrap_or_else(|_| unreachable!()),
            "/cairn/detail?repository=onixresearch%2Fkiln&change=add-cairn-ui&archived=false"
        );
        assert_eq!(
            build_cairn_artifact_payload(
                "onixresearch/kiln",
                "add-cairn-ui",
                "proposal",
                "# Proposal"
            )
            .unwrap_or_else(|_| unreachable!())
            .get("artifact")
            .and_then(Value::as_str),
            Some("proposal")
        );
        assert_eq!(
            build_cairn_validate_payload("onixresearch/kiln", "add-cairn-ui")
                .unwrap_or_else(|_| unreachable!())
                .get("change_id")
                .and_then(Value::as_str),
            Some("add-cairn-ui")
        );
        assert_eq!(
            build_cairn_depend_payload("onixresearch/kiln", "add-cairn-ui", "base-api", "add")
                .unwrap_or_else(|_| unreachable!())
                .get("action")
                .and_then(Value::as_str),
            Some("add")
        );
        assert_eq!(
            build_cairn_promote_payload(
                "onixresearch/kiln",
                "add-cairn-ui",
                90,
                true,
                &["src/main.rs".to_owned()],
                3
            )
            .unwrap_or_else(|_| unreachable!())
            .get("priority")
            .and_then(Value::as_u64),
            Some(90)
        );
        assert_eq!(
            build_cairn_archive_payload("onixresearch/kiln", "add-cairn-ui", Some("shipped"))
                .unwrap_or_else(|_| unreachable!())
                .get("reason")
                .and_then(Value::as_str),
            Some("shipped")
        );

        // Negative validation cases fail closed.
        assert!(
            validate_project_enroll_form(
                &auth,
                &ProjectEnrollForm {
                    repository: "invalid-no-slash".to_owned(),
                    project: "kiln".to_owned(),
                    checkout: String::new(),
                    dispatchable: false,
                },
                None,
            )
            .is_err()
        );
        assert!(
            build_enroll_project_payload("a/b", "slug", Some("relative/path"), "observed").is_err()
        );
        assert!(
            build_enroll_project_payload("a/b", "slug", Some("/tmp/../etc"), "observed").is_err()
        );
        assert!(build_enroll_project_payload("a/b", "slug", None, "invalid").is_err());
        assert!(
            validate_cairn_create_form(
                &auth,
                &projects,
                &[],
                &CairnCreateForm {
                    repository: "onixresearch/kiln".to_owned(),
                    change_id: "Bad_CamelCase".to_owned(),
                    request: "desc".to_owned(),
                    domain: String::new(),
                },
            )
            .is_err()
        );
        assert!(
            validate_cairn_create_form(
                &auth,
                &projects,
                &[],
                &CairnCreateForm {
                    repository: "onixresearch/kiln".to_owned(),
                    change_id: "good-id".to_owned(),
                    request: "   ".to_owned(),
                    domain: String::new(),
                },
            )
            .is_err()
        );
        assert!(build_cairn_artifact_payload("a/b", "good-id", "spec", "# x").is_err());
        assert!(build_cairn_artifact_payload("a/b", "good-id", "proposal", "   ").is_err());
        assert!(build_cairn_depend_payload("a/b", "same-id", "same-id", "add").is_err());
        assert!(build_cairn_depend_payload("a/b", "same-id", "other-id", "replace").is_err());
        assert!(build_cairn_promote_payload("a/b", "good-id", 0, true, &[], 3).is_err());
        assert!(build_cairn_promote_payload("a/b", "good-id", 80, true, &[], 0).is_err());
    }

    #[test]
    fn shared_wire_types_requests_serialize_and_roundtrip_all_18_dtos() {
        fn roundtrip<T>(dto: &T) -> T
        where
            T: Serialize + for<'de> Deserialize<'de>,
        {
            let json = serde_json::to_string(dto).unwrap_or_else(|_| unreachable!());
            serde_json::from_str::<T>(&json).unwrap_or_else(|_| unreachable!())
        }

        let work_id = "0123456789abcdef".repeat(4);

        // 1. WorkAdmitRequest (also verifies RepoSlug lowercase canonicalization)
        let admit: WorkAdmitRequest = build_admit_work_request(
            "OnixResearch/Kiln",
            "Ship typed DTOs",
            "Compile-time parity",
            85,
            &["src/core.rs".to_owned()],
            true,
            4,
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(admit.repository.as_str(), "onixresearch/kiln");
        assert_eq!(admit.priority.get(), 85);
        assert_eq!(admit.budget_attempts.get(), 4);
        assert_eq!(roundtrip(&admit), admit);

        // 2. WorkPriorityRequest
        let (prio_path, prio_req): (String, WorkPriorityRequest) =
            build_reprioritize_work_typed(&work_id, 120).unwrap_or_else(|_| unreachable!());
        assert_eq!(prio_path, format!("/work/{work_id}/priority"));
        assert_eq!(roundtrip(&prio_req), prio_req);

        // 3. WorkResetBudgetRequest
        let (budget_path, budget_req): (String, WorkResetBudgetRequest) =
            build_reset_work_budget_typed(&work_id, 10).unwrap_or_else(|_| unreachable!());
        assert_eq!(budget_path, format!("/work/{work_id}/reset-budget"));
        assert_eq!(roundtrip(&budget_req), budget_req);

        // 4. WorkPromoteFleetRequest
        let (promote_path, promote_req): (String, WorkPromoteFleetRequest) =
            build_promote_work_fleet_typed(&work_id, false).unwrap_or_else(|_| unreachable!());
        assert_eq!(promote_path, format!("/work/{work_id}/promote-fleet"));
        assert_eq!(roundtrip(&promote_req), promote_req);

        // 5. WorkCancelRequest
        let (cancel_path, cancel_req): (String, WorkCancelRequest) =
            build_cancel_work_typed(&work_id, "obsolete").unwrap_or_else(|_| unreachable!());
        assert_eq!(cancel_path, format!("/work/{work_id}/cancel"));
        assert_eq!(roundtrip(&cancel_req), cancel_req);

        // 6. ProjectEnrollRequest
        let enroll_req: ProjectEnrollRequest = build_enroll_project_request(
            "OnixResearch/Kiln",
            "kiln",
            Some("/home/brittonr/git/OnixResearch/kiln"),
            "dispatchable",
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(enroll_req.repository.as_str(), "onixresearch/kiln");
        assert_eq!(enroll_req.mode, ProjectMode::Dispatchable);
        assert_eq!(roundtrip(&enroll_req), enroll_req);

        // 7. ProjectRemoveRequest
        let remove_req: ProjectRemoveRequest =
            build_remove_project_request("OnixResearch/Kiln", true)
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(remove_req.repository.as_str(), "onixresearch/kiln");
        assert_eq!(roundtrip(&remove_req), remove_req);

        // 8. CairnCreateRequest
        let cairn_create: CairnCreateRequest = build_cairn_create_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            "Share wire types",
            Some("fleet"),
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(roundtrip(&cairn_create), cairn_create);

        // 9. CairnArtifactRequest
        let cairn_artifact: CairnArtifactRequest = build_cairn_artifact_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            "design",
            "# Design\nShared crate",
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(cairn_artifact.artifact, CairnArtifactKind::Design);
        assert_eq!(roundtrip(&cairn_artifact), cairn_artifact);

        // 10. CairnValidateRequest
        let cairn_validate: CairnValidateRequest =
            build_cairn_validate_request("onixresearch/kiln", "typed-wire-dtos")
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(roundtrip(&cairn_validate), cairn_validate);

        // 11. CairnDependRequest
        let cairn_depend: CairnDependRequest = build_cairn_depend_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            "wire-routes",
            "add",
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(cairn_depend.action, CairnDependAction::Add);
        assert_eq!(roundtrip(&cairn_depend), cairn_depend);

        // 12. CairnPromoteRequest
        let cairn_promote: CairnPromoteRequest = build_cairn_promote_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            255,
            true,
            &["src/client.rs".to_owned()],
            1,
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(cairn_promote.priority.get(), 255);
        assert_eq!(cairn_promote.budget_attempts.get(), 1);
        assert_eq!(roundtrip(&cairn_promote), cairn_promote);

        // 13. CairnArchiveRequest
        let cairn_archive: CairnArchiveRequest =
            build_cairn_archive_request("onixresearch/kiln", "typed-wire-dtos", Some("landed"))
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(roundtrip(&cairn_archive), cairn_archive);

        // 14. MergeTrainPauseRequest
        let mt_pause: MergeTrainPauseRequest =
            build_merge_train_pause_request(Some("brittonr"), Some("maintenance"));
        assert_eq!(roundtrip(&mt_pause), mt_pause);

        // 15. MergeTrainResumeRequest
        let mt_resume: MergeTrainResumeRequest = build_merge_train_resume_request(Some("brittonr"));
        assert_eq!(roundtrip(&mt_resume), mt_resume);

        // 16. MergeTrainDequeueRequest
        let mt_dequeue: MergeTrainDequeueRequest =
            build_merge_train_dequeue_request(42, None, Some("operator dequeue"));
        assert_eq!(roundtrip(&mt_dequeue), mt_dequeue);

        // 17. WindowSendTextRequest
        let (send_path, send_req): (String, WindowSendTextRequest) =
            build_window_send_typed("britton-desktop", "t2p", "cargo test\n")
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(send_path, "/machines/britton-desktop/windows/t2p/send");
        assert_eq!(roundtrip(&send_req), send_req);

        // 18. WindowSendKeysRequest
        let (keys_path, keys_req): (String, WindowSendKeysRequest) =
            build_window_keys_typed("aspen3", "ws_1:p2", &["ctrl+c".to_owned()])
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(keys_path, "/machines/aspen3/windows/ws_1:p2/keys");
        assert_eq!(roundtrip(&keys_req), keys_req);
    }

    #[test]
    fn shared_bounded_newtypes_reject_out_of_range_and_malformed_inputs() {
        let work_id = "0123456789abcdef".repeat(4);

        // Out-of-range WorkPriority (0, 256)
        assert!(build_admit_work_request("a/b", "t", "o", 0, &[], true, 2).is_err());
        assert!(build_admit_work_request("a/b", "t", "o", 256, &[], true, 2).is_err());
        assert!(build_reprioritize_work_typed(&work_id, 0).is_err());
        assert!(build_reprioritize_work_typed(&work_id, 256).is_err());
        assert!(build_cairn_promote_request("a/b", "ok-id", 0, true, &[], 2).is_err());
        let auth = test_peer_admin_auth();
        let projects = vec![test_kiln_project()];
        assert!(
            validate_cairn_promote_inputs(
                &auth,
                &projects,
                "onixresearch/kiln",
                "ok-id",
                false,
                true,
                0,
                2,
                "256",
                true,
                "",
                "2",
            )
            .is_err()
        );

        // Out-of-range AttemptBudget (0, 11)
        assert!(build_admit_work_request("a/b", "t", "o", 50, &[], true, 0).is_err());
        assert!(build_admit_work_request("a/b", "t", "o", 50, &[], true, 11).is_err());
        assert!(build_reset_work_budget_typed(&work_id, 0).is_err());
        assert!(build_reset_work_budget_typed(&work_id, 11).is_err());
        assert!(build_cairn_promote_request("a/b", "ok-id", 50, true, &[], 0).is_err());
        assert!(build_cairn_promote_request("a/b", "ok-id", 50, true, &[], 11).is_err());

        // Invalid RepoSlug
        let oversized_repo = format!("owner/{}", "a".repeat(RepoSlug::MAX_BYTES));
        for bad_repo in [
            "",
            "no-slash",
            "a/b/c",
            "../escape",
            "owner/..repo",
            ".hidden/repo",
            "owner/.hidden",
            "owner/repo.",
            "owner/re po",
            "owner\\repo",
            "owner/\0repo",
            oversized_repo.as_str(),
        ] {
            assert!(
                build_admit_work_request(bad_repo, "t", "o", 50, &[], true, 2).is_err(),
                "expected RepoSlug reject for {bad_repo:?}"
            );
            assert!(
                build_remove_project_request(bad_repo, false).is_err(),
                "expected RepoSlug reject for {bad_repo:?}"
            );
            assert!(
                build_cairn_validate_request(bad_repo, "ok-id").is_err(),
                "expected RepoSlug reject for {bad_repo:?}"
            );
        }

        // Invalid CairnChangeId (including 97-byte overflow above CairnChangeId::MAX_BYTES = 96)
        let max_valid_cid = "a".repeat(CairnChangeId::MAX_BYTES);
        assert!(build_cairn_validate_request("a/b", &max_valid_cid).is_ok());
        let oversized_cid = "a".repeat(CairnChangeId::MAX_BYTES + 1);
        for bad_cid in [
            "",
            "-leading",
            "UpperCase",
            "a/b",
            "a\\b",
            "..",
            "a..b",
            "a_b",
            "a b",
            "a\nb",
            oversized_cid.as_str(),
        ] {
            assert!(
                build_cairn_validate_request("a/b", bad_cid).is_err(),
                "expected CairnChangeId reject for {bad_cid:?}"
            );
        }

        // Invalid PaneHandle and MachineLabel
        for bad_pane in [
            "", "-flag", "--help", "pane-1", "w1/p1", "w1\\p1", "w1..p1", "w1:p", ":p1",
            "w1:p1:p2", "t2 p",
        ] {
            assert!(
                build_window_send_typed("aspen3", bad_pane, "hi").is_err(),
                "expected PaneHandle reject for {bad_pane:?}"
            );
            assert!(
                build_pane_capture_ansi_subpath("aspen3", bad_pane, 100).is_err(),
                "expected PaneHandle reject for {bad_pane:?}"
            );
        }
        for bad_machine in ["", "-bad", "Aspen3", "bad_host", "a/b", "a.b"] {
            assert!(
                build_window_send_typed(bad_machine, "t2p", "hi").is_err(),
                "expected MachineLabel reject for {bad_machine:?}"
            );
        }

        // Invalid HexIdentity
        let upper_hex = "0123456789ABCDEF".repeat(4);
        let short_hex = "a".repeat(HexIdentity::LEN - 1);
        for bad_id in [
            "",
            "work-123",
            "../bad",
            upper_hex.as_str(),
            short_hex.as_str(),
        ] {
            assert!(
                build_reprioritize_work_typed(bad_id, 50).is_err(),
                "expected HexIdentity reject for {bad_id:?}"
            );
        }
    }

    #[test]
    fn wire_response_dtos_omit_raw_terminal_title_and_classify_terminal_attempts() {
        // WireHerdrPane drops raw `terminal_title` while preserving `terminal_title_stripped`.
        let payload = serde_json::json!({
            "windows": [{
                "pane_id": "t2p",
                "workspace_id": "ws-1",
                "tab_id": "tab-1",
                "agent_status": "working",
                "terminal_title": "SECRET RAW TITLE",
                "terminal_title_stripped": "safe stripped title",
                "scroll": {
                    "offset_from_bottom": 3,
                    "max_offset_from_bottom": 50,
                    "viewport_rows": 24
                }
            }]
        });
        let metas = parse_windows_meta_json("aspen3", &payload);
        assert_eq!(metas.len(), 1);
        let meta = metas.first().unwrap_or_else(|| unreachable!());
        assert_eq!(meta.terminal_title, None);
        assert_eq!(
            meta.terminal_title_stripped.as_deref(),
            Some("safe stripped title")
        );

        // AttemptLifecycleState marks all wire terminal states as inactive while keeping active/unknown active.
        for terminal_state in [
            "terminal",
            "verified",
            "blocked",
            "failed",
            "cancelled",
            "superseded",
        ] {
            let row = AttemptRow {
                state: terminal_state.to_owned(),
                ..AttemptRow::default()
            };
            assert!(
                !is_attempt_active(&row),
                "expected state '{terminal_state}' to be inactive"
            );
        }
        for active_or_legacy in ["active", "claimed", "executing", "verifying", ""] {
            let row = AttemptRow {
                state: active_or_legacy.to_owned(),
                ..AttemptRow::default()
            };
            assert!(
                is_attempt_active(&row),
                "expected state '{active_or_legacy}' to be active"
            );
        }

        // Full MergeTrainStatusDto round-trip parses cleanly through parse_merge_train_status_json.
        let dto = MergeTrainStatusDto {
            schema_version: 1,
            repository: Some("onixresearch/kiln".to_owned()),
            target_branch: "dev".to_owned(),
            target_base_sha: Some("deadbeef".to_owned()),
            paused: true,
            paused_by: Some("brittonr".to_owned()),
            paused_reason: Some("deploy window".to_owned()),
            paused_at_ms: Some(1234),
            active_batch: None,
            bisect: None,
            queue: vec![MergeTrainQueuedEntryDto {
                position: 1,
                entry: kiln_fleet_core::wire_types::MergeTrainEntryDto {
                    pr_number: 77,
                    repository: "onixresearch/kiln".to_owned(),
                    target_branch: "dev".to_owned(),
                    head_sha: "cafebabe".to_owned(),
                    change_id: Some("typed-wire".to_owned()),
                    author: "brittonr".to_owned(),
                    reviewed: true,
                    last_green_ms: 100,
                    enqueued_at_ms: 101,
                    touched_paths: Vec::new(),
                    fifo_skips: 0,
                },
            }],
            metrics: MergeTrainMetricsDto {
                enqueued_total: 9,
                landed_total: 4,
                ..MergeTrainMetricsDto::default()
            },
            policy: None,
            next_batch_preview: None,
            recent_events: Vec::new(),
        };
        let encoded = serde_json::to_value(&dto).unwrap_or_else(|_| unreachable!());
        let parsed = parse_merge_train_status_json(&encoded).unwrap_or_else(|| unreachable!());
        assert!(parsed.paused);
        assert_eq!(parsed.queue.len(), 1);
        assert_eq!(parsed.queue.first().map(|e| e.pr_number), Some(77));
        assert_eq!(
            parsed.queue.first().map(|e| e.status.as_str()),
            Some("paused")
        );
        assert_eq!(parsed.metrics.enqueued_total, 9);
        assert_eq!(parsed.metrics.landed_total, 4);
    }

    #[test]
    fn whoami_permission_gating_and_header_badge_formatting() {
        let admin = CallerWhoamiDto {
            principal: "alice@example.com".to_owned(),
            machine: "dev-laptop".to_owned(),
            user_login: Some("alice@example.com".to_owned()),
            token_id: None,
            role: TokenRole::Admin,
            allowed_repos: vec!["*".to_owned()],
            can_mutate_work: true,
            can_write_cairn: true,
            can_manage_projects: true,
            can_control_panes: true,
            is_admin: true,
        };
        let (label, tone) = format_whoami_badge(&admin);
        assert_eq!(label, "alice@example.com · ADMIN");
        assert_eq!(tone, SignalTone::Info);
        let admin_perms = CallerPermissions::from_whoami(Some(&admin));
        assert!(admin_perms.can_mutate_work);
        assert!(admin_perms.can_write_cairn);
        assert!(admin_perms.can_manage_projects);
        assert!(admin_perms.can_control_panes);
        assert!(admin_perms.is_admin);
        assert!(!admin_perms.is_read_only());

        let ro = CallerWhoamiDto {
            principal: String::new(),
            machine: String::new(),
            user_login: None,
            token_id: Some("tok-ro".to_owned()),
            role: TokenRole::ReadOnly,
            allowed_repos: vec!["onixresearch/kiln".to_owned()],
            can_mutate_work: false,
            can_write_cairn: false,
            can_manage_projects: false,
            can_control_panes: false,
            is_admin: false,
        };
        let (ro_label, ro_tone) = format_whoami_badge(&ro);
        assert_eq!(ro_label, "READ_ONLY");
        assert_eq!(ro_tone, SignalTone::Queued);
        let ro_perms = CallerPermissions::from_whoami(Some(&ro));
        assert!(ro_perms.is_read_only());
        assert!(!ro_perms.can_mutate_work);
        assert!(!ro_perms.can_write_cairn);
        assert!(!ro_perms.can_manage_projects);
        assert!(!ro_perms.can_control_panes);
        assert!(!ro_perms.is_admin);

        // JSON round-trip and negative malformed input
        let encoded = serde_json::to_value(&admin).unwrap_or_else(|_| unreachable!());
        assert_eq!(parse_whoami_json(&encoded), Some(admin));
        assert!(parse_whoami_json(&serde_json::json!({"bad": true})).is_none());

        // Legacy fallback when whoami is None remains permissive
        let legacy = CallerPermissions::from_whoami(None);
        assert!(!legacy.is_read_only());
        assert!(legacy.can_mutate_work);
    }

    #[test]
    fn bulk_windows_response_parsing_handles_multi_host_and_rejects_malformed() {
        let payload = serde_json::json!({
            "rv": 42,
            "cached_at_ms": 1_700_000_000_000u64,
            "hosts": [
                {
                    "machine": "aspen3",
                    "cached_at_ms": 1_700_000_000_000u64,
                    "stale": false,
                    "windows": [
                        {
                            "pane_id": "t2p",
                            "workspace_id": "ws-1",
                            "tab_id": "tab-1",
                            "agent_status": "working",
                            "agent": "claude",
                            "name": "worker-1",
                            "terminal_title": "SECRET",
                            "terminal_title_stripped": "safe-title",
                            "focused": true,
                            "terminal_id": "term-9"
                        }
                    ]
                },
                {
                    "machine": "britton-desktop",
                    "cached_at_ms": 1_700_000_000_000u64,
                    "stale": false,
                    "windows": [
                        {
                            "pane_id": "w1:p1",
                            "workspace_id": "w1",
                            "tab_id": "t1",
                            "agent_status": "done"
                        }
                    ]
                }
            ]
        });
        let (panes, meta) = parse_bulk_windows_json(&payload).unwrap_or_else(|| unreachable!());
        assert_eq!(panes.len(), 2);
        assert_eq!(meta.len(), 2);
        let aspen = meta
            .get(&pane_meta_key("aspen3", "t2p"))
            .unwrap_or_else(|| unreachable!());
        assert_eq!(aspen.terminal_title, None);
        assert_eq!(aspen.terminal_title_stripped.as_deref(), Some("safe-title"));
        assert_eq!(aspen.terminal_id.as_deref(), Some("term-9"));
        assert!(aspen.focused);

        let desktop = meta
            .get(&pane_meta_key("britton-desktop", "w1:p1"))
            .unwrap_or_else(|| unreachable!());
        assert!(!desktop.seen);

        // Negative: missing hosts array returns None
        assert!(parse_bulk_windows_json(&serde_json::json!({"windows": []})).is_none());
    }

    #[test]
    fn etag_cache_and_fetch_outcome_handle_304_eviction_and_sanitization() {
        let mut cache = EtagCache::new();
        assert!(cache.is_empty());
        cache.record("http://127.0.0.1:8095/v1/snapshot", "\"rv-10\"");
        assert_eq!(
            cache.get("http://127.0.0.1:8095/v1/snapshot"),
            Some("\"rv-10\"")
        );

        // Rejects empty and control-character ETags
        cache.record("http://127.0.0.1:8095/v1/work", "  ");
        cache.record("http://127.0.0.1:8095/v1/work", "\"bad\r\nheader\"");
        assert_eq!(cache.get("http://127.0.0.1:8095/v1/work"), None);

        // Bounded eviction at MAX_ETAG_CACHE_ENTRIES
        for idx in 0..(MAX_ETAG_CACHE_ENTRIES + 10) {
            cache.record(format!("http://host/ep/{idx:04}"), &format!("\"rv-{idx}\""));
        }
        assert_eq!(cache.len(), MAX_ETAG_CACHE_ENTRIES);

        cache.invalidate("http://host/ep/0130");
        assert_eq!(cache.get("http://host/ep/0130"), None);
        cache.clear();
        assert!(cache.is_empty());

        let modified = FetchOutcome::Modified(41u64).map(|n| n + 1);
        assert!(!modified.is_not_modified());
        assert_eq!(modified.into_modified(), Some(42));
        let not_mod: FetchOutcome<u64> = FetchOutcome::NotModified;
        assert!(not_mod.is_not_modified());
        assert_eq!(not_mod.map(|n| n + 1).into_modified(), None);
    }

    #[test]
    fn pane_control_badge_actions_and_viewer_presence_derivation() {
        let alice_writer = CallerWhoamiDto {
            principal: "alice@example.com".to_owned(),
            machine: "laptop-a".to_owned(),
            user_login: Some("alice@example.com".to_owned()),
            token_id: None,
            role: TokenRole::RepoWriter,
            allowed_repos: vec!["*".to_owned()],
            can_mutate_work: true,
            can_write_cairn: true,
            can_manage_projects: false,
            can_control_panes: true,
            is_admin: false,
        };
        let bob_admin = CallerWhoamiDto {
            principal: "bob@example.com".to_owned(),
            machine: "desktop-b".to_owned(),
            user_login: Some("bob@example.com".to_owned()),
            token_id: None,
            role: TokenRole::Admin,
            allowed_repos: vec!["*".to_owned()],
            can_mutate_work: true,
            can_write_cairn: true,
            can_manage_projects: true,
            can_control_panes: true,
            is_admin: true,
        };
        let carol_ro = CallerWhoamiDto {
            principal: "carol@example.com".to_owned(),
            machine: "laptop-c".to_owned(),
            user_login: Some("carol@example.com".to_owned()),
            token_id: None,
            role: TokenRole::ReadOnly,
            allowed_repos: vec![],
            can_mutate_work: false,
            can_write_cairn: false,
            can_manage_projects: false,
            can_control_panes: false,
            is_admin: false,
        };

        // Unleased pane with 1 watcher
        let unleased = PaneControlStateDto {
            machine: "aspen3".to_owned(),
            pane_id: "t2p".to_owned(),
            controller: None,
            controller_machine: None,
            fence: 0,
            expires_ms: None,
            observers: vec!["alice@example.com".to_owned()],
            observer_count: 1,
        };
        let ui_writer = derive_pane_control_ui(Some(&unleased), Some(&alice_writer));
        assert_eq!(ui_writer.pill_label, "UNLEASED · 1 watching");
        assert!(ui_writer.show_acquire);
        assert!(!ui_writer.show_release);
        assert!(!ui_writer.show_takeover);

        let ui_ro = derive_pane_control_ui(Some(&unleased), Some(&carol_ro));
        assert!(!ui_ro.show_acquire);
        assert!(!ui_ro.show_takeover);

        // Leased by alice with 2 watchers
        let leased = PaneControlStateDto {
            machine: "aspen3".to_owned(),
            pane_id: "t2p".to_owned(),
            controller: Some("alice@example.com".to_owned()),
            controller_machine: Some("laptop-a".to_owned()),
            fence: 5,
            expires_ms: Some(9_999),
            observers: vec!["alice@example.com".to_owned(), "bob@example.com".to_owned()],
            observer_count: 2,
        };
        let ui_self = derive_pane_control_ui(Some(&leased), Some(&alice_writer));
        assert_eq!(ui_self.pill_label, "CTRL: @alice · 2 watching");
        assert!(ui_self.is_controller);
        assert!(ui_self.show_release);
        assert!(!ui_self.show_acquire);

        let ui_other_admin = derive_pane_control_ui(Some(&leased), Some(&bob_admin));
        assert!(!ui_other_admin.is_controller);
        assert!(ui_other_admin.show_takeover);
        assert!(!ui_other_admin.show_release);

        let ui_other_ro = derive_pane_control_ui(Some(&leased), Some(&carol_ro));
        assert!(!ui_other_ro.show_takeover);

        // Presence viewers exclude self and format compact viewing indicator
        let presence = vec![
            PresenceEntryDto {
                principal: "alice@example.com".to_owned(),
                machine_of_caller: "laptop-a".to_owned(),
                view: "panes".to_owned(),
                target_machine: Some("aspen3".to_owned()),
                pane_id: Some("t2p".to_owned()),
                repository: None,
                change_id: None,
                expires_ms: 9_999,
            },
            PresenceEntryDto {
                principal: "bob@example.com".to_owned(),
                machine_of_caller: "desktop-b".to_owned(),
                view: "panes".to_owned(),
                target_machine: Some("aspen3".to_owned()),
                pane_id: Some("t2p".to_owned()),
                repository: None,
                change_id: None,
                expires_ms: 9_999,
            },
            PresenceEntryDto {
                principal: "bob@example.com".to_owned(),
                machine_of_caller: "desktop-b".to_owned(),
                view: "cairn".to_owned(),
                target_machine: None,
                pane_id: None,
                repository: Some("onixresearch/kiln".to_owned()),
                change_id: Some("multi-user".to_owned()),
                expires_ms: 9_999,
            },
        ];
        let pane_viewers = viewers_for_pane(&presence, "aspen3", "t2p", Some(&alice_writer));
        assert_eq!(pane_viewers, vec!["@bob".to_owned()]);
        assert_eq!(
            format_viewing_indicator(&pane_viewers).as_deref(),
            Some("viewing: @bob")
        );
        let cairn_viewers = viewers_for_cairn_change(
            &presence,
            "onixresearch/kiln",
            "multi-user",
            Some(&alice_writer),
        );
        assert_eq!(
            format_viewing_indicator(&cairn_viewers).as_deref(),
            Some("viewing: @bob")
        );
        assert_eq!(format_viewing_indicator(&[]), None);
    }

    #[test]
    fn fairness_status_strip_and_mine_only_work_scoping() {
        let raw = serde_json::json!({
            "total_attempt_slots": 8,
            "active_attempts": 5,
            "total_gpu_slots": 2,
            "active_gpu_slots": 1,
            "tenants": [
                {
                    "tenant": "alice@example.com",
                    "weight": 1,
                    "active_attempts": 4,
                    "max_active_attempts": 4,
                    "active_gpu_slots": 1,
                    "max_gpu_slots": 1,
                    "queued_work": 3,
                    "dominant_share_pct": 88
                },
                {
                    "tenant": "bob@example.com",
                    "weight": 1,
                    "active_attempts": 1,
                    "max_active_attempts": 4,
                    "active_gpu_slots": 0,
                    "max_gpu_slots": 1,
                    "queued_work": 1,
                    "dominant_share_pct": 25
                }
            ]
        });
        let dto = parse_fairness_status_json(&raw).unwrap_or_else(|| unreachable!());
        let strip = summarize_fairness_strip(&dto);
        assert_eq!(strip.total_label, "SLOTS 5/8 · GPU 1/2");
        assert_eq!(strip.tenant_pills.len(), 2);
        let first = strip.tenant_pills.first().unwrap_or_else(|| unreachable!());
        assert_eq!(first.tenant, "alice@example.com");
        assert_eq!(first.slots_label, "4/4");
        assert_eq!(first.share_pct, 88);
        assert_eq!(first.tone, SignalTone::Danger);
        let second = strip.tenant_pills.get(1).unwrap_or_else(|| unreachable!());
        assert_eq!(second.tenant, "bob@example.com");
        assert_eq!(second.tone, SignalTone::Success);
        assert!(second.gpu_label.is_some());

        // When cluster has 0 GPU slots, omit redundant GPU 0/1 suffix on tenant pills.
        let mut no_gpu = dto;
        no_gpu.total_gpu_slots = 0;
        no_gpu.active_gpu_slots = 0;
        let no_gpu_strip = summarize_fairness_strip(&no_gpu);
        assert_eq!(no_gpu_strip.total_label, "SLOTS 5/8");
        assert!(
            no_gpu_strip
                .tenant_pills
                .iter()
                .all(|p| p.gpu_label.is_none())
        );

        // Claims scope enrichment preserves /scope/path/path and "whole" -> ".".
        let claims_val = serde_json::json!({
            "claims": [
                {
                    "identity": "c-web",
                    "fence": 1970,
                    "scope": { "target": { "repository": "onixresearch/kiln" }, "path": { "path": "crates/kiln-web-service" } },
                    "holder": { "tool": "agy", "host": "britton-desktop", "session": "s1" },
                    "purpose": "web"
                },
                {
                    "identity": "c-cli",
                    "fence": 1971,
                    "scope": { "target": { "repository": "onixresearch/kiln" }, "path": { "path": "crates/kiln-cli" } },
                    "holder": { "tool": "agy", "host": "britton-desktop", "session": "s1" },
                    "purpose": "cli"
                },
                {
                    "identity": "c-whole",
                    "fence": 1969,
                    "scope": { "target": { "repository": "onixresearch/kiln-cockpit-gui" }, "path": "whole" },
                    "holder": { "tool": "agy", "host": "britton-desktop", "session": "s1" },
                    "purpose": "gui"
                }
            ]
        });
        let parsed_claims = parse_claims_json(&claims_val);
        assert_eq!(parsed_claims.len(), 3);
        assert_eq!(
            parsed_claims.first().map(|c| c.scope.as_str()),
            Some("onixresearch/kiln crates/kiln-web-service")
        );
        assert_eq!(
            parsed_claims.get(1).map(|c| c.scope.as_str()),
            Some("onixresearch/kiln crates/kiln-cli")
        );
        assert_eq!(
            parsed_claims.get(2).map(|c| c.scope.as_str()),
            Some("onixresearch/kiln-cockpit-gui .")
        );
        assert!(parse_fairness_status_json(&serde_json::json!({"unrelated": 1})).is_none());

        // MINE ONLY filtering
        let whoami = CallerWhoamiDto {
            principal: "alice@example.com".to_owned(),
            machine: "laptop-a".to_owned(),
            user_login: Some("alice@example.com".to_owned()),
            token_id: None,
            role: TokenRole::RepoWriter,
            allowed_repos: vec!["*".to_owned()],
            can_mutate_work: true,
            can_write_cairn: true,
            can_manage_projects: false,
            can_control_panes: true,
            is_admin: false,
        };
        let rows = vec![
            WorkRow {
                repository: "onixresearch/kiln".to_owned(),
                title: "Alice task".to_owned(),
                priority: 80,
                interactive: true,
                blocked: false,
                ..WorkRow::default()
            },
            WorkRow {
                repository: "onixresearch/kiln".to_owned(),
                title: "Bob task".to_owned(),
                priority: 70,
                interactive: true,
                blocked: false,
                ..WorkRow::default()
            },
        ];
        let mut meta = BTreeMap::new();
        meta.insert(
            work_meta_key("onixresearch/kiln", "Alice task"),
            WorkItemMeta {
                tenant: Some("alice@example.com".to_owned()),
                ..WorkItemMeta::default()
            },
        );
        meta.insert(
            work_meta_key("onixresearch/kiln", "Bob task"),
            WorkItemMeta {
                tenant: Some("bob@example.com".to_owned()),
                ..WorkItemMeta::default()
            },
        );
        let mine = filter_and_sort_work_scoped(
            &rows,
            &meta,
            WorkStatusFilter::All,
            None,
            "",
            WorkSortMode::Priority,
            Some(&whoami),
        );
        assert_eq!(mine.len(), 1);
        assert_eq!(mine.first().map(|w| w.title.as_str()), Some("Alice task"));
    }

    #[test]
    fn coordinator_stream_base64_and_sse_chunk_decoding() {
        assert_eq!(decode_base64_standard("").ok(), Some(Vec::new()));
        assert_eq!(decode_base64_standard("Zg==").ok(), Some(b"f".to_vec()));
        assert_eq!(decode_base64_standard("Zm8=").ok(), Some(b"fo".to_vec()));
        assert_eq!(
            decode_base64_standard("aGVsbG8gd29ybGQK").ok(),
            Some(b"hello world\n".to_vec())
        );
        assert!(decode_base64_standard("!!!").is_err());
        assert!(decode_base64_standard("abc").is_err());
        assert!(decode_base64_standard("Zm=o").is_err());

        let chunk =
            parse_coordinator_stream_event("chunk", r#"{"seq":7,"data_b64":"G1szMm1PSxtbMG0="}"#)
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(
            chunk,
            CoordinatorStreamEvent::Chunk {
                seq: 7,
                bytes: b"\x1b[32mOK\x1b[0m".to_vec(),
            }
        );

        let fallback = parse_coordinator_stream_event(
            "fallback",
            r#"{"reason":"hc unavailable on coordinator"}"#,
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(
            fallback,
            CoordinatorStreamEvent::Fallback {
                reason: "hc unavailable on coordinator".to_owned(),
            }
        );

        assert_eq!(
            parse_coordinator_stream_event("keepalive", "").ok(),
            Some(CoordinatorStreamEvent::Keepalive)
        );
        assert!(parse_coordinator_stream_event("chunk", "{not-json").is_err());
        assert_eq!(
            build_pane_stream_subpath("aspen3", "t2p", 500, true).ok(),
            Some("/machines/aspen3/windows/t2p/stream?history=500&observe=true".to_owned())
        );
        assert!(build_pane_stream_subpath("Bad_Host", "t2p", 500, true).is_err());
    }

    #[test]
    fn conflict_409_classification_and_cas_request_fields() {
        assert!(classify_conflict_response(200, "{}").is_none());
        assert!(classify_conflict_response(500, "{}").is_none());

        let fleet_cas =
            classify_conflict_response(409, r#"{"code":"fleet_cas_conflict","current_rv":99}"#)
                .unwrap_or_else(|| unreachable!());
        assert_eq!(fleet_cas.kind, ConflictKind::FleetCas);
        assert_eq!(fleet_cas.current_rv, Some(99));
        assert!(fleet_cas.detail.contains("99"));

        let cairn_cas = classify_conflict_response(
            409,
            r#"{"code":"cairn_cas_conflict","current_blake3":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}"#,
        )
        .unwrap_or_else(|| unreachable!());
        assert_eq!(cairn_cas.kind, ConflictKind::CairnCas);
        assert!(cairn_cas.current_blake3.is_some());

        let pane_cas = classify_conflict_response(
            409,
            r#"{"code":"pane_control_conflict","holder":"alice@example.com"}"#,
        )
        .unwrap_or_else(|| unreachable!());
        assert_eq!(pane_cas.kind, ConflictKind::PaneControlLease);
        assert_eq!(pane_cas.holder.as_deref(), Some("alice@example.com"));
        assert!(pane_cas.detail.contains("@alice"));

        let generic = classify_conflict_response(409, "conflict").unwrap_or_else(|| unreachable!());
        assert_eq!(generic.kind, ConflictKind::Other);

        // CAS request builders carry expected_rv / expected_blake3 / tenant cleanly
        let work_id = "0123456789abcdef".repeat(4);
        let (_, prio) = build_reprioritize_work_typed_cas(&work_id, 95, Some(42))
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(prio.expected_rv, Some(42));
        let enroll = build_enroll_project_request_cas(
            "onixresearch/kiln",
            "kiln",
            None,
            "observed",
            Some(42),
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(enroll.expected_rv, Some(42));
        let remove = build_remove_project_request_cas("onixresearch/kiln", false, Some(42))
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(remove.expected_rv, Some(42));
        let digest = compute_artifact_blake3("# Proposal\n");
        let art = build_cairn_artifact_request_cas(
            "onixresearch/kiln",
            "add-multi-user",
            "proposal",
            "# Proposal\nUpdated",
            Some(digest.clone()),
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(art.expected_blake3.as_deref(), Some(digest.as_str()));
        let admit_base = build_admit_work_request(
            "onixresearch/kiln",
            "Fairness task",
            "Done",
            50,
            &[],
            true,
            2,
        )
        .unwrap_or_else(|_| unreachable!());
        let admit = attach_tenant_to_work_request(admit_base, Some("Alice@Example.com"))
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(
            admit.tenant.as_ref().map(TenantId::as_str),
            Some("alice@example.com")
        );
    }

    #[test]
    fn pane_lease_auto_renew_trigger_and_live_ttl_pill_countdown() {
        let alice = CallerWhoamiDto {
            principal: "alice@example.com".to_owned(),
            machine: "laptop-a".to_owned(),
            user_login: Some("alice@example.com".to_owned()),
            token_id: None,
            role: TokenRole::RepoWriter,
            allowed_repos: vec!["*".to_owned()],
            can_mutate_work: true,
            can_write_cairn: true,
            can_manage_projects: false,
            can_control_panes: true,
            is_admin: false,
        };
        let bob = CallerWhoamiDto {
            principal: "bob@example.com".to_owned(),
            machine: "desktop-b".to_owned(),
            user_login: Some("bob@example.com".to_owned()),
            token_id: None,
            role: TokenRole::Admin,
            allowed_repos: vec!["*".to_owned()],
            can_mutate_work: true,
            can_write_cairn: true,
            can_manage_projects: true,
            can_control_panes: true,
            is_admin: true,
        };

        // TTL formatting checks
        assert_eq!(
            format_pane_lease_remaining(1_000_000 + 252_000, 1_000_000),
            "4m12s"
        );
        assert_eq!(
            format_pane_lease_remaining(1_000_000 + 45_000, 1_000_000),
            "45s"
        );
        assert_eq!(format_pane_lease_remaining(1_000_000, 1_000_000), "0s");
        assert_eq!(format_pane_lease_remaining(900_000, 1_000_000), "0s");
        assert_eq!(
            format_pane_lease_remaining(1_000_000 + 3_720_000, 1_000_000),
            "1h02m"
        );

        // Live pill countdown + amber tone when < 1m remaining
        let now = 1_000_000;
        let leased_healthy = PaneControlStateDto {
            machine: "aspen3".to_owned(),
            pane_id: "p1".to_owned(),
            controller: Some("alice@example.com".to_owned()),
            controller_machine: Some("laptop-a".to_owned()),
            fence: 4,
            expires_ms: Some(now + 252_000), // 4m12s
            observers: vec!["alice@example.com".to_owned(), "bob@example.com".to_owned()],
            observer_count: 2,
        };
        let ui_healthy = derive_pane_control_ui_at(Some(&leased_healthy), Some(&alice), Some(now));
        assert_eq!(ui_healthy.pill_label, "CTRL: @alice (4m12s) · 2 watching");
        assert_eq!(ui_healthy.tone, SignalTone::Success);
        assert!(ui_healthy.is_controller);

        // Above 1/3 of DEFAULT_PANE_LEASE_MS (100s): should NOT renew yet
        assert!(!should_auto_renew_pane_control(
            Some(&leased_healthy),
            Some(&alice),
            now,
            false
        ));

        // At <= 1/3 of DEFAULT_PANE_LEASE_MS (<= 100s) and held by caller: MUST renew
        let mut leased_due = leased_healthy.clone();
        leased_due.expires_ms = Some(now + 55_000); // 55s (< 1m -> amber + renew due)
        let ui_warn = derive_pane_control_ui_at(Some(&leased_due), Some(&alice), Some(now));
        assert_eq!(ui_warn.pill_label, "CTRL: @alice (55s) · 2 watching");
        assert_eq!(ui_warn.tone, SignalTone::Warning);
        assert!(should_auto_renew_pane_control(
            Some(&leased_due),
            Some(&alice),
            now,
            false
        ));

        // Guard prevents duplicate in-flight renew requests
        assert!(!should_auto_renew_pane_control(
            Some(&leased_due),
            Some(&alice),
            now,
            true
        ));
        // Non-controller must NEVER auto-renew someone else's lease
        assert!(!should_auto_renew_pane_control(
            Some(&leased_due),
            Some(&bob),
            now,
            false
        ));
        // Expired lease must not auto-renew (should_renew_pane_lease requires exp > now)
        let mut leased_expired = leased_due.clone();
        leased_expired.expires_ms = Some(now);
        assert!(!should_auto_renew_pane_control(
            Some(&leased_expired),
            Some(&alice),
            now,
            false
        ));
    }

    #[test]
    fn claim_ttl_urgency_badge_classification_and_renew_session_parsing() {
        let now = 5_000_000;
        let healthy = classify_claim_ttl_badge(now + 42 * 60_000, now);
        assert_eq!(healthy.urgency, LeaseUrgency::Healthy);
        assert_eq!(healthy.label, "42m");
        assert_eq!(healthy.tone, SignalTone::Success);

        let soon = classify_claim_ttl_badge(now + 8 * 60_000, now);
        assert_eq!(soon.urgency, LeaseUrgency::ExpiringSoon);
        assert_eq!(soon.label, "8m!");
        assert_eq!(soon.tone, SignalTone::Warning);

        let critical = classify_claim_ttl_badge(now + 60_000, now);
        assert_eq!(critical.urgency, LeaseUrgency::Critical);
        assert_eq!(critical.label, "1m!!");
        assert_eq!(critical.tone, SignalTone::Danger);

        let critical_secs = classify_claim_ttl_badge(now + 45_000, now);
        assert_eq!(critical_secs.urgency, LeaseUrgency::Critical);
        assert_eq!(critical_secs.label, "45s!!");
        assert_eq!(critical_secs.tone, SignalTone::Danger);

        let expired = classify_claim_ttl_badge(now, now);
        assert_eq!(expired.urgency, LeaseUrgency::Expired);
        assert_eq!(expired.label, "EXPIRED");
        assert_eq!(expired.tone, SignalTone::Danger);

        // Claim side-map metadata + active session collection
        let claims_val = serde_json::json!({
            "claims": [
                {
                    "identity": "clm-1",
                    "expires_ms": now + 42 * 60_000,
                    "holder": { "tool": "codex", "host": "aspen3", "session": "sess-42" }
                },
                {
                    "identity": "clm-2",
                    "expires_ms": now + 8 * 60_000,
                    "holder": { "tool": "codex", "host": "aspen3", "session": "sess-42" }
                }
            ]
        });
        let meta = parse_claim_meta_json(&claims_val);
        assert_eq!(
            meta.get("clm-1").and_then(|m| m.expires_ms),
            Some(now + 42 * 60_000)
        );
        assert_eq!(
            meta.get("clm-1").and_then(|m| m.session.as_deref()),
            Some("sess-42")
        );
        let rows = vec![
            ClaimRow {
                identity: "clm-1".to_owned(),
                scope: "onixresearch/kiln crates/a".to_owned(),
                holder: "codex@aspen3".to_owned(),
                fence: 10,
                purpose: "edit".to_owned(),
                expires_ms: Some(now + 1_200_000),
                state: Some("open".to_owned()),
            },
            ClaimRow {
                identity: "clm-2".to_owned(),
                scope: "onixresearch/kiln crates/b".to_owned(),
                holder: "codex@aspen3".to_owned(),
                fence: 11,
                purpose: "edit".to_owned(),
                expires_ms: Some(now + 1_200_000),
                state: Some("open".to_owned()),
            },
        ];
        assert_eq!(
            active_claim_sessions(&rows, &meta),
            vec![("sess-42".to_owned(), 2)]
        );

        // Single-claim bumped fence parsing & notice formatting
        let renew_resp_val = serde_json::json!({
            "outcome": "renewed",
            "claim": { "identity": "clm-1", "fence": 11, "expires_ms": now + 3_600_000 },
            "next_renew_after_ms": 1_200_000
        });
        assert_eq!(parse_renew_claim_bumped_fence(&renew_resp_val), Some(11));
        assert_eq!(
            format_renew_claim_notice(
                "onixresearch/kiln crates/a",
                10,
                Some(11),
                CLAIM_RENEW_MINUTES
            ),
            "Renewed claim onixresearch/kiln crates/a (+60m, fence 10 -> 11)."
        );

        // RenewSessionRequest validation (positive & negative)
        let req = build_renew_session_request("sess-42", Some("codex"), Some(60))
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(req.session, "sess-42");
        assert_eq!(req.tool.as_deref(), Some("codex"));
        assert_eq!(req.lease_minutes, Some(60));
        assert!(build_renew_session_request("   ", None, Some(60)).is_err());
        assert!(build_renew_session_request("bad\nsess", None, Some(60)).is_err());
        assert!(build_renew_session_request("sess-42", None, Some(0)).is_err());

        // RenewSessionResponse parsing & notice banner
        let id_hex = "a".repeat(64);
        let batch_json = serde_json::json!({
            "session": "sess-42",
            "renewed": [
                {
                    "identity": id_hex,
                    "scope": "onixresearch/kiln crates/a",
                    "previous_fence": 10,
                    "fence": 11,
                    "expires_ms": now + 3_600_000,
                    "next_renew_after_ms": 1_200_000
                }
            ],
            "skipped": []
        });
        let parsed =
            parse_renew_session_response_json(&batch_json).unwrap_or_else(|| unreachable!());
        assert_eq!(parsed.session, "sess-42");
        assert_eq!(parsed.renewed.len(), 1);
        assert_eq!(parsed.renewed.first().map(|c| c.fence), Some(11));
        assert_eq!(
            format_renew_session_notice(&parsed),
            "Renewed session 'sess-42': onixresearch/kiln crates/a (fence 10 -> 11)."
        );
    }

    #[test]
    fn slurm_status_submit_cancel_and_compute_provider_kind_slurm() {
        // ComputeProviderKind::Slurm integration in compute scale payload
        assert_eq!(
            compute_provider_wire_str(ComputeProviderKind::Slurm),
            "slurm"
        );
        assert_eq!(compute_provider_label(ComputeProviderKind::Slurm), "SLURM");
        assert_eq!(
            parse_compute_provider_kind("slurm"),
            Ok(ComputeProviderKind::Slurm)
        );
        assert!(parse_compute_provider_kind("unknown_backend").is_err());

        let scale_payload = build_compute_scale_payload(&ComputeScaleInput {
            pool_id: "gpu-slurm",
            provider: compute_provider_wire_str(ComputeProviderKind::Slurm),
            min_workers: 1,
            max_workers: 8,
            queue_depth: 12,
            active_workers: 2,
            idle_workers: 0,
            pressure_permille: 650,
        });
        assert_eq!(
            scale_payload
                .pointer("/spec/provider")
                .and_then(Value::as_str),
            Some("slurm")
        );
        assert_eq!(
            scale_payload
                .pointer("/spec/pool_id")
                .and_then(Value::as_str),
            Some("gpu-slurm")
        );

        // SlurmClusterStatusDto parsing (configured + unconfigured)
        let status_json = serde_json::json!({
            "configured": true,
            "enabled": true,
            "cluster": "aspen-hpc",
            "default_partition": "gpu",
            "allowed_partitions": ["gpu", "cpu"],
            "active_jobs": 2,
            "max_in_flight": 16,
            "cached_at_ms": 9_000,
            "partitions": [
                {
                    "name": "gpu",
                    "state": "up",
                    "nodes_idle": 3,
                    "nodes_allocated": 1,
                    "nodes_total": 4,
                    "cpus_idle": 192,
                    "cpus_total": 256,
                    "gpus_idle": 24,
                    "gpus_total": 32,
                    "max_time_minutes": 1440
                }
            ],
            "jobs": [
                {
                    "correlation_id": "0123456789abcdef0123456789abcdef",
                    "external_ref": "slurm:4821",
                    "name": "kiln-train",
                    "partition": "gpu",
                    "state": "RUNNING",
                    "phase": "running",
                    "cpus": 8,
                    "memory_mb": 32768,
                    "gpus": 2,
                    "tenant": "alice",
                    "elapsed_secs": 725,
                    "time_limit_minutes": 120
                }
            ]
        });
        let status = parse_slurm_status_json(&status_json).unwrap_or_else(|| unreachable!());
        assert!(status.configured && status.enabled);
        assert_eq!(status.cluster.as_deref(), Some("aspen-hpc"));
        assert_eq!(status.active_jobs, 2);
        assert_eq!(status.max_in_flight, 16);
        assert_eq!(status.partitions.len(), 1);
        assert_eq!(status.jobs.len(), 1);
        assert_eq!(classify_slurm_partition_tone("up"), SignalTone::Success);
        assert_eq!(classify_slurm_partition_tone("drain"), SignalTone::Warning);
        assert_eq!(classify_slurm_partition_tone("down"), SignalTone::Danger);
        assert_eq!(classify_slurm_phase_tone("running"), SignalTone::Success);
        assert_eq!(classify_slurm_phase_tone("pending"), SignalTone::Queued);
        assert_eq!(classify_slurm_phase_tone("failed"), SignalTone::Danger);
        assert_eq!(
            format_slurm_elapsed_limit(Some(725), Some(120)),
            "12m05s / 2h"
        );
        assert_eq!(format_slurm_max_time(Some(1440)), "1d");
        assert_eq!(format_slurm_max_time(None), "UNLIMITED");

        // SlurmSubmitRequest validation & JSON serialization (positive + negative)
        let valid_form = SlurmSubmitForm {
            partition: "gpu".to_owned(),
            cpus: "8".to_owned(),
            mem_mb: "16384".to_owned(),
            gpus: "2".to_owned(),
            time_min: "90".to_owned(),
            command: "nix build .#train".to_owned(),
        };
        let req =
            build_slurm_submit_request(&valid_form, Some(55)).unwrap_or_else(|_| unreachable!());
        assert_eq!(req.partition, "gpu");
        assert_eq!(req.cpus, 8);
        assert_eq!(req.memory_mb, 16_384);
        assert_eq!(req.gpus, 2);
        assert_eq!(req.time_limit_minutes, 90);
        assert_eq!(req.command, vec!["nix", "build", ".#train"]);
        assert_eq!(req.expected_rv, Some(55));
        let wire = serde_json::to_string(&req).unwrap_or_default();
        assert_eq!(
            serde_json::from_str::<SlurmSubmitRequest>(&wire).ok(),
            Some(req)
        );

        // Negative validation cases
        let mut bad = valid_form.clone();
        bad.partition = "bad partition!".to_owned();
        assert!(build_slurm_submit_request(&bad, None).is_err());

        let mut zero_cpu = valid_form.clone();
        zero_cpu.cpus = "0".to_owned();
        assert!(build_slurm_submit_request(&zero_cpu, None).is_err());

        let mut low_mem = valid_form.clone();
        low_mem.mem_mb = "64".to_owned();
        assert!(build_slurm_submit_request(&low_mem, None).is_err());

        let mut empty_cmd = valid_form;
        empty_cmd.command = "   ".to_owned();
        assert!(build_slurm_submit_request(&empty_cmd, None).is_err());

        // SlurmCancelRequest validation (positive + path traversal rejected)
        let (subpath, cancel_req) =
            build_slurm_cancel_request("job-4821_ok", Some("operator stop"))
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(subpath, "/slurm/jobs/job-4821_ok/cancel");
        assert_eq!(cancel_req.reason.as_deref(), Some("operator stop"));
        assert!(build_slurm_cancel_request("../escape", None).is_err());
        assert!(build_slurm_cancel_request("bad!id", None).is_err());

        // RBAC helper check
        let ro = CallerPermissions {
            can_mutate_work: false,
            can_write_cairn: false,
            can_manage_projects: false,
            can_control_panes: false,
            is_admin: false,
        };
        assert!(!slurm_mutation_allowed(ro));
        let writer = CallerPermissions {
            can_mutate_work: true,
            ..ro
        };
        assert!(slurm_mutation_allowed(writer));
        let admin = CallerPermissions {
            is_admin: true,
            ..ro
        };
        assert!(slurm_mutation_allowed(admin));
    }

    #[test]
    fn parses_hc_connections_list_and_synthetic_all_fallback() {
        let payload = serde_json::json!({
            "rv": 42,
            "active_principal": "alice",
            "connections": [
                {
                    "id": "all",
                    "owner": "all",
                    "label": "All Fleet Hosts",
                    "scope": "all",
                    "backend": "herdr",
                    "active": true,
                    "source": "builtin",
                    "created_at_ms": 0
                },
                {
                    "id": "alice-local",
                    "owner": "alice",
                    "label": "alice-local",
                    "scope": "user",
                    "backend": "herdr",
                    "machine": "aspen3",
                    "socket_path": "/run/user/1001/herdr-core/daemon.sock",
                    "herdr_machine": "alice-box",
                    "active": true,
                    "source": "dynamic",
                    "created_at_ms": 1_733_000_000_000u64
                },
                {
                    "id": "alice-static",
                    "owner": "alice",
                    "label": "Alice Static",
                    "scope": "user",
                    "backend": "herdr",
                    "active": true,
                    "source": "static",
                    "created_at_ms": 0
                }
            ]
        });

        let parsed = parse_hc_connections_json(&payload).unwrap_or_else(|| unreachable!());
        assert_eq!(parsed.rv, 42);
        assert_eq!(parsed.active_principal, "alice");
        assert_eq!(parsed.connections.len(), 3);

        let effective = effective_hc_connections(&parsed.connections);
        assert_eq!(effective.len(), 3);
        assert_eq!(effective.first().map(|c| c.id.as_str()), Some("all"));
        assert_eq!(
            effective.first().map(format_hc_connection_chip_label),
            Some("ALL (FLEET)".to_owned())
        );
        assert_eq!(
            effective.get(1).map(format_hc_connection_chip_label),
            Some("alice-local · @alice".to_owned())
        );
        assert_eq!(
            effective.first().map(is_removable_hc_connection),
            Some(false)
        );
        assert_eq!(effective.get(1).map(is_removable_hc_connection), Some(true));
        assert_eq!(
            effective.get(2).map(is_removable_hc_connection),
            Some(false)
        );

        // Synthetic 404 fallback contains only built-in "all".
        let synth = synthetic_all_hc_connections_response();
        assert_eq!(synth.connections.len(), 1);
        assert_eq!(
            synth.connections.first().map(|c| c.id.as_str()),
            Some("all")
        );
        assert_eq!(
            synth.connections.first().map(|c| c.scope),
            Some(HcConnectionScope::All)
        );

        // Profile response parsing supports both bare DTO and wrapped {"connection": ...}.
        let profile_dto = serde_json::json!({
            "connection": {
                "id": "bob-local",
                "owner": "bob",
                "label": "Bob Local",
                "scope": "user",
                "backend": "herdr",
                "socket_path": "/run/user/1002/herdr-core/daemon.sock",
                "active": true,
                "source": "dynamic",
                "created_at_ms": 1_733_000_000_123u64
            }
        });
        let prof = parse_hc_connection_profile_json(&profile_dto).unwrap_or_else(|| unreachable!());
        assert_eq!(prof.id, "bob-local");
        assert_eq!(
            prof.socket_path.as_deref(),
            Some("/run/user/1002/herdr-core/daemon.sock")
        );

        // Negative cases: missing "connections" array or non-object returns None.
        assert!(parse_hc_connections_json(&serde_json::json!({})).is_none());
        assert!(parse_hc_connections_json(&serde_json::json!([])).is_none());
        assert!(parse_hc_connections_json(&serde_json::json!({"connections": "bad"})).is_none());
    }

    #[test]
    fn builds_connection_scoped_urls_for_all_and_user_profiles() {
        // "all" omits ?connection= for 100% backward compatibility.
        assert_eq!(
            build_windows_list_subpath("all").ok(),
            Some("/windows".to_owned())
        );
        assert_eq!(
            build_machine_windows_subpath("aspen3", "all").ok(),
            Some("/machines/aspen3/windows".to_owned())
        );
        assert_eq!(
            build_pane_capture_subpath_for_connection("aspen3", "t2p", 80, "all").ok(),
            Some("/machines/aspen3/windows/t2p/capture?lines=80".to_owned())
        );
        assert_eq!(
            build_pane_capture_ansi_subpath_for_connection("aspen3", "t2p", 200, "all").ok(),
            Some(
                "/machines/aspen3/windows/t2p/capture?lines=200&format=ansi&source=visible"
                    .to_owned()
            )
        );
        assert_eq!(
            build_pane_stream_subpath_for_connection("aspen3", "t2p", 500, true, "all").ok(),
            Some("/machines/aspen3/windows/t2p/stream?history=500&observe=true".to_owned())
        );
        assert_eq!(
            build_window_send_typed_for_connection("aspen3", "t2p", "ls\n", "all")
                .map(|(p, _)| p)
                .ok(),
            Some("/machines/aspen3/windows/t2p/send".to_owned())
        );
        assert_eq!(
            build_window_keys_typed_for_connection("aspen3", "t2p", &["C-c".to_owned()], "all")
                .map(|(p, _)| p)
                .ok(),
            Some("/machines/aspen3/windows/t2p/keys".to_owned())
        );
        assert_eq!(
            build_window_interrupt_request_for_connection("aspen3", "t2p", "all")
                .map(|(p, _)| p)
                .ok(),
            Some("/machines/aspen3/windows/t2p/interrupt".to_owned())
        );

        // User connection appends normalized lowercase connection=<id>.
        assert_eq!(
            build_windows_list_subpath("Alice-Local").ok(),
            Some("/windows?connection=alice-local".to_owned())
        );
        assert_eq!(
            build_machine_windows_subpath("aspen3", "alice-local").ok(),
            Some("/machines/aspen3/windows?connection=alice-local".to_owned())
        );
        assert_eq!(
            build_pane_capture_subpath_for_connection("aspen3", "t2p", 80, "alice-local").ok(),
            Some("/machines/aspen3/windows/t2p/capture?lines=80&connection=alice-local".to_owned())
        );
        assert_eq!(
            build_pane_capture_ansi_subpath_for_connection("aspen3", "t2p", 200, "alice-local")
                .ok(),
            Some(
                "/machines/aspen3/windows/t2p/capture?lines=200&format=ansi&source=visible&connection=alice-local"
                    .to_owned()
            )
        );
        assert_eq!(
            build_pane_stream_subpath_for_connection("aspen3", "t2p", 500, false, "alice-local")
                .ok(),
            Some(
                "/machines/aspen3/windows/t2p/stream?history=500&observe=false&connection=alice-local"
                    .to_owned()
            )
        );
        assert_eq!(
            build_window_send_typed_for_connection("aspen3", "t2p", "ls\n", "alice-local")
                .map(|(p, _)| p)
                .ok(),
            Some("/machines/aspen3/windows/t2p/send?connection=alice-local".to_owned())
        );
        assert_eq!(
            build_window_keys_typed_for_connection(
                "aspen3",
                "t2p",
                &["Escape".to_owned()],
                "alice-local"
            )
            .map(|(p, _)| p)
            .ok(),
            Some("/machines/aspen3/windows/t2p/keys?connection=alice-local".to_owned())
        );
        assert_eq!(
            build_window_interrupt_request_for_connection("aspen3", "t2p", "alice-local")
                .map(|(p, _)| p)
                .ok(),
            Some("/machines/aspen3/windows/t2p/interrupt?connection=alice-local".to_owned())
        );

        // Negative cases: traversal / invalid connection IDs rejected fail-closed.
        for bad in [
            "../escape",
            "bad/id",
            "bad\\id",
            "bad id",
            "-leading",
            "a..b",
        ] {
            assert!(
                build_windows_list_subpath(bad).is_err(),
                "must reject invalid connection id {bad:?}"
            );
            assert!(
                build_pane_capture_ansi_subpath_for_connection("aspen3", "t2p", 80, bad).is_err()
            );
            assert!(
                build_pane_stream_subpath_for_connection("aspen3", "t2p", 500, true, bad).is_err()
            );
            assert!(build_window_send_typed_for_connection("aspen3", "t2p", "hi", bad).is_err());
        }
    }

    #[test]
    fn validates_hc_connection_register_and_remove_requests() {
        let valid_form = HcConnectionRegisterForm {
            label: "alice-local".to_owned(),
            socket_path: "/run/user/1001/herdr-core/daemon.sock".to_owned(),
            herdr_machine: "alice-dev".to_owned(),
            machine: "aspen3".to_owned(),
        };
        let req = build_hc_connection_register_request(&valid_form, Some(77))
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(req.label, "alice-local");
        assert_eq!(
            req.socket_path.as_deref(),
            Some("/run/user/1001/herdr-core/daemon.sock")
        );
        assert_eq!(req.herdr_machine.as_deref(), Some("alice-dev"));
        assert_eq!(
            req.machine.as_ref().map(MachineLabel::as_str),
            Some("aspen3")
        );
        assert_eq!(req.expected_rv, Some(77));

        // Round-trips cleanly with kiln-fleet-core wire schema.
        let encoded = serde_json::to_string(&req).unwrap_or_default();
        assert_eq!(
            serde_json::from_str::<HcConnectionRegisterRequest>(&encoded).ok(),
            Some(req.clone())
        );
        let auth = test_peer_admin_auth();
        let reg_witness = prove_hc_connection_register(&auth, "alice-local", "aspen3", &[], false)
            .unwrap_or_else(|_| unreachable!());
        assert!(
            PendingMutation::RegisterHcConnection {
                witness: reg_witness,
                request: req,
            }
            .summary()
            .contains("alice-local")
        );

        // Minimal form (label only) is also valid.
        let minimal = HcConnectionRegisterForm {
            label: "My local hc".to_owned(),
            ..HcConnectionRegisterForm::default()
        };
        let min_req =
            build_hc_connection_register_request(&minimal, None).unwrap_or_else(|_| unreachable!());
        assert_eq!(min_req.label, "My local hc");
        assert!(min_req.socket_path.is_none());
        assert!(min_req.herdr_machine.is_none());
        assert!(min_req.machine.is_none());

        // Negative register validations.
        let empty_label = HcConnectionRegisterForm::default();
        assert!(build_hc_connection_register_request(&empty_label, None).is_err());

        let mut rel_sock = valid_form.clone();
        rel_sock.socket_path = "run/user/1001/daemon.sock".to_owned();
        assert!(build_hc_connection_register_request(&rel_sock, None).is_err());

        let mut traversal_sock = valid_form.clone();
        traversal_sock.socket_path = "/run/user/../etc/passwd".to_owned();
        assert!(build_hc_connection_register_request(&traversal_sock, None).is_err());

        let mut bad_hm = valid_form.clone();
        bad_hm.herdr_machine = "bad/machine".to_owned();
        assert!(build_hc_connection_register_request(&bad_hm, None).is_err());

        let mut bad_machine = valid_form;
        bad_machine.machine = "Bad_Host!".to_owned();
        assert!(build_hc_connection_register_request(&bad_machine, None).is_err());

        // Remove validation: dynamic ID accepted, "all" and traversal rejected.
        let rem = build_hc_connection_remove_request("Alice-Local", Some(88))
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(rem.id.as_str(), "alice-local");
        assert_eq!(rem.expected_rv, Some(88));
        let rem_witness = prove_hc_connection_remove(&auth, "alice-local", true, "britton")
            .unwrap_or_else(|_| unreachable!());
        assert!(
            PendingMutation::RemoveHcConnection {
                witness: rem_witness,
                request: rem,
                label: "alice-local".to_owned(),
            }
            .summary()
            .contains("REMOVE")
        );
        assert!(build_hc_connection_remove_request("all", None).is_err());
        assert!(build_hc_connection_remove_request("ALL", None).is_err());
        assert!(build_hc_connection_remove_request("../bad", None).is_err());
    }

    #[test]
    fn active_hc_connection_falls_back_to_all_when_removed() {
        let all = synthetic_all_hc_connection_profile();
        let alice = HcConnectionProfileDto {
            id: "alice-local".to_owned(),
            owner: "alice".to_owned(),
            label: "Alice Local".to_owned(),
            scope: HcConnectionScope::User,
            backend: "herdr".to_owned(),
            machine: Some("aspen3".to_owned()),
            socket_path: Some("/run/user/1001/herdr-core/daemon.sock".to_owned()),
            herdr_machine: None,
            active: true,
            source: "dynamic".to_owned(),
            created_at_ms: 100,
        };
        let with_alice = vec![all.clone(), alice];
        assert_eq!(
            resolve_active_hc_connection("alice-local", &with_alice),
            "alice-local"
        );
        assert_eq!(
            format_hc_connection_header_badge("alice-local", &with_alice),
            "HC: Alice Local"
        );
        assert_eq!(
            format_hc_connection_header_badge("all", &with_alice),
            "HC: ALL"
        );

        // Once alice-local is removed from the list, active selection falls back cleanly to "all".
        let after_removal = vec![all];
        assert_eq!(
            resolve_active_hc_connection("alice-local", &after_removal),
            "all"
        );
        assert_eq!(
            format_hc_connection_header_badge("all", &after_removal),
            "HC: ALL"
        );
    }

    #[test]
    fn default_module_config_omits_egglog_and_respects_specs() {
        let cfg = CockpitModuleConfig::default();
        assert_eq!(cfg.enabled_tabs().len(), 7);
        assert_eq!(
            cfg.enabled_tabs(),
            &[
                CockpitTab::Machines,
                CockpitTab::Claims,
                CockpitTab::Work,
                CockpitTab::MergeQueue,
                CockpitTab::Panes,
                CockpitTab::Cairn,
                CockpitTab::Editor,
            ]
        );
        assert!(!cfg.is_enabled(CockpitTab::Egglog));
        assert!(cfg.is_enabled(CockpitTab::Machines));
        assert!(cfg.is_enabled(CockpitTab::MergeQueue));
        assert!(cfg.is_enabled(CockpitTab::Panes));
        assert!(cfg.is_enabled(CockpitTab::Work));
        assert!(cfg.is_enabled(CockpitTab::Claims));
        assert!(cfg.is_enabled(CockpitTab::Cairn));
        assert!(cfg.is_enabled(CockpitTab::Editor));

        // Static specs match default_enabled and tab_label.
        assert_eq!(COCKPIT_MODULES.len(), 8);
        assert!(module_spec(CockpitTab::MergeQueue).default_enabled);
        assert!(module_spec(CockpitTab::Editor).default_enabled);
        assert!(!module_spec(CockpitTab::Egglog).default_enabled);
        for spec in COCKPIT_MODULES {
            assert_eq!(module_spec(spec.tab), &spec);
            assert_eq!(tab_label(spec.tab), spec.label);
            assert_eq!(spec.id, spec.tab.as_str());
            assert_eq!(cfg.is_enabled(spec.tab), spec.default_enabled);
        }
        assert_eq!(
            CockpitTab::parse("merge_queue").ok(),
            Some(CockpitTab::MergeQueue)
        );
        assert_eq!(
            CockpitTab::parse("merge").ok(),
            Some(CockpitTab::MergeQueue)
        );
        assert_eq!(CockpitTab::Work.next(), CockpitTab::MergeQueue);
        assert_eq!(CockpitTab::MergeQueue.next(), CockpitTab::Panes);
    }

    #[test]
    fn module_config_from_csv_canonicalizes_deduplicates_and_rejects_invalid() {
        let subset = CockpitModuleConfig::from_csv("cairn, machines, panes, machines, WORK")
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(
            subset.enabled_tabs(),
            &[
                CockpitTab::Machines,
                CockpitTab::Work,
                CockpitTab::Panes,
                CockpitTab::Cairn,
            ]
        );
        assert!(!subset.is_enabled(CockpitTab::Claims));
        assert!(!subset.is_enabled(CockpitTab::Egglog));

        // Explicit opt-in to egglog works via CSV.
        let with_egglog =
            CockpitModuleConfig::from_csv("egglog,machines").unwrap_or_else(|_| unreachable!());
        assert_eq!(
            with_egglog.enabled_tabs(),
            &[CockpitTab::Machines, CockpitTab::Egglog]
        );

        // Negative cases: empty, whitespace-only, trailing comma, unknown IDs.
        assert!(CockpitModuleConfig::from_csv("").is_err());
        assert!(CockpitModuleConfig::from_csv("   ").is_err());
        assert!(CockpitModuleConfig::from_csv("machines,").is_err());
        assert!(CockpitModuleConfig::from_csv(",machines").is_err());
        assert!(CockpitModuleConfig::from_csv("machines,bogus").is_err());
    }

    #[test]
    fn module_config_disable_guard_ensure_active_next_and_hotkeys() {
        let mut cfg = CockpitModuleConfig::default();

        // Default next_enabled skips disabled Egglog: Cairn -> Editor -> Machines!
        assert_eq!(cfg.next_enabled(CockpitTab::Cairn), CockpitTab::Editor);
        assert_eq!(cfg.next_enabled(CockpitTab::Editor), CockpitTab::Machines);
        assert_eq!(cfg.next_enabled(CockpitTab::Machines), CockpitTab::Claims);
        assert_eq!(cfg.next_enabled(CockpitTab::Egglog), CockpitTab::Machines);

        // Default hotkeys map 1..=7 and return None for 0 and 8.
        assert_eq!(cfg.tab_for_hotkey(0), None);
        assert_eq!(cfg.tab_for_hotkey(1), Some(CockpitTab::Machines));
        assert_eq!(cfg.tab_for_hotkey(2), Some(CockpitTab::Claims));
        assert_eq!(cfg.tab_for_hotkey(3), Some(CockpitTab::Work));
        assert_eq!(cfg.tab_for_hotkey(4), Some(CockpitTab::MergeQueue));
        assert_eq!(cfg.tab_for_hotkey(5), Some(CockpitTab::Panes));
        assert_eq!(cfg.tab_for_hotkey(6), Some(CockpitTab::Cairn));
        assert_eq!(cfg.tab_for_hotkey(7), Some(CockpitTab::Editor));
        assert_eq!(cfg.tab_for_hotkey(8), None);

        // Enabling Egglog makes hotkey 8 resolve to Egglog and Editor -> Egglog -> Machines.
        assert!(cfg.toggle(CockpitTab::Egglog));
        assert!(cfg.is_enabled(CockpitTab::Egglog));
        assert_eq!(cfg.tab_for_hotkey(8), Some(CockpitTab::Egglog));
        assert_eq!(cfg.next_enabled(CockpitTab::Editor), CockpitTab::Egglog);
        assert_eq!(cfg.next_enabled(CockpitTab::Egglog), CockpitTab::Machines);

        // Disabling active tab falls back cleanly via ensure_active_tab.
        assert!(cfg.disable(CockpitTab::Egglog));
        assert!(!cfg.disable(CockpitTab::Egglog)); // already disabled
        assert_eq!(
            cfg.ensure_active_tab(CockpitTab::Egglog),
            CockpitTab::Machines
        );

        // Disable down to a single module and verify the last remaining module cannot be disabled.
        let mut single =
            CockpitModuleConfig::from_csv("panes,work").unwrap_or_else(|_| unreachable!());
        assert_eq!(single.tab_for_hotkey(1), Some(CockpitTab::Work));
        assert_eq!(single.tab_for_hotkey(2), Some(CockpitTab::Panes));
        assert_eq!(single.tab_for_hotkey(3), None);
        assert!(single.disable(CockpitTab::Work));
        assert_eq!(single.enabled_tabs(), &[CockpitTab::Panes]);
        assert_eq!(
            single.ensure_active_tab(CockpitTab::Work),
            CockpitTab::Panes
        );
        assert_eq!(single.next_enabled(CockpitTab::Panes), CockpitTab::Panes);
        // Refuses to disable the last remaining module.
        assert!(!single.disable(CockpitTab::Panes));
        assert!(!single.toggle(CockpitTab::Panes));
        assert_eq!(single.enabled_tabs(), &[CockpitTab::Panes]);
    }

    #[test]
    fn cli_arg_parsing_and_launch_module_resolution() {
        // Explicit --modules + --enable-module + --disable-module.
        let args = parse_cli_args([
            "--url",
            "https://kiln.blr.dev/",
            "--modules",
            "machines,work,cairn",
            "--enable-module",
            "egglog",
            "--disable-module=cairn",
        ])
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(args.url_override.as_deref(), Some("https://kiln.blr.dev"));
        let (mods, tab) =
            resolve_launch_modules(None, None, &args).unwrap_or_else(|_| unreachable!());
        assert_eq!(
            mods.enabled_tabs(),
            &[CockpitTab::Machines, CockpitTab::Work, CockpitTab::Egglog]
        );
        assert_eq!(tab, CockpitTab::Machines);

        // Explicit --view egglog automatically enables Egglog even from defaults.
        let egg_args = parse_cli_args(["--view", "egglog"]).unwrap_or_else(|_| unreachable!());
        let (egg_mods, egg_tab) =
            resolve_launch_modules(None, None, &egg_args).unwrap_or_else(|_| unreachable!());
        assert!(egg_mods.is_enabled(CockpitTab::Egglog));
        assert_eq!(egg_tab, CockpitTab::Egglog);

        // Env KILN_COCKPIT_MODULES overrides persisted config, and CLI overrides env.
        let persisted =
            CockpitModuleConfig::from_csv("machines").unwrap_or_else(|_| unreachable!());
        let empty_cli = LaunchArgs::default();
        let (env_mods, env_tab) =
            resolve_launch_modules(Some(persisted.clone()), Some("work,panes"), &empty_cli)
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(
            env_mods.enabled_tabs(),
            &[CockpitTab::Work, CockpitTab::Panes]
        );
        assert_eq!(env_tab, CockpitTab::Work);

        // Persisted config applies when env and CLI overrides are absent.
        let (persisted_mods, persisted_tab) =
            resolve_launch_modules(Some(persisted), None, &empty_cli)
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(persisted_mods.enabled_tabs(), &[CockpitTab::Machines]);
        assert_eq!(persisted_tab, CockpitTab::Machines);

        // Negative CLI parsing cases.
        assert!(parse_cli_args(["--modules", ""]).is_err());
        assert!(parse_cli_args(["--modules", "unknown"]).is_err());
        assert!(parse_cli_args(["--enable-module"]).is_err());
        assert!(parse_cli_args(["--disable-module", "nope"]).is_err());
        assert!(parse_cli_args(["--view", "nope"]).is_err());
        assert!(parse_cli_args(["--url", ""]).is_err());
        assert!(parse_cli_args(["--unknown-flag"]).is_err());
    }

    #[test]
    fn module_config_json_serde_round_trip_and_config_path() {
        let mut cfg = CockpitModuleConfig::default();
        cfg.enable(CockpitTab::Egglog);
        assert!(cfg.disable(CockpitTab::Claims));

        let json = cfg.to_json_pretty().unwrap_or_else(|_| unreachable!());
        let decoded = CockpitModuleConfig::from_json(&json).unwrap_or_else(|_| unreachable!());
        assert_eq!(decoded, cfg);

        // Non-canonical / duplicate JSON input is normalized cleanly.
        let messy = r#"{"enabled":["cairn","machines","cairn"]}"#;
        let normalized = CockpitModuleConfig::from_json(messy).unwrap_or_else(|_| unreachable!());
        assert_eq!(
            normalized.enabled_tabs(),
            &[CockpitTab::Machines, CockpitTab::Cairn]
        );

        // Empty or invalid JSON rejected cleanly.
        assert!(CockpitModuleConfig::from_json(r#"{"enabled":[]}"#).is_err());
        assert!(CockpitModuleConfig::from_json(r#"{"enabled":["bogus"]}"#).is_err());
        assert!(CockpitModuleConfig::from_json("not json").is_err());

        // Persistent config path resolution respects XDG_CONFIG_HOME over HOME.
        assert_eq!(
            resolve_module_config_path(Some("/tmp/xdg"), Some("/home/alice")),
            Some(std::path::PathBuf::from(
                "/tmp/xdg/kiln-cockpit/modules.json"
            ))
        );
        assert_eq!(
            resolve_module_config_path(Some("   "), Some("/home/alice")),
            Some(std::path::PathBuf::from(
                "/home/alice/.config/kiln-cockpit/modules.json"
            ))
        );
        assert_eq!(resolve_module_config_path(None, None), None);
    }

    #[test]
    fn parses_rich_and_legacy_merge_train_status_with_policy_preview_events_and_bisect() {
        let rich_json = serde_json::json!({
            "schema_version": 1,
            "repository": "onixresearch/kiln",
            "target_branch": "dev",
            "target_base_sha": "a1b2c3d4e5f60000",
            "paused": false,
            "active_batch": {
                "batch_id": "mtb-9f12c0",
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "base_sha": "a1b2c3d4e5f60000",
                "entries": [
                    {
                        "pr_number": 401,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "1111222233334444",
                        "change_id": "chg-401",
                        "author": "britton",
                        "reviewed": true,
                        "last_green_ms": 20_000_000,
                        "enqueued_at_ms": 20_100_000,
                        "touched_paths": ["crates/kiln-fleet/src/api.rs", "Cargo.lock"],
                        "fifo_skips": 0
                    }
                ],
                "planned_at_ms": 20_200_000,
                "is_bisect_probe": true,
                "conflict_iterations": 2
            },
            "bisect": {
                "root_batch_id": "mtb-81a0",
                "base_sha": "a1b2c3d4e5f60000",
                "phase": {
                    "kind": "pair_probe_second",
                    "first": {
                        "pr_number": 398,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "aaaabbbbccccdddd",
                        "change_id": null,
                        "author": "bob",
                        "reviewed": true,
                        "last_green_ms": 20_000_000,
                        "enqueued_at_ms": 20_000_100,
                        "touched_paths": ["src/a.rs"],
                        "fifo_skips": 0
                    },
                    "first_landed_sha": "e4d1c2b3a4f50000",
                    "first_completed_at_ms": 20_300_000,
                    "first_conflict_iterations": 1,
                    "second": {
                        "pr_number": 399,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "bbbbccccddddeeee",
                        "change_id": null,
                        "author": "carol",
                        "reviewed": true,
                        "last_green_ms": 20_000_000,
                        "enqueued_at_ms": 20_000_200,
                        "touched_paths": ["src/b.rs"],
                        "fifo_skips": 0
                    }
                },
                "deferred": [
                    {
                        "pr_number": 400,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "ccccddddeeeeffff",
                        "change_id": null,
                        "author": "dave",
                        "reviewed": true,
                        "last_green_ms": 20_000_000,
                        "enqueued_at_ms": 20_000_300,
                        "touched_paths": ["src/c.rs"],
                        "fifo_skips": 0
                    }
                ]
            },
            "queue": [
                {
                    "position": 1,
                    "entry": {
                        "pr_number": 406,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "dddd000011112222",
                        "change_id": "chg-406",
                        "author": "bob",
                        "reviewed": true,
                        "last_green_ms": 22_000_000,
                        "enqueued_at_ms": 22_100_000,
                        "touched_paths": ["crates/kiln-fleet/src/api.rs", "Cargo.lock", "generated/schema.json"],
                        "fifo_skips": 0
                    }
                },
                {
                    "position": 2,
                    "entry": {
                        "pr_number": 407,
                        "repository": "onixresearch/kiln",
                        "target_branch": "dev",
                        "head_sha": "eeee000011112222",
                        "change_id": "chg-407",
                        "author": "alice",
                        "reviewed": true,
                        "last_green_ms": 15_000_000,
                        "enqueued_at_ms": 22_200_000,
                        "touched_paths": ["crates/kiln-fleet/src/api.rs", "Cargo.lock", "pnpm-lock.yaml"],
                        "fifo_skips": 3
                    }
                }
            ],
            "metrics": {
                "enqueued_total": 12,
                "landed_total": 8,
                "auto_dequeued_sync_total": 1,
                "mechanical_autofix_total": 4,
                "logic_kickback_total": 1,
                "batch_ci_runs_total": 10,
                "bisect_ejected_total": 2,
                "interacting_pair_ejected_total": 1,
                "target_drift_invalidations_total": 1,
                "total_wait_ms": 480_000,
                "conflict_iterations_total": 5,
                "conflict_aware_reorders_total": 7
            },
            "policy": {
                "grouping_mode": "conflict_aware",
                "max_batch_size": 4,
                "batch_wait_ms": 1_800_000,
                "green_window_ms": 28_800_000,
                "max_conflict_iterations": 3,
                "max_fifo_skips": 3,
                "allowlist_rules_count": 3,
                "allowlist_rules": [
                    { "matcher": { "kind": "exact", "pattern": "Cargo.lock" }, "regenerator_id": "cargo-lock" },
                    { "matcher": { "kind": "glob_suffix", "pattern": "*.yaml" }, "regenerator_id": "yaml-lock" },
                    { "matcher": { "kind": "prefix", "pattern": "generated/" }, "regenerator_id": "codegen" }
                ]
            },
            "next_batch_preview": {
                "planned_prs": [406],
                "skipped_prs": [
                    {
                        "pr_number": 407,
                        "overlapping_paths": ["crates/kiln-fleet/src/api.rs"],
                        "overlapping_prs": [406],
                        "fifo_skips": 3,
                        "is_barrier": true
                    }
                ],
                "barrier_pr": 407,
                "wait_remaining_ms": 700_000,
                "flush_ready": false
            },
            "recent_events": [
                {
                    "schema_version": 1,
                    "kind": "batch_planned",
                    "repository": "onixresearch/kiln",
                    "target_branch": "dev",
                    "timestamp_ms": 20_200_000,
                    "batch_id": "mtb-9f12c0",
                    "pr_numbers": [401],
                    "conflicts": [{ "path": "Cargo.lock", "line": 42 }],
                    "actor": "alice",
                    "details": "planned batch"
                }
            ]
        });

        let parsed = parse_merge_train_status_json(&rich_json).unwrap_or_else(|| unreachable!());
        assert_eq!(parsed.metrics.conflict_aware_reorders_total, 7);
        assert_eq!(
            parsed.active_batch.as_ref().map(|b| b.conflict_iterations),
            Some(2)
        );
        assert!(matches!(
            parsed.bisect.as_ref().map(|b| &b.phase),
            Some(MergeTrainBisectPhaseView::PairProbeSecond {
                first_landed_sha,
                ..
            }) if first_landed_sha == "e4d1c2b3a4f50000"
        ));
        assert_eq!(parsed.bisect.as_ref().map(|b| b.deferred.len()), Some(1));
        assert_eq!(
            parsed.policy.as_ref().map(|p| p.allowlist_rules.len()),
            Some(3)
        );
        assert_eq!(
            parsed
                .next_batch_preview
                .as_ref()
                .and_then(|p| p.barrier_pr),
            Some(407)
        );
        assert_eq!(parsed.recent_events.len(), 1);
        assert_eq!(format_merge_queue_sidebar_badge(Some(&parsed)), "BISECT");

        // Unified projection includes active_batch (401) + bisect (398, 399) + deferred (400) + queued (406, 407).
        let rows = project_merge_queue_rows(&parsed);
        assert_eq!(rows.len(), 6);
        let pr401 = rows
            .iter()
            .find(|r| r.entry.pr_number == 401)
            .unwrap_or_else(|| unreachable!());
        assert!(pr401.will_unwind_on_eject);
        assert_eq!(pr401.kind, MergeQueueRowKind::Bisecting);
        let pr400 = rows
            .iter()
            .find(|r| r.entry.pr_number == 400)
            .unwrap_or_else(|| unreachable!());
        assert!(pr400.will_unwind_on_eject);
        assert_eq!(pr400.kind, MergeQueueRowKind::Deferred);
        let pr407 = rows
            .iter()
            .find(|r| r.entry.pr_number == 407)
            .unwrap_or_else(|| unreachable!());
        assert!(!pr407.will_unwind_on_eject);
        assert!(pr407.is_barrier);
        assert_eq!(pr407.kind, MergeQueueRowKind::Barrier);
        assert_eq!(pr407.entry.fifo_skips, 3);

        // Path overlap & mechanical allowlist classification.
        let allowlist = &parsed
            .policy
            .as_ref()
            .unwrap_or_else(|| unreachable!())
            .allowlist_rules;
        let path_info =
            classify_pr_touched_paths(407, &pr407.entry.touched_paths, &rows, allowlist);
        assert_eq!(path_info.len(), 3);
        let api_info = path_info.first().unwrap_or_else(|| unreachable!());
        assert_eq!(api_info.autofix_regenerator, None);
        assert_eq!(api_info.overlapping_prs, vec![401, 406]);
        let lock_info = path_info.get(1).unwrap_or_else(|| unreachable!());
        assert_eq!(lock_info.autofix_regenerator.as_deref(), Some("cargo-lock"));
        assert!(lock_info.overlapping_prs.is_empty());
        let yaml_info = path_info.get(2).unwrap_or_else(|| unreachable!());
        assert_eq!(yaml_info.autofix_regenerator.as_deref(), Some("yaml-lock"));
        let pr406 = rows
            .iter()
            .find(|r| r.entry.pr_number == 406)
            .unwrap_or_else(|| unreachable!());
        let pr406_paths =
            classify_pr_touched_paths(406, &pr406.entry.touched_paths, &rows, allowlist);
        assert_eq!(
            pr406_paths
                .get(2)
                .and_then(|i| i.autofix_regenerator.as_deref()),
            Some("codegen")
        );

        // Backward-compatible legacy JSON without policy / next_batch_preview / recent_events / touched_paths / fifo_skips.
        let legacy_json = serde_json::json!({
            "schema_version": 1,
            "repository": "onixresearch/kiln",
            "target_branch": "dev",
            "paused": false,
            "active_batch": {
                "batch_id": "mtb-legacy",
                "entries": [{ "pr_number": 501, "head_sha": "abcdef12", "author": "alice" }]
            },
            "queue": [],
            "metrics": { "landed_total": 3 }
        });
        let legacy = parse_merge_train_status_json(&legacy_json).unwrap_or_else(|| unreachable!());
        assert!(legacy.policy.is_none());
        assert!(legacy.next_batch_preview.is_none());
        assert!(legacy.recent_events.is_empty());
        // Unified rows MUST NOT be empty when active_batch has PRs even if queue is empty!
        let legacy_rows = project_merge_queue_rows(&legacy);
        assert_eq!(legacy_rows.len(), 1);
        assert_eq!(legacy_rows.first().map(|r| r.entry.pr_number), Some(501));
        assert_eq!(format_merge_queue_sidebar_badge(Some(&legacy)), "1+0");

        // Embedded merge_train inside /v1/snapshot JSON parses cleanly.
        let snap_raw = serde_json::json!({
            "machines": [],
            "claims": [],
            "work": [],
            "attempts": [],
            "merge_train": rich_json,
        })
        .to_string();
        let snap = parse_snapshot_json(&snap_raw, 25_000_000).unwrap_or_else(|| unreachable!());
        assert_eq!(
            snap.merge_train
                .as_ref()
                .map(|m| m.metrics.conflict_aware_reorders_total),
            Some(7)
        );
    }

    #[test]
    fn green_freshness_thresholds_actor_resolution_and_merge_train_validators() {
        let now_ms = 28_800_000; // 8h
        let window = DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS;

        // 5h remaining -> Success
        let fresh = compute_green_freshness(now_ms - 3 * 3_600_000, now_ms, window);
        assert_eq!(fresh.tone, SignalTone::Success);
        assert!(!fresh.expired);
        assert!(fresh.bar_pct < 75.0);

        // 1h remaining (<2h) -> Warning
        let warn = compute_green_freshness(now_ms - 7 * 3_600_000, now_ms, window);
        assert_eq!(warn.tone, SignalTone::Warning);
        assert!(!warn.expired);
        assert!(warn.bar_pct >= 75.0 && warn.bar_pct < 90.0);

        // 15m remaining (<30m) -> Danger
        let danger = compute_green_freshness(now_ms - (8 * 3_600_000 - 900_000), now_ms, window);
        assert_eq!(danger.tone, SignalTone::Danger);
        assert!(!danger.expired);
        assert!(danger.bar_pct >= 90.0);

        // Expired (0 or past 8h) -> Danger + expired
        let stale = compute_green_freshness(0, now_ms, window);
        assert_eq!(stale.tone, SignalTone::Danger);
        assert!(stale.expired);

        // Actor resolution from whoami (no hardcoded user).
        assert_eq!(resolve_actor_label(None), None);
        let whoami = CallerWhoamiDto {
            principal: "alice-operator".to_owned(),
            machine: "aspen3".to_owned(),
            user_login: Some("alice".to_owned()),
            token_id: Some("tok-1".to_owned()),
            role: TokenRole::Admin,
            allowed_repos: vec!["*".to_owned()],
            can_mutate_work: true,
            can_write_cairn: true,
            can_manage_projects: true,
            can_control_panes: true,
            is_admin: true,
        };
        assert_eq!(
            resolve_actor_label(Some(&whoami)).as_deref(),
            Some("alice-operator")
        );

        // Tier-3 dequeue reason & dev-only enqueue guard.
        assert!(normalize_merge_train_dequeue_reason("   ").is_err());
        assert_eq!(
            normalize_merge_train_dequeue_reason("  flaky test  ")
                .ok()
                .as_deref(),
            Some("flaky test")
        );
        assert_eq!(
            build_merge_train_flush_request(Some("alice-operator"))
                .actor
                .as_deref(),
            Some("alice-operator")
        );
        assert!(build_merge_train_reorder_payload(407, 1, Some("alice")).is_ok());
        assert!(build_merge_train_reorder_payload(407, 0, Some("alice")).is_err());

        let mut form = MergeTrainEnqueueForm {
            pr_number: "412".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "main".to_owned(),
            head_sha: "deadbeef1234".to_owned(),
            change_id: String::new(),
            author: "alice".to_owned(),
            reviewed: true,
            touched_paths: "src/lib.rs, Cargo.lock".to_owned(),
        };
        let auth = test_peer_admin_auth();
        let mt = MergeTrainStatusView {
            repository: Some("onixresearch/kiln".to_owned()),
            target_branch: "dev".to_owned(),
            ..MergeTrainStatusView::default()
        };
        // Forbidden main branch rejected.
        assert!(
            validate_merge_train_enqueue_form(&auth, Some(&mt), &form, Some("alice"), 10_000)
                .is_err()
        );
        form.target_branch = "dev".to_owned();
        let ok_mut =
            validate_merge_train_enqueue_form(&auth, Some(&mt), &form, Some("alice"), 10_000)
                .unwrap_or_else(|_| unreachable!());
        assert!(matches!(
            ok_mut,
            PendingMutation::MergeTrainEnqueue {
                ref witness,
                ref touched_paths,
                ..
            } if witness.as_inner().pr_number == 412
                && touched_paths == &vec!["src/lib.rs".to_owned(), "Cargo.lock".to_owned()]
        ));
    }

    #[test]
    fn projects_sync_cairns_response_parsing_and_notice() {
        // Request builder: all projects vs scoped repository + invalid repo rejected.
        let req_all =
            build_projects_sync_cairns_request(None, false).unwrap_or_else(|_| unreachable!());
        assert_eq!(req_all.repository, None);
        assert!(!req_all.include_incomplete);
        let req_scoped = build_projects_sync_cairns_request(Some("  OnixResearch/kiln "), true)
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(req_scoped.repository.as_deref(), Some("onixresearch/kiln"));
        assert!(req_scoped.include_incomplete);
        assert!(build_projects_sync_cairns_request(Some("invalid repo"), false).is_err());

        // Response parsing: valid payload.
        let raw = serde_json::json!({
            "summaries": [
                {
                    "repository": "onixresearch/kiln",
                    "imported": ["add-slurm-dag", "sync-cairns"],
                    "skipped": ["already-tracked"],
                    "failed": [],
                    "total_scanned": 3,
                    "imported_at_ms": 1_700_000_000_000u64
                }
            ],
            "total_imported": 2,
            "total_skipped": 1,
            "total_failed": 0
        });
        let parsed =
            parse_projects_sync_cairns_response_json(&raw).unwrap_or_else(|| unreachable!());
        assert_eq!(parsed.total_imported, 2);
        assert_eq!(parsed.total_skipped, 1);
        assert_eq!(parsed.total_failed, 0);
        assert_eq!(parsed.summaries.len(), 1);
        assert_eq!(
            format_projects_sync_cairns_notice(&parsed),
            "Synced Cairns: +2 imported, 1 skipped"
        );

        let mut with_failures = parsed;
        with_failures.total_failed = 1;
        assert_eq!(
            format_projects_sync_cairns_notice(&with_failures),
            "Synced Cairns: +2 imported, 1 skipped, 1 failed"
        );

        // Negative: non-object or missing required counters rejected.
        assert!(parse_projects_sync_cairns_response_json(&serde_json::json!([])).is_none());
        assert!(
            parse_projects_sync_cairns_response_json(&serde_json::json!({ "summaries": [] }))
                .is_none()
        );
    }

    #[test]
    fn slurm_cairn_dag_response_parsing_and_form_validation() {
        // Response parsing: multi-node wave with job IDs, afterok dependency expression, and skipped node.
        let wave_json = serde_json::json!({
            "wave_id": "wave-20261201-01",
            "repository": "onixresearch/kiln",
            "agent_kind": "omp",
            "partition": "batch",
            "dry_run": false,
            "submitted_count": 2,
            "skipped_count": 1,
            "nodes": [
                {
                    "change_id": "base-schema",
                    "stage": "ready",
                    "depends_on": [],
                    "slurm_job_id": "1042",
                    "correlation_id": "kiln-dag-1042",
                    "dependency_expr": null,
                    "skipped_reason": null
                },
                {
                    "change_id": "cockpit-ui",
                    "stage": "ready",
                    "depends_on": ["base-schema"],
                    "slurm_job_id": "1043",
                    "correlation_id": "kiln-dag-1043",
                    "dependency_expr": "afterok:1042",
                    "skipped_reason": null
                },
                {
                    "change_id": "draft-idea",
                    "stage": "proposal",
                    "depends_on": [],
                    "slurm_job_id": null,
                    "correlation_id": null,
                    "dependency_expr": null,
                    "skipped_reason": "not ready"
                }
            ]
        });
        let wave = parse_slurm_cairn_dag_launch_response_json(&wave_json)
            .unwrap_or_else(|| unreachable!());
        assert_eq!(wave.wave_id, "wave-20261201-01");
        assert_eq!(wave.submitted_count, 2);
        assert_eq!(wave.skipped_count, 1);
        assert_eq!(wave.nodes.len(), 3);
        assert_eq!(
            wave.nodes.get(1).and_then(|n| n.dependency_expr.as_deref()),
            Some("afterok:1042")
        );
        assert_eq!(
            wave.nodes.get(1).and_then(|n| n.slurm_job_id.as_deref()),
            Some("1043")
        );
        assert_eq!(
            format_slurm_cairn_dag_launch_notice(&wave),
            "Launched Slurm DAG wave-20261201-01 on onixresearch/kiln (omp/batch): 2 submitted, 1 skipped"
        );
        let mut dry_wave = wave;
        dry_wave.dry_run = true;
        assert_eq!(
            format_slurm_cairn_dag_launch_notice(&dry_wave),
            "Slurm DAG dry-run wave-20261201-01 on onixresearch/kiln (omp/batch): 2 planned, 1 skipped"
        );
        // Live server dry-run reports submitted_count: 0 with non-skipped nodes.
        dry_wave.submitted_count = 0;
        assert_eq!(slurm_cairn_dag_planned_count(&dry_wave), 2);
        assert_eq!(
            format_slurm_cairn_dag_launch_notice(&dry_wave),
            "Slurm DAG dry-run wave-20261201-01 on onixresearch/kiln (omp/batch): 2 planned, 1 skipped"
        );

        // Cairn change extraction from work items (positive & negative).
        let cairn_work = WorkRow {
            priority: 50,
            repository: "onixresearch/noble-lang".to_owned(),
            title: "cairn:live-reference-lifetimes".to_owned(),
            blocked: false,
            interactive: false,
            ..WorkRow::default()
        };
        assert_eq!(
            extract_cairn_change_id_from_work(&cairn_work, None).as_deref(),
            Some("live-reference-lifetimes")
        );
        let non_cairn_work = WorkRow {
            priority: 80,
            repository: "onixresearch/kiln".to_owned(),
            title: "Fix flaky unit test".to_owned(),
            blocked: false,
            interactive: true,
            ..WorkRow::default()
        };
        assert_eq!(
            extract_cairn_change_id_from_work(&non_cairn_work, None),
            None
        );
        let bad_cairn_work = WorkRow {
            priority: 50,
            repository: "onixresearch/kiln".to_owned(),
            title: "cairn:../escape".to_owned(),
            blocked: false,
            interactive: false,
            ..WorkRow::default()
        };
        assert_eq!(
            extract_cairn_change_id_from_work(&bad_cairn_work, None),
            None
        );

        // Negative response payloads rejected.
        assert!(parse_slurm_cairn_dag_launch_response_json(&serde_json::json!(null)).is_none());
        assert!(
            parse_slurm_cairn_dag_launch_response_json(&serde_json::json!({ "wave_id": "w1" }))
                .is_none()
        );

        // Form validation: empty repository rejected.
        let empty_form = SlurmCairnDagForm::default();
        assert!(build_slurm_cairn_dag_launch_request(&empty_form).is_err());

        // Negative: invalid repository, agent, partition, cpus, and root_change_id rejected.
        let mut bad_agent = SlurmCairnDagForm {
            repository: "onixresearch/kiln".to_owned(),
            agent_kind: "unknown-agent".to_owned(),
            ..SlurmCairnDagForm::default()
        };
        assert!(build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
        bad_agent.agent_kind = "claude".to_owned();
        bad_agent.partition = "bad partition!".to_owned();
        assert!(build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
        bad_agent.partition = "compute".to_owned();
        bad_agent.cpus = "0".to_owned();
        assert!(build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
        bad_agent.cpus = "999".to_owned();
        assert!(build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
        bad_agent.cpus = "8".to_owned();
        bad_agent.root_change_id = Some("../escape".to_owned());
        assert!(build_slurm_cairn_dag_launch_request(&bad_agent).is_err());

        // Valid form serializes cleanly with root_change_id, agent_kind, partition, cpus, dry_run.
        let valid_form = SlurmCairnDagForm {
            repository: "OnixResearch/kiln".to_owned(),
            root_change_id: Some("cairn-slurm-dag".to_owned()),
            agent_kind: "codex".to_owned(),
            partition: "compute".to_owned(),
            cpus: "8".to_owned(),
            dry_run: true,
            last_wave: None,
        };
        let req =
            build_slurm_cairn_dag_launch_request(&valid_form).unwrap_or_else(|_| unreachable!());
        assert_eq!(req.repository, "onixresearch/kiln");
        assert_eq!(req.root_change_id.as_deref(), Some("cairn-slurm-dag"));
        assert_eq!(req.agent_kind.as_deref(), Some("codex"));
        assert_eq!(req.partition.as_deref(), Some("compute"));
        assert_eq!(req.cpus, Some(8));
        assert!(req.dry_run);
        let serialized = serde_json::to_value(&req).unwrap_or_else(|_| unreachable!());
        assert_eq!(
            serialized.get("repository").and_then(Value::as_str),
            Some("onixresearch/kiln")
        );
        assert_eq!(
            serialized.get("root_change_id").and_then(Value::as_str),
            Some("cairn-slurm-dag")
        );
        assert_eq!(
            serialized.get("agent_kind").and_then(Value::as_str),
            Some("codex")
        );
        assert_eq!(
            serialized.get("partition").and_then(Value::as_str),
            Some("compute")
        );
        assert_eq!(serialized.get("cpus").and_then(Value::as_u64), Some(8));
        assert_eq!(
            serialized.get("dry_run").and_then(Value::as_bool),
            Some(true)
        );

        // Valid form with None root_change_id omits root_change_id from JSON.
        let all_ready_form = SlurmCairnDagForm {
            repository: "onixresearch/kiln".to_owned(),
            root_change_id: None,
            agent_kind: "agy".to_owned(),
            partition: "batch".to_owned(),
            cpus: "4".to_owned(),
            dry_run: false,
            last_wave: None,
        };
        let all_req = build_slurm_cairn_dag_launch_request(&all_ready_form)
            .unwrap_or_else(|_| unreachable!());
        let all_json = serde_json::to_value(&all_req).unwrap_or_else(|_| unreachable!());
        assert!(all_json.get("root_change_id").is_none());
        assert_eq!(
            all_json.get("agent_kind").and_then(Value::as_str),
            Some("agy")
        );
        assert_eq!(
            all_json.get("partition").and_then(Value::as_str),
            Some("batch")
        );
        assert_eq!(
            all_json.get("dry_run").and_then(Value::as_bool),
            Some(false)
        );
    }

    #[test]
    fn transport_error_formatter_maps_tls_and_auth_failures_clearly() {
        let tls = format_transport_error_message(
            "GET",
            "https://britton-desktop.bison-tailor.ts.net:9443/api/fleet/snapshot",
            "invalid peer certificate: UnknownIssuer",
        );
        assert!(tls.contains("TLS certificate not trusted"));
        assert!(tls.contains(DEFAULT_REMOTE_URL));

        let unauth = format_transport_error_message(
            "POST",
            "https://kiln.blr.dev/api/fleet/work/admit",
            "status code 401",
        );
        assert!(unauth.contains("401 Unauthorized"));
        assert!(unauth.contains("KILN_FLEET_TOKEN"));

        let forbidden = format_transport_error_message(
            "POST",
            "https://kiln.blr.dev/api/fleet/dispatch/pause",
            "HTTP 403",
        );
        assert!(forbidden.contains("403 Forbidden"));

        let plain =
            format_transport_error_message("GET", "http://127.0.0.1:8095/v1/health", "refused");
        assert_eq!(plain, "GET http://127.0.0.1:8095/v1/health: refused");
    }

    #[test]
    fn maps_vt_bytes_including_space_ctrl_keys_and_nav_without_empty_text_error() {
        assert_eq!(
            map_vt_bytes_to_window_op(b"\x03"),
            Some(WindowKeyOrText::Interrupt)
        );
        assert_eq!(
            map_vt_bytes_to_window_op(b" "),
            Some(WindowKeyOrText::Keys(vec!["Space".to_owned()]))
        );
        assert_eq!(
            map_vt_bytes_to_window_op(b"\x01"),
            Some(WindowKeyOrText::Keys(vec!["C-a".to_owned()]))
        );
        assert_eq!(
            map_vt_bytes_to_window_op(b"\x1a"),
            Some(WindowKeyOrText::Keys(vec!["C-z".to_owned()]))
        );
        assert_eq!(
            map_vt_bytes_to_window_op(b"\x1b[Z"),
            Some(WindowKeyOrText::Keys(vec!["BTab".to_owned()]))
        );
        assert_eq!(
            map_vt_bytes_to_window_op(b"\x1b[3~"),
            Some(WindowKeyOrText::Keys(vec!["DC".to_owned()]))
        );
        assert_eq!(
            map_vt_bytes_to_window_op(b"\x1b[2~"),
            Some(WindowKeyOrText::Keys(vec!["IC".to_owned()]))
        );
        assert_eq!(
            map_vt_bytes_to_window_op(b"hello"),
            Some(WindowKeyOrText::SendText("hello".to_owned()))
        );
        // Invalid UTF-8 or empty bytes return None cleanly.
        assert_eq!(map_vt_bytes_to_window_op(b""), None);
        assert_eq!(map_vt_bytes_to_window_op(&[0xff, 0xfe]), None);
    }

    #[test]
    fn merges_active_and_archived_cairn_changes_deduplicating_by_repo_and_id() {
        let active = vec![CairnChangeSummaryView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "active-one".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            ..CairnChangeSummaryView::default()
        }];
        let archived = vec![
            CairnChangeSummaryView {
                repository: "onixresearch/kiln".to_owned(),
                change_id: "active-one".to_owned(),
                stage: "archived".to_owned(),
                archived: true,
                ..CairnChangeSummaryView::default()
            },
            CairnChangeSummaryView {
                repository: "onixresearch/kiln".to_owned(),
                change_id: "old-archived".to_owned(),
                stage: "archived".to_owned(),
                archived: true,
                ..CairnChangeSummaryView::default()
            },
        ];
        let merged = merge_active_and_archived_cairn_changes(active, &archived);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged.first().map(|c| c.stage.as_str()), Some("ready"));
        assert_eq!(
            merged.get(1).map(|c| c.change_id.as_str()),
            Some("old-archived")
        );
    }

    #[test]
    fn machine_scheduling_delta_keeps_draining_synced_with_pause_and_resume() {
        let mut snap = CockpitSnapshot {
            machines: vec![MachineRow {
                name: "aspen3".to_owned(),
                health: "available".to_owned(),
                draining: false,
                pause_reason: None,
                ..MachineRow::default()
            }],
            head_rv: 10,
            ..CockpitSnapshot::default()
        };
        let pause_batch = WatchPollBatch {
            head_rv: 11,
            bookmark_rv: 11,
            events: vec![WatchEventFrame {
                rv: 11,
                kind: "modified".to_owned(),
                resource: "machine_scheduling".to_owned(),
                key: "aspen3".to_owned(),
                payload_json: Some(
                    r#"{"Paused":{"reason":"kernel upgrade","since_ms":1,"drain_deadline_ms":2}}"#
                        .to_owned(),
                ),
            }],
            resync_required: false,
        };
        let _ = apply_watch_batch(&mut snap, 10, &pause_batch, 1_000);
        assert_eq!(
            snap.machines
                .first()
                .and_then(|m| m.pause_reason.as_deref()),
            Some("kernel upgrade")
        );
        assert_eq!(snap.machines.first().map(|m| m.draining), Some(true));

        let resume_batch = WatchPollBatch {
            head_rv: 12,
            bookmark_rv: 12,
            events: vec![WatchEventFrame {
                rv: 12,
                kind: "modified".to_owned(),
                resource: "machine_scheduling".to_owned(),
                key: "aspen3".to_owned(),
                payload_json: Some("\"Active\"".to_owned()),
            }],
            resync_required: false,
        };
        let _ = apply_watch_batch(&mut snap, 11, &resume_batch, 2_000);
        assert_eq!(
            snap.machines
                .first()
                .and_then(|m| m.pause_reason.as_deref()),
            None
        );
        assert_eq!(snap.machines.first().map(|m| m.draining), Some(false));
    }

    #[test]
    fn claim_renew_minutes_respects_hardened_whole_machine_30m_cap() {
        assert_eq!(
            claim_renew_minutes_for_scope("britton-desktop system"),
            CLAIM_WHOLE_MACHINE_RENEW_MINUTES
        );
        assert_eq!(
            claim_renew_minutes_for_scope("aspen3 SYSTEM"),
            CLAIM_WHOLE_MACHINE_RENEW_MINUTES
        );
        assert_eq!(
            claim_renew_minutes_for_scope("britton-desktop /nix/var/nix/profiles/mlx-fast"),
            CLAIM_RENEW_MINUTES
        );
        assert_eq!(
            claim_renew_minutes_for_scope("onixresearch/kiln ."),
            CLAIM_RENEW_MINUTES
        );
        assert_eq!(
            claim_renew_minutes_for_scope("onixresearch/kiln system"),
            CLAIM_RENEW_MINUTES
        );
        let auth = test_peer_admin_auth();
        let valid_claim_id = "0123456789abcdef".repeat(4);
        let renew_witness = prove_claim_renew(
            &auth,
            &valid_claim_id,
            4,
            true,
            Some(10_000),
            1_000,
            Some("britton-desktop"),
        )
        .unwrap_or_else(|_| unreachable!());
        let summary = PendingMutation::RenewClaim {
            witness: renew_witness,
            scope: "britton-desktop system".to_owned(),
        }
        .summary();
        assert!(summary.contains("+30m"), "got {summary}");
        // Parsed live whole-machine scopes (`aspen3 .`, `aspen3 whole`, bare `aspen3`) also enforce 30m cap.
        assert_eq!(
            claim_renew_minutes_for_scope("aspen3 ."),
            CLAIM_WHOLE_MACHINE_RENEW_MINUTES
        );
        assert_eq!(
            claim_renew_minutes_for_scope("aspen3 whole"),
            CLAIM_WHOLE_MACHINE_RENEW_MINUTES
        );
        assert_eq!(
            claim_renew_minutes_for_scope("aspen3"),
            CLAIM_WHOLE_MACHINE_RENEW_MINUTES
        );
    }

    #[test]
    fn pass2_url_normalization_origin_api_prefix_and_server_error_extraction() {
        assert_eq!(
            normalize_base_url(" https://kiln.blr.dev/// "),
            "https://kiln.blr.dev"
        );
        assert_eq!(
            extract_origin("https://kiln.blr.dev/api/fleet/"),
            "https://kiln.blr.dev"
        );
        assert_eq!(
            extract_origin("http://127.0.0.1:8095/"),
            "http://127.0.0.1:8095"
        );
        assert_eq!(extract_origin("http://[::1]:8095/v1"), "http://[::1]:8095");

        // Loopback host authorities select /v1; subdomains/queries containing loopback tokens stay /api/fleet.
        assert_eq!(api_prefix("http://127.0.0.1:8095"), "/v1");
        assert_eq!(api_prefix("http://127.0.0.1:8095/"), "/v1");
        assert_eq!(api_prefix("http://localhost:8095"), "/v1");
        assert_eq!(api_prefix("http://[::1]:8095"), "/v1");
        assert_eq!(api_prefix("https://kiln.blr.dev"), "/api/fleet");
        assert_eq!(api_prefix("https://localhost.example.com"), "/api/fleet");
        assert_eq!(
            api_prefix("https://kiln.blr.dev/?next=127.0.0.1"),
            "/api/fleet"
        );

        // Server JSON error extraction (`{"error": "...", "code": "..."}`) + 401/403 guidance + sanitization.
        assert_eq!(
            extract_server_error_detail(
                r#"{"error":"pause reason is required","code":"fleet_body"}"#
            ),
            Some("pause reason is required [fleet_body]".to_owned())
        );
        assert_eq!(
            extract_server_error_detail(r#"{"error":"unauthorized"}"#),
            Some("unauthorized".to_owned())
        );
        assert_eq!(
            extract_server_error_detail("bad\x1b[31m\nplain"),
            Some("bad[31mplain".to_owned())
        );
        assert_eq!(extract_server_error_detail("   "), None);

        let err_400 = format_http_status_error(
            "POST",
            "http://127.0.0.1:8095/v1/machines/aspen3/pause",
            400,
            r#"{"error":"pause reason is required","code":"fleet_body"}"#,
        );
        assert!(err_400.contains("HTTP 400"));
        assert!(err_400.contains("pause reason is required [fleet_body]"));

        let err_401 = format_http_status_error(
            "GET",
            "https://kiln.blr.dev/api/fleet/snapshot",
            401,
            r#"{"error":"unauthorized"}"#,
        );
        assert!(err_401.contains("HTTP 401"));
        assert!(err_401.contains("KILN_FLEET_TOKEN"));

        let err_403 = format_http_status_error(
            "POST",
            "https://kiln.blr.dev/api/fleet/dispatch/pause",
            403,
            r#"{"error":"operator role required","code":"fleet_operator"}"#,
        );
        assert!(err_403.contains("HTTP 403"));
        assert!(err_403.contains("operator role required [fleet_operator]"));
    }

    #[test]
    fn pass2_typed_mutation_validators_positive_and_negative() {
        let hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

        // Drain / Pause / Resume machine
        assert!(build_drain_machine_request("aspen3", true).is_ok());
        assert!(build_drain_machine_request("../etc/passwd", true).is_err());
        assert!(build_pause_machine_request("aspen3", "kernel update").is_ok());
        assert!(build_pause_machine_request("aspen3", "   ").is_err());
        assert!(build_pause_machine_request("aspen3", "bad\nreason").is_err());
        assert!(build_pause_machine_request("BAD/HOST", "ok").is_err());
        assert!(build_resume_machine_request("aspen3").is_ok());
        assert!(build_resume_machine_request("aspen3?x=1").is_err());

        // Claims renew / release + outcome verification
        let (path, body, mins) =
            build_renew_claim_request(hex, 42, "aspen3 .").unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(path, format!("/claims/{hex}/renew"));
        assert_eq!(mins, 30);
        assert_eq!(body.get("lease_minutes").and_then(Value::as_u64), Some(30));
        assert!(build_renew_claim_request("not-hex", 1, "aspen3 .").is_err());
        assert!(build_release_claim_request(hex, 42).is_ok());
        assert!(build_release_claim_request("bad/id", 42).is_err());

        assert!(
            check_claim_mutation_outcome("renewed", &serde_json::json!({"outcome": "renewed"}))
                .is_ok()
        );
        assert!(check_claim_mutation_outcome("renewed", &serde_json::json!({"fence": 43})).is_ok());
        assert!(
            check_claim_mutation_outcome(
                "renewed",
                &serde_json::json!({"outcome": {"stale_fence": {"expected": 42, "current": 43}}})
            )
            .is_err()
        );
        assert!(
            check_claim_mutation_outcome("released", &serde_json::json!({"outcome": "not_found"}))
                .is_err()
        );

        // Finalizer / Attempt / Token / PR Approval / ReloadConfig / Remediation / ComputeScale
        assert!(build_force_clear_request("att_01", "worktree_pruned", "verified").is_ok());
        assert!(build_force_clear_request("att?bad=1", "worktree_pruned", "verified").is_err());
        assert!(build_attempt_prompt_request(hex, "check logs").is_ok());
        assert!(build_attempt_prompt_request("bad", "check logs").is_err());
        assert!(build_attempt_interrupt_request(hex).is_ok());
        assert!(build_attempt_interrupt_request("../x").is_err());
        assert!(build_revoke_token_request("tok_abc-123").is_ok());
        assert!(build_revoke_token_request("tok/bad").is_err());
        assert!(build_decide_pr_approval_request("appr_1", "cand-1", true, Some("lgtm")).is_ok());
        assert!(build_decide_pr_approval_request("appr?1", "cand-1", true, None).is_err());
        assert!(build_decide_pr_approval_request("appr_1", "   ", true, None).is_err());
        assert!(
            build_reload_config_payload(Some(&("aspen3".to_owned(), 4)), Some(true), None, false)
                .is_ok()
        );
        assert!(
            build_reload_config_payload(
                Some(&("aspen3".to_owned(), MAX_MACHINE_SLOT_CAP + 1)),
                None,
                None,
                false
            )
            .is_err()
        );
        assert!(
            build_remediate_apply_payload(
                "onixresearch/kiln",
                "main",
                "abcdef1234",
                "cand-1",
                "clippy",
                "lint failed"
            )
            .is_ok()
        );
        assert!(
            build_remediate_apply_payload("bad-repo", "main", "abcdef1", "c", "", "err").is_err()
        );
        assert!(
            build_remediate_apply_payload("onixresearch/kiln", "main", "abcdef1", "c", "", "   ")
                .is_err()
        );

        // Merge train enqueue/reorder tightened hex SHA, ident whitespace & anonymous actor checks
        assert!(
            build_merge_train_enqueue_payload(
                410,
                "onixresearch/kiln",
                "dev",
                "abcdef1234",
                Some("change-1"),
                "britton",
                true,
                Some(1_000),
                &["crates/kiln-fleet".to_owned()],
                Some("britton"),
            )
            .is_ok()
        );
        // Non-hex SHA rejected
        assert!(
            build_merge_train_enqueue_payload(
                410,
                "onixresearch/kiln",
                "dev",
                "zzzzzzz",
                None,
                "britton",
                true,
                Some(1_000),
                &[],
                Some("britton"),
            )
            .is_err()
        );
        // Whitespace in author/branch or anonymous actor rejected
        assert!(
            build_merge_train_enqueue_payload(
                410,
                "onixresearch/kiln",
                "dev branch",
                "abcdef1",
                None,
                "britton",
                true,
                Some(1_000),
                &[],
                Some("britton"),
            )
            .is_err()
        );
        assert!(build_merge_train_reorder_payload(410, 1, Some("anonymous")).is_err());

        // Slurm command arg count & byte limits
        let mut slurm_form = SlurmSubmitForm {
            partition: "batch".to_owned(),
            cpus: "4".to_owned(),
            mem_mb: "8192".to_owned(),
            gpus: "0".to_owned(),
            time_min: "30".to_owned(),
            command: "echo ok".to_owned(),
        };
        assert!(build_slurm_submit_request(&slurm_form, None).is_ok());
        slurm_form.command = vec!["arg"; MAX_SLURM_COMMAND_ARGS + 1].join(" ");
        assert!(build_slurm_submit_request(&slurm_form, None).is_err());

        // Compute scale input validation
        let good_scale = ComputeScaleInput {
            pool_id: "nix-builders",
            provider: "slurm",
            min_workers: 1,
            max_workers: 8,
            queue_depth: 4,
            active_workers: 2,
            idle_workers: 0,
            pressure_permille: 500,
        };
        assert!(validate_compute_scale_input(&good_scale).is_ok());
        let bad_scale = ComputeScaleInput {
            pool_id: "bad pool",
            ..good_scale
        };
        assert!(validate_compute_scale_input(&bad_scale).is_err());
    }

    #[test]
    fn pass5_watch_delta_all_variants_replay_cursor_ahead_malformed_and_gauge_nan_pruning() {
        // 1. Live /v1/watch?since=0 real JSON shapes: claim added/modified/deleted, machine_drift,
        //    machine_scheduling, finalizer, bookmark, 410 resync_required, 400 fleet_watch_cursor_ahead.
        let cursor_ahead_raw = r#"{"error":"cursor rv 999999 exceeds current head rv 1183","code":"fleet_watch_cursor_ahead"}"#;
        let parsed_ahead = parse_watch_poll_batch(cursor_ahead_raw);
        assert!(parsed_ahead.as_ref().is_some_and(|b| b.resync_required));

        let mut snap = CockpitSnapshot {
            machines: vec![MachineRow {
                name: "aspen3".to_owned(),
                health: "available".to_owned(),
                cpu_pct: Some(40),
                mem_pct: Some(50),
                gpu_pct: Some(10),
                ..MachineRow::default()
            }],
            head_rv: 100,
            observed_at_ms: 10_000,
            ..CockpitSnapshot::default()
        };

        // Real live claim added -> modified (released state!) -> removes live claim cleanly.
        let live_claim_add = WatchPollBatch {
            head_rv: 101,
            bookmark_rv: 101,
            events: vec![WatchEventFrame {
                rv: 101,
                kind: "added".to_owned(),
                resource: "claim".to_owned(),
                key: "a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415".to_owned(),
                payload_json: Some(
                    r#"{"identity":"a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415","scope":{"target":{"machine":"aspen3"},"path":"whole"},"holder":{"tool":"onix-deploy","host":"britton-desktop","session":"s1"},"purpose":"deploy","fence":1542,"granted_ms":1000,"expires_ms":9000,"state":"open"}"#
                        .to_owned(),
                ),
            }],
            resync_required: false,
        };
        assert_eq!(
            apply_watch_batch(&mut snap, 100, &live_claim_add, 11_000),
            DeltaApplyOutcome::Applied {
                cursor_rv: 101,
                deltas_applied: 1,
                bookmark_updated: true,
            }
        );
        assert_eq!(snap.claims.len(), 1);
        assert_eq!(
            snap.claims
                .first()
                .map(|c| claim_renew_minutes_for_scope(&c.scope)),
            Some(CLAIM_WHOLE_MACHINE_RENEW_MINUTES)
        );

        // Modified claim transitioning to non-open state (`released`) removes it from live claims.
        let claim_released_mod = WatchPollBatch {
            head_rv: 102,
            bookmark_rv: 102,
            events: vec![WatchEventFrame {
                rv: 102,
                kind: "modified".to_owned(),
                resource: "claim".to_owned(),
                key: "a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415".to_owned(),
                payload_json: Some(
                    r#"{"identity":"a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415","state":{"released":{"at_ms":11500,"note":"done"}}}"#
                        .to_owned(),
                ),
            }],
            resync_required: false,
        };
        assert!(matches!(
            apply_watch_batch(&mut snap, 101, &claim_released_mod, 12_000),
            DeltaApplyOutcome::Applied { cursor_rv: 102, .. }
        ));
        assert!(snap.claims.is_empty());

        // Real live machine_drift payload updates drift_state & conditions in-place.
        let live_drift = WatchPollBatch {
            head_rv: 103,
            bookmark_rv: 103,
            events: vec![WatchEventFrame {
                rv: 103,
                kind: "modified".to_owned(),
                resource: "machine_drift".to_owned(),
                key: "aspen3".to_owned(),
                payload_json: Some(
                    r#"{"machine":"aspen3","spec":null,"status":{"machine":"aspen3","observed_rev":"e5b5ed336c3fd91d","observed_generation":0,"conditions":[{"kind":"ready","status":"true","observed_generation":0,"reason":"onix-deploy ready"}]},"drift":{"state":"unknown","reason":"missing machine spec"}}"#
                        .to_owned(),
                ),
            }],
            resync_required: false,
        };
        assert!(matches!(
            apply_watch_batch(&mut snap, 102, &live_drift, 13_000),
            DeltaApplyOutcome::Applied {
                cursor_rv: 103,
                deltas_applied: 1,
                ..
            }
        ));
        assert_eq!(snap.machines.first().map(|m| m.conditions.len()), Some(1));

        // Replayed / duplicate non-bookmark RV (rv == last_rv) triggers FullResyncRequired atomically.
        let replayed = WatchPollBatch {
            head_rv: 103,
            bookmark_rv: 103,
            events: vec![WatchEventFrame {
                rv: 103,
                kind: "deleted".to_owned(),
                resource: "claim".to_owned(),
                key: "abc".to_owned(),
                payload_json: None,
            }],
            resync_required: false,
        };
        assert!(matches!(
            apply_watch_batch(&mut snap, 103, &replayed, 14_000),
            DeltaApplyOutcome::FullResyncRequired { .. }
        ));

        // Same-RV keepalive bookmark succeeds with 0 deltas.
        let keepalive = WatchPollBatch {
            head_rv: 103,
            bookmark_rv: 103,
            events: vec![WatchEventFrame {
                rv: 103,
                kind: "bookmark".to_owned(),
                resource: "bookmark".to_owned(),
                key: "bookmark".to_owned(),
                payload_json: None,
            }],
            resync_required: false,
        };
        assert_eq!(
            apply_watch_batch(&mut snap, 103, &keepalive, 14_500),
            DeltaApplyOutcome::Applied {
                cursor_rv: 103,
                deltas_applied: 0,
                bookmark_updated: false,
            }
        );

        // Out-of-order RV, malformed payload_json, and resources requiring resync (work/attempt/approval/merge_train)
        // all fail closed atomically without mutating snapshot.
        for resource in ["work", "attempt", "approval", "merge_train"] {
            let batch = WatchPollBatch {
                head_rv: 104,
                bookmark_rv: 104,
                events: vec![WatchEventFrame {
                    rv: 104,
                    kind: "modified".to_owned(),
                    resource: resource.to_owned(),
                    key: "k1".to_owned(),
                    payload_json: Some("{}".to_owned()),
                }],
                resync_required: false,
            };
            assert!(matches!(
                apply_watch_batch(&mut snap, 103, &batch, 15_000),
                DeltaApplyOutcome::FullResyncRequired { .. }
            ));
        }
        let malformed = WatchPollBatch {
            head_rv: 104,
            bookmark_rv: 104,
            events: vec![WatchEventFrame {
                rv: 104,
                kind: "added".to_owned(),
                resource: "claim".to_owned(),
                key: "bad".to_owned(),
                payload_json: Some("{not-json".to_owned()),
            }],
            resync_required: false,
        };
        assert!(matches!(
            apply_watch_batch(&mut snap, 103, &malformed, 15_000),
            DeltaApplyOutcome::FullResyncRequired { .. }
        ));
        assert_eq!(snap.head_rv, 103);

        // 2. GaugeAnimator: NaN dt guard + stale metric/host pruning when host goes unavailable.
        let mut anim = GaugeAnimator::default();
        anim.set_targets(&snap.machines);
        assert!(!anim.is_animating());
        if let Some(m) = snap.machines.first_mut() {
            m.cpu_pct = Some(90);
        }
        anim.set_targets(&snap.machines);
        assert!(anim.is_animating());
        anim.step(f32::NAN);
        assert!(anim.display("aspen3", "cpu", 0).is_finite());
        for _ in 0..60 {
            anim.step(TARGET_FRAME_SECS);
        }
        assert!(!anim.is_animating());
        // Host goes unavailable (telemetry becomes None) -> stale keys are pruned.
        if let Some(m) = snap.machines.first_mut() {
            m.cpu_pct = None;
            m.gpu_pct = None;
        }
        anim.set_targets(&snap.machines);
        assert!(!anim.is_animating());
        assert!((anim.display("aspen3", "cpu", 0) - 0.0).abs() < f32::EPSILON);

        // 3. Freshness exact boundary & clock-skew checks.
        assert_eq!(
            check_freshness(1_000, 1_000 + CONTROL_FRESHNESS_MS),
            Ok(CONTROL_FRESHNESS_MS)
        );
        assert!(check_freshness(1_000, 1_000 + CONTROL_FRESHNESS_MS + 1).is_err());
        assert_eq!(check_freshness(5_000, 4_000), Ok(0));
    }

    #[test]
    fn slurm_cairn_dag_launchable_count_excludes_completed_standalone_changes() {
        let mk = |repo: &str,
                  id: &str,
                  archived: bool,
                  done: u32,
                  total: u32,
                  deps: &[&str]|
         -> CairnChangeSummaryView {
            CairnChangeSummaryView {
                repository: repo.to_owned(),
                change_id: id.to_owned(),
                stage: "ready".to_owned(),
                archived,
                has_proposal: true,
                has_design: true,
                has_tasks: total > 0,
                task_done: done,
                task_total: total,
                depends_on: deps.iter().map(|s| (*s).to_owned()).collect(),
                summary: String::new(),
                updated_ms: 0,
            }
        };

        let changes = vec![
            mk(
                "onixcomputer/onix-core",
                "done-standalone",
                false,
                60,
                60,
                &[],
            ),
            mk("onixcomputer/onix-core", "todo-base", false, 2, 5, &[]),
            mk(
                "onixcomputer/onix-core",
                "done-with-todo-dep",
                false,
                4,
                4,
                &["todo-base"],
            ),
            mk("onixcomputer/onix-core", "empty-tasks", false, 0, 0, &[]),
            mk("onixcomputer/onix-core", "archived-todo", true, 0, 3, &[]),
            mk("onixresearch/all-done", "only-done", false, 3, 3, &[]),
        ];

        // Completed standalone change is NOT launchable and excluded from candidates.
        assert!(changes.first().is_some_and(cairn_change_tasks_complete));
        assert_eq!(
            slurm_cairn_dag_launchable_count(
                &changes,
                "onixcomputer/onix-core",
                Some("done-standalone"),
            ),
            0
        );

        // Completed change depending on an incomplete active ancestor IS launchable (1 node).
        assert_eq!(
            slurm_cairn_dag_launchable_count(
                &changes,
                "onixcomputer/onix-core",
                Some("done-with-todo-dep"),
            ),
            1
        );

        // Incomplete and zero-task active changes are launchable; archived/missing are 0.
        assert_eq!(
            slurm_cairn_dag_launchable_count(&changes, "onixcomputer/onix-core", Some("todo-base"),),
            1
        );
        assert_eq!(
            slurm_cairn_dag_launchable_count(
                &changes,
                "onixcomputer/onix-core",
                Some("empty-tasks"),
            ),
            1
        );
        assert_eq!(
            slurm_cairn_dag_launchable_count(
                &changes,
                "onixcomputer/onix-core",
                Some("archived-todo"),
            ),
            0
        );
        assert_eq!(
            slurm_cairn_dag_launchable_count(&changes, "onixcomputer/onix-core", Some("missing")),
            0
        );

        // Full-repo counts & candidate roots.
        assert_eq!(
            slurm_cairn_dag_launchable_count(&changes, "onixcomputer/onix-core", None),
            2
        );
        assert_eq!(
            slurm_cairn_dag_launchable_count(&changes, "onixresearch/all-done", None),
            0
        );
        assert_eq!(
            slurm_cairn_dag_candidate_changes(&changes, "onixcomputer/onix-core"),
            vec![
                "done-with-todo-dep".to_owned(),
                "empty-tasks".to_owned(),
                "todo-base".to_owned(),
            ]
        );
        assert!(slurm_cairn_dag_candidate_changes(&changes, "onixresearch/all-done").is_empty());
    }
}
