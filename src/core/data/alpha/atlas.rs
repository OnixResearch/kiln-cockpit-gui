//! Core constants, renewal bounds, and compile-time invariant checks.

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
pub const MAX_WORK_PRIORITY: u64 = kiln_fleet_core::wire_types::WorkPriority::MAX as u64;
/// Default attempt budget pre-filled in the View 3 `+ ADMIT WORK` form.
pub const DEFAULT_WORK_BUDGET_ATTEMPTS: u32 = 3;
/// Maximum attempt budget accepted for `/v1/work/admit` and budget resets
/// (single source of truth with `kiln_fleet_core::wire_types::AttemptBudget`).
pub const MAX_WORK_BUDGET_ATTEMPTS: u32 = kiln_fleet_core::wire_types::AttemptBudget::MAX;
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
pub const MAX_CAIRN_CHANGE_ID_CHARS: usize = kiln_fleet_core::wire_types::CairnChangeId::MAX_BYTES;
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
/// Supported coding-agent backends selectable in the View 5 Slurm Cairn DAG launcher
/// (canonical single source of truth shared with `kiln-fleet` via `kiln-fleet-core`).
pub const SLURM_CAIRN_DAG_AGENTS: [&str; 5] =
    kiln_fleet_core::action_witnesses::ALLOWED_CAIRN_AGENT_KINDS;
/// Default Slurm partitions selectable in the View 5 Slurm Cairn DAG launcher.
pub const SLURM_CAIRN_DAG_PARTITIONS: [&str; 2] = ["batch", "compute"];
/// Default coding-agent backend pre-selected in [`crate::core::SlurmCairnDagForm`]
/// (canonical single source of truth shared with `kiln-fleet` via `kiln-fleet-core`).
pub const DEFAULT_SLURM_CAIRN_DAG_AGENT: &str =
    kiln_fleet_core::action_witnesses::DEFAULT_CAIRN_DAG_AGENT_KIND;
/// Default Slurm partition pre-selected in [`crate::core::SlurmCairnDagForm`].
pub const DEFAULT_SLURM_CAIRN_DAG_PARTITION: &str = "batch";
/// Default CPU cores pre-filled in [`crate::core::SlurmCairnDagForm`].
pub const DEFAULT_SLURM_CAIRN_DAG_CPUS: u32 = 4;
/// Hard upper bound on CPU cores requested per node in [`crate::core::SlurmCairnDagForm`].
pub const MAX_SLURM_CAIRN_DAG_CPUS: u32 = 128;

const _: () = {
    assert!(DEFAULT_WORK_PRIORITY >= kiln_fleet_core::wire_types::WorkPriority::MIN as u64);
    assert!(DEFAULT_WORK_PRIORITY <= kiln_fleet_core::wire_types::WorkPriority::MAX as u64);
    assert!(DEFAULT_WORK_BUDGET_ATTEMPTS >= kiln_fleet_core::wire_types::AttemptBudget::MIN);
    assert!(DEFAULT_WORK_BUDGET_ATTEMPTS <= kiln_fleet_core::wire_types::AttemptBudget::MAX);
    assert!(DEFAULT_CAIRN_PROMOTE_PRIORITY >= kiln_fleet_core::wire_types::WorkPriority::MIN);
    assert!(
        DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS >= kiln_fleet_core::wire_types::AttemptBudget::MIN
    );
    assert!(
        DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS <= kiln_fleet_core::wire_types::AttemptBudget::MAX
    );
    assert!(MAX_WORK_PRIORITY == kiln_fleet_core::wire_types::WorkPriority::MAX as u64);
    assert!(MAX_WORK_BUDGET_ATTEMPTS == kiln_fleet_core::wire_types::AttemptBudget::MAX);
    assert!(MAX_CAIRN_CHANGE_ID_CHARS == kiln_fleet_core::wire_types::CairnChangeId::MAX_BYTES);
    const EXPECTED_RENEW_MINUTES: u64 = 60;
    const EXPECTED_LEASE_WARNING_MS: u64 = 60_000;
    assert!(CLAIM_RENEW_MINUTES == EXPECTED_RENEW_MINUTES);
    assert!(PANE_LEASE_WARNING_MS == EXPECTED_LEASE_WARNING_MS);
    assert!(PANE_LEASE_WARNING_MS < kiln_fleet_core::multi_user::DEFAULT_PANE_LEASE_MS);
    assert!(DEFAULT_SLURM_CPUS >= 1);
    assert!(DEFAULT_SLURM_MEM_MB >= MIN_SLURM_MEM_MB);
    assert!(DEFAULT_SLURM_TIME_MIN >= 1);
    assert!(DEFAULT_SLURM_CAIRN_DAG_CPUS >= 1);
    assert!(DEFAULT_SLURM_CAIRN_DAG_CPUS <= MAX_SLURM_CAIRN_DAG_CPUS);
};
