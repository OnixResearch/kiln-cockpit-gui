//! Minimal 60 FPS native Rust `iced` desktop Steering Cockpit for Kiln Factory.
//!
//! - Zero blocking I/O on the UI or async runtime threads (every HTTP/SSE call
//!   runs off-thread via keep-alive `ureq::Agent` pools + oneshot channels).
//! - Demand-driven 60 FPS gauge interpolation (`window::frames()` runs ONLY
//!   while telemetry gauges are actively easing, dropping to 0% idle CPU at rest).
//! - Minimal NASA-1975 visual design: hairline dividers, tight spacing, zero
//!   unnecessary nested chrome, runtime-modular views, full keyboard steering
//!   (`Ctrl+1..N`, `Ctrl+Tab`, `Ctrl+M`, `Ctrl+F`, `Ctrl+R`, `Ctrl+D`, `Esc`).

mod client;
mod core;
mod graph_editor;
mod rio_terminal;
mod theme;
#[cfg(test)]
mod ui_explorer;
mod views;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::clipboard;
#[cfg(not(test))]
use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{
    Space, button, column, container, horizontal_rule, horizontal_space, row, scrollable, text,
    text_editor, text_input, vertical_rule,
};
use iced::{Alignment, Color, Element, Length, Subscription, Task, Theme, window};
use kiln_fleet_core::wire_types::{
    PaneControlStateDto, PresenceEntryDto, ProjectsSyncCairnsResponse, SlurmCairnDagLaunchResponse,
};

use crate::client::{
    MutationError, MutationOutcome, PaneCaptureResult, WatchStepOutcome, WorkScopeBatch,
};
use crate::core::{
    AutoscaleDecisionView, AutoscaleProviderKind, CLAIM_RENEW_MINUTES, COCKPIT_MODULES,
    CairnArtifactTab, CairnChangeDetailView, CairnChangeSummaryView, CairnCreateForm,
    CairnDependInput, CairnPromoteForm, CairnStageFilter, CairnValidationResultView,
    CallerAuthContext, CockpitModuleConfig, CockpitSnapshot, CockpitTab, ComputeScaleInput,
    ConflictBanner, DEFAULT_AUTOSCALE_MAX_WORKERS, DEFAULT_AUTOSCALE_MIN_WORKERS,
    DEFAULT_AUTOSCALE_POOL_ID, DEFAULT_AUTOSCALE_PRESSURE_PERMILLE, DEFAULT_FORCE_CLEAR_REASON,
    DEFAULT_LOCAL_URL, DEFAULT_NUDGE_TEMPLATE, DEFAULT_REMOTE_URL, DeltaApplyOutcome, FetchOutcome,
    GaugeAnimator, HC_ALL_CONNECTION_ID, HcConnectionRegisterForm, HerdrPaneMeta, LivePolicyView,
    MAX_USER_HC_CONNECTIONS, MergeQueueFilter, MergeTrainEnqueueForm, PaneControlHolder,
    PaneInputKind, PaneRow, PendingMutation, ProjectEnrollForm, RemediationPreview,
    SAMPLE_EGGLOG_WORKFLOW, SlurmCairnDagForm, SlurmCairnDagInput, SlurmJobDetailView,
    SlurmJobFilter, SlurmLogStream, SlurmSubmitForm, SlurmSubmitInput, TARGET_FRAME_SECS,
    VerifiedCairnValidate, VerifiedEgglogRemoteProof, VerifiedProjectsSyncCairns,
    VerifiedSlurmCairnDagLaunch, VerifiedSlurmCairnDagPlan, WindowKeyOrText, WorkAdmitForm,
    WorkQueueSubView, WorkSortMode, WorkStatusFilter, abbreviate_id, active_attempt_count,
    active_claim_sessions, apply_watch_batch, build_compute_scale_payload,
    build_hc_connection_register_request, build_hc_connection_remove_request,
    build_presence_heartbeat_request, build_renew_session_request,
    build_slurm_cairn_dag_launch_request, build_slurm_submit_request, cairn_active_graph,
    cairn_detail_structural_gates_pass, cairn_launch_candidates, check_freshness,
    compute_provider_wire_str, default_compute_scale_provider, derive_hc_connection_id_from_label,
    effective_hc_connections, find_hc_connection_profile, format_endpoint_label,
    format_hc_connection_header_badge, format_merge_queue_sidebar_badge, format_plain_snapshot,
    format_projects_sync_cairns_notice, format_slurm_cairn_dag_launch_notice,
    format_slurm_job_log_text, format_whoami_badge, is_removable_hc_connection,
    map_vt_bytes_to_window_op, merge_active_and_archived_cairn_changes, module_spec,
    normalize_merge_train_dequeue_reason, pane_meta_key, parse_cli_args, project_has_checkout,
    project_merge_queue_rows, prove_cairn_artifact_update, prove_cairn_depend,
    prove_cairn_validate, prove_dispatch_toggle, prove_egglog_remote_proof,
    prove_hc_connection_register, prove_hc_connection_remove, prove_merge_train_dequeue,
    prove_merge_train_reorder, prove_pane_control_acquire, prove_pane_control_release,
    prove_pane_window_input, prove_projects_sync_cairns, prove_session_renew,
    prove_slurm_cairn_dag_launch, prove_slurm_cairn_dag_plan, prove_slurm_submit,
    resolve_active_hc_connection, resolve_actor_label, resolve_launch_modules,
    resolve_module_config_path, should_auto_renew_pane_control, slurm_cairn_dag_candidate_repos,
    slurm_readiness_from_status, snapshot_is_connected, summarize_cairn_stages, tab_label,
    validate_cairn_create_form, validate_cairn_promote_inputs, validate_merge_train_enqueue_form,
    validate_project_enroll_form, validate_slurm_job_id, validate_work_admit_form,
    verify_egglog_offline,
};
use crate::graph_editor::{
    CairnProjectSummary, EdgeId, EditorDomain, EditorNodeKind, ExportFormat, GraphEditorState,
    resolve_export_file_path,
};
use crate::rio_terminal::{HcRioSession, HcTransportKind, RioTerminalAction};
use crate::theme::{BRAND_RED, KilnPalette, SIDEBAR_FG, SIDEBAR_MUTED, SignalTone};
use crate::views::{
    FONT_MONO, FONT_MONO_BOLD, FONT_SANS, FONT_SANS_BOLD, metric_cell, signal_badge,
};
use rat_nodegraph::model::{NodeId, PortId};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const PANE_CAPTURE_POLL_INTERVAL: Duration = Duration::from_secs(3);
const SLURM_LIVE_POLL_INTERVAL: Duration = Duration::from_secs(2);
const RIO_PTY_POLL_INTERVAL: Duration = Duration::from_millis(33);
const RIO_DEFAULT_COLS: u16 = 110;
const RIO_DEFAULT_ROWS: u16 = 25;
/// Run a full snapshot refresh every N poll ticks (~10s) so live telemetry gauges,
/// panes, attempts, dispatch state, tokens, and approvals stay fresh alongside
/// 2-second incremental `/v1/watch` control-plane deltas.
const FULL_SYNC_EVERY_TICKS: u64 = 5;

fn filter_input_id() -> text_input::Id {
    text_input::Id::new("cockpit-filter-input")
}

fn module_config_path() -> Option<PathBuf> {
    let xdg = std::env::var("XDG_CONFIG_HOME").ok();
    let home = std::env::var("HOME").ok();
    resolve_module_config_path(xdg.as_deref(), home.as_deref())
}

fn load_persisted_modules() -> Option<CockpitModuleConfig> {
    let path = module_config_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    CockpitModuleConfig::from_json(&raw).ok()
}

fn save_persisted_modules(config: &CockpitModuleConfig) {
    #[cfg(test)]
    {
        let _ = config;
    }
    #[cfg(not(test))]
    {
        let Some(path) = module_config_path() else {
            return;
        };
        let Ok(payload) = config.to_json_pretty() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, payload);
    }
}

/// Run a blocking operation on an OS thread without stalling the 60 FPS UI
/// loop or Tokio worker threads.
fn off_thread_task<T, F, M>(work: F, map: M) -> Task<Message>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    M: Fn(T) -> Message + Send + 'static,
{
    #[cfg(test)]
    {
        let _ = (work, map);
        Task::none()
    }
    #[cfg(not(test))]
    {
        let (tx, rx) = oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        Task::perform(async move { rx.await.ok() }, move |opt| match opt {
            Some(value) => map(value),
            None => Message::Noop,
        })
    }
}

fn main() -> iced::Result {
    let cli = match parse_cli_args(std::env::args().skip(1)) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    };
    if cli.show_help {
        println!(
            "usage: kiln-cockpit-gui [--url URL] [--once] [--view MODULE] [--modules CSV] [--enable-module MODULE] [--disable-module MODULE]\n\n\
             Minimal 60 FPS native iced desktop Steering Cockpit for Kiln Factory.\n\
             Modules (default: machines,claims,work,merge_queue,panes,cairn,editor; optional: egglog).\n\
             Env: KILN_COCKPIT_MODULES=<csv> | Config: $XDG_CONFIG_HOME/kiln-cockpit/modules.json\n\
             Shortcuts: Ctrl+1..N tabs, Ctrl+Tab cycle, Ctrl+M modules, Ctrl+F filter, Ctrl+R refresh, Ctrl+D theme, Esc cancel."
        );
        return Ok(());
    }

    let initial_url = cli
        .url_override
        .clone()
        .unwrap_or_else(client::resolve_default_url);
    if cli.once {
        let snap = client::fetch_snapshot(&initial_url);
        print!("{}", format_plain_snapshot(&initial_url, &snap));
        if snap.error.is_some() {
            std::process::exit(1);
        }
        return Ok(());
    }

    let persisted = load_persisted_modules();
    let env_modules = std::env::var("KILN_COCKPIT_MODULES").ok();
    let (modules, initial_tab) =
        match resolve_launch_modules(persisted, env_modules.as_deref(), &cli) {
            Ok(resolved) => resolved,
            Err(err) => {
                eprintln!("error: {err}");
                std::process::exit(2);
            }
        };

    iced::application(CockpitApp::title, CockpitApp::update, CockpitApp::view)
        .default_font(FONT_SANS)
        .subscription(CockpitApp::subscription)
        .theme(CockpitApp::theme)
        .window_size((1220.0, 760.0))
        .run_with(move || CockpitApp::new(initial_url, modules, initial_tab))
}

pub(crate) struct CockpitApp {
    pub(crate) url: String,
    pub(crate) endpoint_gen: u64,
    pub(crate) tick_count: u64,
    pub(crate) modules: CockpitModuleConfig,
    pub(crate) modules_drawer_open: bool,
    pub(crate) tab: CockpitTab,
    pub(crate) dark_mode: bool,
    pub(crate) filter: String,
    pub(crate) nudge_text: String,
    pub(crate) finalizer_reason: String,
    pub(crate) last_watch_rv: u64,
    pub(crate) sse_live: bool,
    pub(crate) sse_listening: bool,
    pub(crate) snapshot: CockpitSnapshot,
    pub(crate) gauges: GaugeAnimator,
    pub(crate) last_frame: Option<Instant>,
    pub(crate) fps_estimate: f32,
    pub(crate) pending: Option<PendingMutation>,
    pub(crate) conflict_banner: Option<ConflictBanner>,
    pub(crate) notice: Option<String>,
    pub(crate) loading: bool,
    pub(crate) active_hc_connection: String,
    pub(crate) hc_show_register_form: bool,
    pub(crate) hc_register_form: HcConnectionRegisterForm,
    pub(crate) rio_session: Option<HcRioSession>,
    pub(crate) pane_control: Option<PaneControlStateDto>,
    pub(crate) pane_control_renew_inflight: bool,
    pub(crate) rio_focused: bool,
    pub(crate) rio_interactive: bool,
    pub(crate) rio_selection_text: Option<String>,
    pub(crate) rio_cursor_blink_ticks: u8,
    pub(crate) rio_quick_send: String,
    pub(crate) rio_cols: u16,
    pub(crate) rio_rows: u16,
    pub(crate) pane_capture_live: bool,
    pub(crate) pane_capture_inflight: bool,
    pub(crate) capture_in_flight: Option<(String, String)>,
    pub(crate) claim_renew_session_input: String,
    pub(crate) work_status_filter: WorkStatusFilter,
    pub(crate) work_repo_filter: Option<String>,
    pub(crate) work_mine_only: bool,
    pub(crate) work_sort_mode: WorkSortMode,
    pub(crate) work_show_admit_form: bool,
    pub(crate) work_admit_form: WorkAdmitForm,
    pub(crate) work_inspected_key: Option<String>,
    pub(crate) work_show_all: bool,
    pub(crate) mq_filter: MergeQueueFilter,
    pub(crate) mq_selected_pr: Option<u64>,
    pub(crate) mq_pause_reason: String,
    pub(crate) mq_show_enqueue_form: bool,
    pub(crate) mq_enqueue_form: MergeTrainEnqueueForm,
    pub(crate) mq_reorder_pos_input: String,
    pub(crate) mq_eject_reason: String,
    pub(crate) mq_eject_confirm_open: bool,
    pub(crate) remediation_preview: Option<RemediationPreview>,
    pub(crate) live_policy: Option<LivePolicyView>,
    pub(crate) compute_scale_provider: AutoscaleProviderKind,
    pub(crate) autoscale_decision: Option<AutoscaleDecisionView>,
    pub(crate) slurm_submit_form: SlurmSubmitForm,
    pub(crate) work_sub_view: WorkQueueSubView,
    pub(crate) slurm_job_filter: SlurmJobFilter,
    pub(crate) slurm_selected_job_id: Option<String>,
    pub(crate) slurm_lookup_job_input: String,
    pub(crate) slurm_job_detail: Option<SlurmJobDetailView>,
    pub(crate) slurm_job_detail_loading: bool,
    pub(crate) slurm_job_detail_error: Option<String>,
    pub(crate) slurm_log_stream: SlurmLogStream,
    pub(crate) slurm_live_tail: bool,
    pub(crate) slurm_work_submit_open: bool,
    pub(crate) project_show_enroll_form: bool,
    pub(crate) projects_show_all: bool,
    pub(crate) project_enroll_form: ProjectEnrollForm,
    pub(crate) project_slug_edited: bool,
    pub(crate) cairn_stage_filter: CairnStageFilter,
    pub(crate) cairn_archived_loaded: bool,
    pub(crate) cairn_archived_loading: bool,
    pub(crate) cairn_archived_changes: Vec<CairnChangeSummaryView>,
    pub(crate) cairn_repo_filter: Option<String>,
    pub(crate) cairn_show_all: bool,
    pub(crate) cairn_show_create_form: bool,
    pub(crate) cairn_create_form: CairnCreateForm,
    pub(crate) cairn_inspected: Option<(String, String, bool)>,
    pub(crate) cairn_detail: Option<CairnChangeDetailView>,
    pub(crate) cairn_detail_loading: bool,
    pub(crate) cairn_artifact_tab: CairnArtifactTab,
    pub(crate) cairn_artifact_editor: text_editor::Content,
    pub(crate) cairn_depend_input: String,
    pub(crate) cairn_validation: Option<CairnValidationResultView>,
    pub(crate) cairn_promote_form: CairnPromoteForm,
    pub(crate) cairn_sync_inflight: bool,
    pub(crate) slurm_cairn_dag_open: bool,
    pub(crate) slurm_cairn_dag_inflight: bool,
    pub(crate) slurm_cairn_dag_form: SlurmCairnDagForm,
    pub(crate) graph_editor: GraphEditorState,
    pub(crate) editor_import_open: bool,
    pub(crate) editor_import_draft: String,
    pub(crate) egglog_editor: Option<text_editor::Content>,
    pub(crate) egglog_output: Option<String>,
    pub(crate) egglog_inflight: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Noop,
    Frame(Instant),
    Tick,
    RefreshNow,
    SnapshotLoaded(u64, Box<CockpitSnapshot>),
    SnapshotChecked(u64, FetchOutcome<Box<CockpitSnapshot>>),
    WatchChecked(u64, WatchStepOutcome),
    SseEventArrived(u64, Result<String, String>),
    KeyPressed(Key, Modifiers),
    SelectTab(CockpitTab),
    ToggleModulesDrawer,
    ToggleModule(CockpitTab),
    ResetModulesDefault,
    SwitchEndpoint(String),
    ToggleTheme,
    DismissNotice,
    DismissConflict,
    ReloadAfterConflict,
    FilterChanged(String),
    NudgeChanged(String),
    FinalizerReasonChanged(String),
    RequestMutation(PendingMutation),
    ConfirmMutation,
    CancelMutation,
    MutationFinished(u64, Result<MutationOutcome, MutationError>),
    PreviewRemediation,
    RemediationPreviewed(u64, Result<RemediationPreview, String>),
    PlanComputeScale,
    SelectComputeScaleProvider(AutoscaleProviderKind),
    ComputeScalePlanned(u64, Result<AutoscaleDecisionView, String>),
    ClaimRenewSessionInputChanged(String),
    RequestRenewSession(Option<String>),
    SlurmPartitionChanged(String),
    SlurmCpusChanged(String),
    SlurmMemChanged(String),
    SlurmGpusChanged(String),
    SlurmTimeChanged(String),
    SlurmCommandChanged(String),
    SubmitSlurmJobForm,
    SetWorkSubView(WorkQueueSubView),
    SetSlurmJobFilter(SlurmJobFilter),
    SelectSlurmJob(String),
    SlurmLookupJobInputChanged(String),
    InspectSlurmLookupJob,
    SetSlurmLogStream(SlurmLogStream),
    ToggleSlurmLiveTail,
    ToggleSlurmWorkSubmitForm,
    RefreshSlurmLive,
    SlurmLiveTick,
    SlurmStatusLoaded(
        u64,
        Result<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>, String>,
    ),
    SlurmJobDetailLoaded(u64, String, Result<SlurmJobDetailView, String>),
    CopySlurmJobLog,
    SelectHcConnection(String),
    HcWindowsLoaded(
        u64,
        String,
        Result<(Vec<PaneRow>, BTreeMap<String, HerdrPaneMeta>), String>,
    ),
    ToggleHcRegisterForm,
    HcRegisterLabelChanged(String),
    HcRegisterSocketChanged(String),
    HcRegisterHerdrMachineChanged(String),
    HcRegisterMachineChanged(String),
    SubmitHcRegister,
    RequestRemoveHcConnection(String, String),
    OpenRioPane(String, String),
    PaneControlLoaded(u64, Result<PaneControlStateDto, String>),
    AcquirePaneControl(bool),
    ReleasePaneControl(bool),
    PaneControlMutated(u64, Result<PaneControlStateDto, MutationError>),
    PaneControlAutoRenewed(
        u64,
        String,
        String,
        Result<PaneControlStateDto, MutationError>,
    ),
    PresenceHeartbeatSent(u64, Result<PresenceEntryDto, String>),
    RioPtyTick,
    RioAction(RioTerminalAction),
    RioCopy,
    ToggleRioMode,
    RioQuickSendChanged(String),
    RioQuickSendSubmit,
    RioSendCtrlC,
    RioSendEsc,
    RioInterruptPane,
    RioClipboardLoaded(Option<String>),
    RioWindowOpFinished(u64, Result<String, MutationError>),
    DetachRio,
    CapturePollTick,
    TogglePaneCaptureLive,
    PaneCaptured(u64, bool, Result<PaneCaptureResult, String>),
    SetWorkStatusFilter(WorkStatusFilter),
    ToggleWorkRepoFilter(Option<String>),
    ToggleWorkMineOnly,
    WorkScopedLoaded(u64, Result<FetchOutcome<WorkScopeBatch>, String>),
    CycleWorkSortMode,
    ToggleWorkAdmitForm,
    WorkAdmitRepoChanged(String),
    WorkAdmitTitleChanged(String),
    WorkAdmitOutcomeChanged(String),
    WorkAdmitPathsChanged(String),
    WorkAdmitPriorityChanged(String),
    WorkAdmitBudgetChanged(String),
    ToggleWorkAdmitInteractive,
    SubmitWorkAdmit,
    ToggleInspectWork(String),
    ToggleWorkShowAll,
    SetMergeQueueFilter(MergeQueueFilter),
    SelectMergeQueuePr(Option<u64>),
    MergeQueuePauseReasonChanged(String),
    ToggleMergeQueueEnqueueForm,
    MergeQueueEnqueuePrChanged(String),
    MergeQueueEnqueueRepoChanged(String),
    MergeQueueEnqueueBranchChanged(String),
    MergeQueueEnqueueShaChanged(String),
    MergeQueueEnqueueChangeIdChanged(String),
    MergeQueueEnqueueAuthorChanged(String),
    MergeQueueEnqueuePathsChanged(String),
    ToggleMergeQueueEnqueueReviewed,
    SubmitMergeQueueEnqueue,
    MergeQueueReorderPosChanged(String),
    SubmitMergeQueueReorder(u64),
    MergeQueueEjectReasonChanged(String),
    OpenMergeQueueEjectConfirm(u64),
    CloseMergeQueueEjectConfirm,
    SubmitMergeQueueEject(u64),
    ToggleProjectEnrollForm,
    ToggleProjectsShowAll,
    ProjectEnrollRepoChanged(String),
    ProjectEnrollSlugChanged(String),
    ProjectEnrollCheckoutChanged(String),
    ToggleProjectEnrollMode,
    SubmitProjectEnroll,
    SetCairnStageFilter(CairnStageFilter),
    CairnArchivedLoaded(u64, Result<Vec<CairnChangeSummaryView>, String>),
    ToggleCairnRepoFilter(Option<String>),
    ToggleCairnShowAll,
    OpenWorkInCairn(String, String),
    ToggleCairnCreateForm,
    CairnCreateRepoChanged(String),
    CairnCreateIdChanged(String),
    CairnCreateRequestChanged(String),
    CairnCreateDomainChanged(String),
    SubmitCairnCreate,
    InspectCairnChange(String, String, bool),
    CloseCairnInspector,
    CairnDetailLoaded(u64, String, String, Result<CairnChangeDetailView, String>),
    SelectCairnArtifactTab(CairnArtifactTab),
    CairnArtifactEdited(text_editor::Action),
    SaveCairnArtifact,
    CairnDependInputChanged(String),
    AddCairnDependency,
    ValidateCairnNow(String, String),
    CairnValidatedNow(u64, Result<MutationOutcome, MutationError>),
    CairnPromotePriorityChanged(String),
    CairnPromoteBudgetChanged(String),
    CairnPromotePathsChanged(String),
    ToggleCairnPromoteInteractive,
    SubmitCairnPromote,
    SyncAllCairns,
    CairnsSynced(u64, Result<ProjectsSyncCairnsResponse, MutationError>),
    ToggleSlurmCairnDagPanel,
    PrepareSlurmCairnDag {
        repository: String,
        change_id: String,
    },
    SlurmCairnDagRepoSelected(String),
    SlurmCairnDagRootSelected(Option<String>),
    SlurmCairnDagRootInputChanged(String),
    SlurmCairnDagAgentSelected(String),
    SlurmCairnDagPartitionSelected(String),
    SlurmCairnDagCpusChanged(String),
    RunSlurmCairnDag {
        dry_run: bool,
    },
    RunSlurmCairnDagForChange {
        repository: String,
        change_id: String,
        dry_run: bool,
    },
    SlurmCairnDagLaunched(u64, Result<SlurmCairnDagLaunchResponse, MutationError>),
    EditorSwitchDomain(EditorDomain),
    EditorAddNode(EditorNodeKind),
    EditorSelectNode(NodeId),
    EditorFocusDiagnosticNode(NodeId),
    EditorClearSelection,
    EditorBeginDragNode(NodeId, i32, i32),
    EditorDragNode(NodeId, i32, i32),
    EditorStartWiring(PortId),
    EditorCommitWiring(PortId),
    EditorCancelWiring,
    EditorDisconnectEdge(EdgeId),
    EditorDeleteSelected,
    EditorSnapSelectedNode,
    EditorAutoLayout,
    EditorToggleLayoutDirection,
    EditorUndo,
    EditorRedo,
    EditorPan(f32, f32),
    EditorZoomSet(f32),
    EditorZoomDelta(f32),
    EditorFitView(f32, f32),
    EditorSelectedTitleChanged(String),
    EditorSelectedDetailChanged(String),
    EditorSelectedSlugChanged(String),
    EditorSelectedProfileChanged(String),
    EditorSelectedTimeoutChanged(String),
    EditorLoadCairnProject(String),
    EditorSetExportFormat(ExportFormat),
    EditorCopyExport,
    EditorSaveExport,
    EditorToggleImportBox,
    EditorImportDraftChanged(String),
    EditorApplyImportJson,
    EgglogEdited(text_editor::Action),
    LoadEgglogSample(&'static str),
    RunEgglogRemote,
    RunEgglogOffline,
    EgglogFinished(u64, Result<String, String>),
    ClearEgglogOutput,
}

impl CockpitApp {
    pub(crate) fn new(
        url: String,
        modules: CockpitModuleConfig,
        initial_tab: CockpitTab,
    ) -> (Self, Task<Message>) {
        let url = url.trim().trim_end_matches('/').to_owned();
        let initial_url = url.clone();
        let start_sse = url.starts_with("https://");
        let ep_gen = 1u64;
        let tab = modules.ensure_active_tab(initial_tab);
        let egglog_editor = modules
            .is_enabled(CockpitTab::Egglog)
            .then(|| text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW));
        let app = Self {
            url: url.clone(),
            endpoint_gen: ep_gen,
            tick_count: 0,
            modules,
            modules_drawer_open: false,
            tab,
            dark_mode: false,
            filter: String::new(),
            nudge_text: DEFAULT_NUDGE_TEMPLATE.to_owned(),
            finalizer_reason: DEFAULT_FORCE_CLEAR_REASON.to_owned(),
            last_watch_rv: 0,
            sse_live: false,
            sse_listening: start_sse,
            snapshot: CockpitSnapshot {
                dispatch_state: "connecting".to_owned(),
                ..CockpitSnapshot::default()
            },
            gauges: GaugeAnimator::default(),
            last_frame: None,
            fps_estimate: 60.0,
            pending: None,
            conflict_banner: None,
            notice: None,
            loading: true,
            active_hc_connection: HC_ALL_CONNECTION_ID.to_owned(),
            hc_show_register_form: false,
            hc_register_form: HcConnectionRegisterForm::default(),
            rio_session: None,
            pane_control: None,
            pane_control_renew_inflight: false,
            rio_focused: false,
            rio_interactive: false,
            rio_selection_text: None,
            rio_cursor_blink_ticks: 0,
            rio_quick_send: String::new(),
            rio_cols: RIO_DEFAULT_COLS,
            rio_rows: RIO_DEFAULT_ROWS,
            pane_capture_live: true,
            pane_capture_inflight: false,
            capture_in_flight: None,
            claim_renew_session_input: String::new(),
            work_status_filter: WorkStatusFilter::All,
            work_repo_filter: None,
            work_mine_only: false,
            work_sort_mode: WorkSortMode::Priority,
            work_show_admit_form: false,
            work_admit_form: WorkAdmitForm::default(),
            work_inspected_key: None,
            work_show_all: false,
            mq_filter: MergeQueueFilter::All,
            mq_selected_pr: None,
            mq_pause_reason: String::new(),
            mq_show_enqueue_form: false,
            mq_enqueue_form: MergeTrainEnqueueForm::default(),
            mq_reorder_pos_input: String::new(),
            mq_eject_reason: String::new(),
            mq_eject_confirm_open: false,
            remediation_preview: None,
            live_policy: None,
            compute_scale_provider: default_compute_scale_provider(),
            autoscale_decision: None,
            slurm_submit_form: SlurmSubmitForm::default(),
            work_sub_view: WorkQueueSubView::WorkItems,
            slurm_job_filter: SlurmJobFilter::All,
            slurm_selected_job_id: None,
            slurm_lookup_job_input: String::new(),
            slurm_job_detail: None,
            slurm_job_detail_loading: false,
            slurm_job_detail_error: None,
            slurm_log_stream: SlurmLogStream::Both,
            slurm_live_tail: true,
            slurm_work_submit_open: false,
            project_show_enroll_form: false,
            projects_show_all: false,
            project_enroll_form: ProjectEnrollForm::default(),
            project_slug_edited: false,
            cairn_stage_filter: CairnStageFilter::All,
            cairn_archived_loaded: false,
            cairn_archived_loading: false,
            cairn_archived_changes: Vec::new(),
            cairn_repo_filter: None,
            cairn_show_all: false,
            cairn_show_create_form: false,
            cairn_create_form: CairnCreateForm::default(),
            cairn_inspected: None,
            cairn_detail: None,
            cairn_detail_loading: false,
            cairn_artifact_tab: CairnArtifactTab::Proposal,
            cairn_artifact_editor: text_editor::Content::new(),
            cairn_depend_input: String::new(),
            cairn_validation: None,
            cairn_promote_form: CairnPromoteForm::default(),
            cairn_sync_inflight: false,
            slurm_cairn_dag_open: false,
            slurm_cairn_dag_inflight: false,
            slurm_cairn_dag_form: SlurmCairnDagForm::default(),
            graph_editor: GraphEditorState::new(EditorDomain::Lattice),
            editor_import_open: false,
            editor_import_draft: String::new(),
            egglog_editor,
            egglog_output: None,
            egglog_inflight: false,
        };
        let fetch_task = off_thread_task(
            move || Box::new(client::fetch_snapshot(&initial_url)),
            move |snap| Message::SnapshotLoaded(ep_gen, snap),
        );
        let initial_task = if start_sse {
            let sse_url = url;
            Task::batch([
                fetch_task,
                off_thread_task(
                    move || client::wait_next_sse_event(&sse_url),
                    move |res| Message::SseEventArrived(ep_gen, res),
                ),
            ])
        } else {
            fetch_task
        };
        (app, initial_task)
    }

    pub(crate) fn rio_cursor_blink_on(&self) -> bool {
        self.rio_cursor_blink_ticks < 16
    }

    fn detach_rio_session(&mut self) -> bool {
        let had = self.rio_session.take().is_some();
        self.pane_control = None;
        self.pane_control_renew_inflight = false;
        self.rio_focused = false;
        self.rio_selection_text = None;
        self.rio_cursor_blink_ticks = 0;
        self.pane_capture_inflight = false;
        self.capture_in_flight = None;
        had
    }

    fn apply_loaded_snapshot(&mut self, mut snap: CockpitSnapshot) {
        if self.cairn_archived_loaded && !self.cairn_archived_changes.is_empty() {
            snap.cairn_changes = merge_active_and_archived_cairn_changes(
                snap.cairn_changes,
                &self.cairn_archived_changes,
            );
        }
        self.last_watch_rv = snap.head_rv;
        self.gauges.set_targets(&snap.machines);
        if let Some(slurm) = &snap.slurm_status
            && !slurm.allowed_partitions.is_empty()
            && !slurm
                .allowed_partitions
                .iter()
                .any(|p| p.eq_ignore_ascii_case(self.slurm_cairn_dag_form.partition.trim()))
            && let Some(preferred) = slurm
                .default_partition
                .as_deref()
                .filter(|dp| {
                    slurm
                        .allowed_partitions
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(dp))
                })
                .or_else(|| slurm.allowed_partitions.first().map(String::as_str))
        {
            self.slurm_cairn_dag_form.partition = preferred.to_owned();
        }
        self.snapshot = snap;
    }

    fn trigger_cairn_archived_fetch(&mut self) -> Task<Message> {
        if self.cairn_archived_loading {
            return Task::none();
        }
        self.cairn_archived_loading = true;
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        off_thread_task(
            move || client::fetch_archived_cairn_changes(&url),
            move |res| Message::CairnArchivedLoaded(ep_gen, res),
        )
    }

    fn invalidate_cairn_archived_cache(&mut self) -> Task<Message> {
        self.cairn_archived_loaded = false;
        self.cairn_archived_changes.clear();
        if self.cairn_stage_filter == CairnStageFilter::Archived {
            self.trigger_cairn_archived_fetch()
        } else {
            Task::none()
        }
    }

    pub(crate) fn current_expected_rv(&self) -> Option<u64> {
        let rv = self.last_watch_rv.max(self.snapshot.head_rv);
        (rv > 0).then_some(rv)
    }

    fn current_hc_expected_rv(&self) -> Option<u64> {
        (self.snapshot.hc_connections_rv > 0).then_some(self.snapshot.hc_connections_rv)
    }

    fn active_hc_socket_path(&self) -> Option<String> {
        find_hc_connection_profile(&self.active_hc_connection, &self.snapshot.hc_connections)
            .and_then(|p| p.socket_path.clone())
    }

    fn refresh_panes_for_active_connection(&self) -> Task<Message> {
        let url = self.url.clone();
        let conn = self.active_hc_connection.clone();
        let conn_resp = conn.clone();
        let machines = self.snapshot.machines.clone();
        let ep_gen = self.endpoint_gen;
        off_thread_task(
            move || client::fetch_panes_for_connection_fresh(&url, &conn, &machines),
            move |res| Message::HcWindowsLoaded(ep_gen, conn_resp.clone(), res),
        )
    }

    fn reconcile_active_hc_connection(&mut self) -> Task<Message> {
        let resolved =
            resolve_active_hc_connection(&self.active_hc_connection, &self.snapshot.hc_connections);
        if resolved.eq_ignore_ascii_case(&self.active_hc_connection) {
            return Task::none();
        }
        self.active_hc_connection = resolved;
        if self.rio_session.is_some() {
            self.detach_rio_session();
        }
        self.notice = Some(
            "Selected hc connection is no longer available; fell back to ALL (FLEET).".to_owned(),
        );
        self.refresh_panes_for_active_connection()
    }

    pub(crate) fn caller_auth_context(&self) -> CallerAuthContext<'_> {
        CallerAuthContext::from_whoami(
            self.snapshot.whoami.as_ref(),
            snapshot_is_connected(&self.snapshot),
        )
    }

    pub(crate) fn current_pane_control_holder(&self) -> Option<PaneControlHolder<'_>> {
        let state = self.pane_control.as_ref()?;
        let holder = state
            .controller
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        let expires_ms = state.expires_ms.unwrap_or(u64::MAX);
        Some(PaneControlHolder { holder, expires_ms })
    }

    pub(crate) fn active_actor_label(&self) -> Option<String> {
        resolve_actor_label(self.snapshot.whoami.as_ref())
    }

    pub(crate) fn prove_renew_session(
        &self,
        explicit_session: Option<&str>,
    ) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        let session_candidate = explicit_session
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                let trimmed = self.claim_renew_session_input.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
            .or_else(|| {
                active_claim_sessions(&self.snapshot.claims, &self.snapshot.claim_meta)
                    .into_iter()
                    .next()
                    .map(|(sess, _)| sess)
            })
            .unwrap_or_default();
        let witness = prove_session_renew(&auth, &session_candidate).map_err(|b| b.reason())?;
        let req = build_renew_session_request(
            &witness.as_inner().session,
            None,
            Some(CLAIM_RENEW_MINUTES),
        )?;
        Ok(PendingMutation::RenewSession {
            witness,
            tool: req.tool,
            lease_minutes: req.lease_minutes,
        })
    }

    pub(crate) fn prove_slurm_submit_form(&self) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        let readiness = slurm_readiness_from_status(self.snapshot.slurm_status.as_ref());
        let mut form = self.slurm_submit_form.clone();
        if form.partition.trim().is_empty()
            && let Some(default_part) = self
                .snapshot
                .slurm_status
                .as_ref()
                .and_then(|s| s.default_partition.as_deref())
        {
            form.partition = default_part.to_owned();
        }
        let req = build_slurm_submit_request(&form, self.current_expected_rv())?;
        let witness = prove_slurm_submit(
            &auth,
            readiness.as_ref(),
            &SlurmSubmitInput {
                partition: Some(&req.partition),
                cpus: req.cpus,
                gpus: req.gpus,
                memory_mb: req.memory_mb,
                time_limit_minutes: req.time_limit_minutes,
                command: &req.command,
                job_label: req.job_label.as_deref(),
            },
        )
        .map_err(|b| b.reason())?;
        Ok(PendingMutation::SubmitSlurmJob {
            witness,
            expected_rv: self.current_expected_rv(),
        })
    }

    pub(crate) fn prove_hc_register_form(&self) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        let request = build_hc_connection_register_request(
            &self.hc_register_form,
            self.current_hc_expected_rv(),
        )?;
        let derived_id = derive_hc_connection_id_from_label(&request.label);
        let host_target = self
            .hc_register_form
            .machine
            .trim()
            .chars()
            .next()
            .map(|_| self.hc_register_form.machine.trim())
            .or_else(|| {
                let s = self.hc_register_form.herdr_machine.trim();
                (!s.is_empty()).then_some(s)
            })
            .or_else(|| {
                let s = self.hc_register_form.socket_path.trim();
                (!s.is_empty()).then_some(s)
            })
            .or_else(|| (!auth.machine.trim().is_empty()).then_some(auth.machine))
            .unwrap_or("local");
        let static_ids: Vec<&str> = self
            .snapshot
            .hc_connections
            .iter()
            .filter(|c| !c.source.eq_ignore_ascii_case("dynamic"))
            .map(|c| c.id.as_str())
            .collect();
        let dynamic_count = self
            .snapshot
            .hc_connections
            .iter()
            .filter(|c| c.source.eq_ignore_ascii_case("dynamic"))
            .count();
        let witness = prove_hc_connection_register(
            &auth,
            &derived_id,
            host_target,
            &static_ids,
            dynamic_count >= MAX_USER_HC_CONNECTIONS,
        )
        .map_err(|b| b.reason())?;
        Ok(PendingMutation::RegisterHcConnection { witness, request })
    }

    pub(crate) fn prove_hc_remove(&self, id: &str, label: &str) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        let connections = effective_hc_connections(&self.snapshot.hc_connections);
        let profile = find_hc_connection_profile(id, &connections);
        let is_dynamic = profile.is_some_and(is_removable_hc_connection);
        let owner = profile.map_or("", |p| p.owner.as_str());
        let witness =
            prove_hc_connection_remove(&auth, id, is_dynamic, owner).map_err(|b| b.reason())?;
        let request = build_hc_connection_remove_request(
            &witness.as_inner().connection_id,
            self.current_hc_expected_rv(),
        )?;
        Ok(PendingMutation::RemoveHcConnection {
            witness,
            request,
            label: label.to_owned(),
        })
    }

    pub(crate) fn prove_work_admit_form(&self) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        validate_work_admit_form(&auth, &self.snapshot.projects, &self.work_admit_form)
    }

    pub(crate) fn prove_project_enroll_form(&self) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        validate_project_enroll_form(&auth, &self.project_enroll_form, self.current_expected_rv())
    }

    pub(crate) fn prove_cairn_create_form(&self) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        validate_cairn_create_form(
            &auth,
            &self.snapshot.projects,
            &self.snapshot.cairn_changes,
            &self.cairn_create_form,
        )
    }

    pub(crate) fn prove_cairn_artifact_save(&self) -> Result<PendingMutation, String> {
        let Some((repo, change_id, inspected_archived)) = &self.cairn_inspected else {
            return Err("No Cairn change is currently open in the inspector.".to_owned());
        };
        let auth = self.caller_auth_context();
        let archived =
            *inspected_archived || self.cairn_detail.as_ref().is_some_and(|d| d.archived);
        let has_checkout = project_has_checkout(&self.snapshot.projects, repo);
        let content = self.cairn_artifact_editor.text();
        let witness = prove_cairn_artifact_update(
            &auth,
            repo,
            change_id,
            has_checkout,
            archived,
            self.cairn_artifact_tab.as_wire_str(),
            &content,
        )
        .map_err(|b| b.reason())?;
        let expected_blake3 = self
            .cairn_detail
            .as_ref()
            .and_then(|d| d.artifact_blake3(self.cairn_artifact_tab));
        Ok(PendingMutation::CairnUpdateArtifact {
            witness,
            expected_blake3,
        })
    }

    pub(crate) fn prove_cairn_add_dependency(&self) -> Result<PendingMutation, String> {
        let Some((repo, change_id, inspected_archived)) = &self.cairn_inspected else {
            return Err("No Cairn change is currently open in the inspector.".to_owned());
        };
        let auth = self.caller_auth_context();
        let archived =
            *inspected_archived || self.cairn_detail.as_ref().is_some_and(|d| d.archived);
        let has_checkout = project_has_checkout(&self.snapshot.projects, repo);
        let mut active_graph = cairn_active_graph(&self.snapshot.cairn_changes, repo);
        if let Some(detail) = &self.cairn_detail
            && !detail.archived
            && detail.repository.eq_ignore_ascii_case(repo)
        {
            active_graph.insert(detail.change_id.clone(), detail.depends_on.clone());
        }
        let witness = prove_cairn_depend(
            &auth,
            &CairnDependInput {
                repository: repo,
                change_id,
                dependency: &self.cairn_depend_input,
                add: true,
                project_has_checkout: has_checkout,
                archived,
                active_graph: &active_graph,
            },
        )
        .map_err(|b| b.reason())?;
        Ok(PendingMutation::CairnDepend { witness })
    }

    pub(crate) fn prove_cairn_validate_target(
        &self,
        repository: &str,
        change_id: &str,
        archived_hint: Option<bool>,
    ) -> Result<VerifiedCairnValidate, String> {
        let auth = self.caller_auth_context();
        let archived = archived_hint.unwrap_or_else(|| {
            self.cairn_detail
                .as_ref()
                .filter(|d| {
                    d.repository.eq_ignore_ascii_case(repository) && d.change_id == change_id
                })
                .map(|d| d.archived || d.stage.eq_ignore_ascii_case("archived"))
                .or_else(|| {
                    self.snapshot
                        .cairn_changes
                        .iter()
                        .find(|c| {
                            c.repository.eq_ignore_ascii_case(repository)
                                && c.change_id == change_id
                        })
                        .map(|c| c.archived || c.stage.eq_ignore_ascii_case("archived"))
                })
                .unwrap_or(false)
        });
        let has_checkout = project_has_checkout(&self.snapshot.projects, repository);
        prove_cairn_validate(&auth, repository, change_id, has_checkout, archived)
            .map_err(|b| b.reason())
    }

    pub(crate) fn prove_cairn_promote_inspector(&self) -> Result<PendingMutation, String> {
        let Some((repo, change_id, inspected_archived)) = &self.cairn_inspected else {
            return Err("No Cairn change is currently open in the inspector.".to_owned());
        };
        let auth = self.caller_auth_context();
        let summary = self
            .snapshot
            .cairn_changes
            .iter()
            .find(|c| c.repository.eq_ignore_ascii_case(repo) && c.change_id == *change_id);
        let archived = *inspected_archived
            || self.cairn_detail.as_ref().is_some_and(|d| d.archived)
            || summary.is_some_and(|s| s.archived);
        let (validation_passed, task_done, task_total) = if let Some(detail) = &self.cairn_detail {
            let passed = cairn_detail_structural_gates_pass(
                detail,
                self.cairn_validation.as_ref(),
                &self.snapshot.cairn_changes,
            );
            let total = u32::try_from(detail.task_items.len()).unwrap_or(u32::MAX);
            let done = u32::try_from(detail.task_items.iter().filter(|t| t.done).count())
                .unwrap_or(u32::MAX);
            if total > 0 {
                (passed, done, total)
            } else if let Some(s) = summary {
                (passed, s.task_done, s.task_total)
            } else {
                (passed, 0, 0)
            }
        } else if let Some(s) = summary {
            (
                crate::core::cairn_structural_gates_pass(s, &self.snapshot.cairn_changes),
                s.task_done,
                s.task_total,
            )
        } else {
            (false, 0, 0)
        };
        validate_cairn_promote_inputs(
            &auth,
            &self.snapshot.projects,
            repo,
            change_id,
            archived,
            validation_passed,
            task_done,
            task_total,
            &self.cairn_promote_form.priority,
            self.cairn_promote_form.interactive,
            &self.cairn_promote_form.permitted_paths,
            &self.cairn_promote_form.budget_attempts,
        )
    }

    pub(crate) fn prove_sync_all_cairns(&self) -> Result<VerifiedProjectsSyncCairns, String> {
        let auth = self.caller_auth_context();
        prove_projects_sync_cairns(&auth, self.snapshot.projects.len(), None)
            .map_err(|b| b.reason())
    }

    pub(crate) fn prove_slurm_cairn_dag_plan_for(
        &self,
        repository: &str,
        root_change_id: Option<&str>,
    ) -> Result<VerifiedSlurmCairnDagPlan, String> {
        let mut form = self.slurm_cairn_dag_form.clone();
        form.repository = repository.to_owned();
        form.root_change_id = root_change_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        form.dry_run = true;
        let req = build_slurm_cairn_dag_launch_request(&form)?;
        let auth = self.caller_auth_context();
        let candidates = cairn_launch_candidates(&self.snapshot.cairn_changes);
        let readiness = slurm_readiness_from_status(self.snapshot.slurm_status.as_ref());
        let has_checkout = project_has_checkout(&self.snapshot.projects, &req.repository);
        prove_slurm_cairn_dag_plan(
            &auth,
            &SlurmCairnDagInput {
                candidates: &candidates,
                repository: &req.repository,
                root_change_id: req.root_change_id.as_deref(),
                project_has_checkout: has_checkout,
                agent_kind: req.agent_kind.as_deref(),
                partition: req.partition.as_deref(),
                cpus: req.cpus,
                memory_mb: req.memory_mb,
                time_limit_minutes: req.time_limit_minutes,
                slurm: readiness.as_ref(),
            },
        )
        .map_err(|b| b.reason())
    }

    pub(crate) fn prove_slurm_cairn_dag_launch_for(
        &self,
        repository: &str,
        root_change_id: Option<&str>,
    ) -> Result<VerifiedSlurmCairnDagLaunch, String> {
        let mut form = self.slurm_cairn_dag_form.clone();
        form.repository = repository.to_owned();
        form.root_change_id = root_change_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        form.dry_run = false;
        let req = build_slurm_cairn_dag_launch_request(&form)?;
        let auth = self.caller_auth_context();
        let candidates = cairn_launch_candidates(&self.snapshot.cairn_changes);
        let readiness = slurm_readiness_from_status(self.snapshot.slurm_status.as_ref());
        let has_checkout = project_has_checkout(&self.snapshot.projects, &req.repository);
        prove_slurm_cairn_dag_launch(
            &auth,
            &SlurmCairnDagInput {
                candidates: &candidates,
                repository: &req.repository,
                root_change_id: req.root_change_id.as_deref(),
                project_has_checkout: has_checkout,
                agent_kind: req.agent_kind.as_deref(),
                partition: req.partition.as_deref(),
                cpus: req.cpus,
                memory_mb: req.memory_mb,
                time_limit_minutes: req.time_limit_minutes,
                slurm: readiness.as_ref(),
            },
        )
        .map_err(|b| b.reason())
    }

    pub(crate) fn prove_merge_train_enqueue_form(&self) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        let actor = self.active_actor_label();
        validate_merge_train_enqueue_form(
            &auth,
            self.snapshot.merge_train.as_ref(),
            &self.mq_enqueue_form,
            actor.as_deref(),
            client::unix_now_ms(),
        )
    }

    pub(crate) fn prove_merge_train_reorder_input(
        &self,
        pr_number: u64,
    ) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        let actor = self.active_actor_label().unwrap_or_default();
        let new_pos = self
            .mq_reorder_pos_input
            .trim()
            .parse::<usize>()
            .map_err(|_| "Enter a valid positive queue position.".to_owned())?;
        let Some(mt) = &self.snapshot.merge_train else {
            return Err("Merge train status is unavailable.".to_owned());
        };
        let queue_len = mt.queue.len();
        let current_pos = mt
            .queue
            .iter()
            .position(|entry| entry.pr_number == pr_number)
            .map(|idx| idx + 1);
        let witness =
            prove_merge_train_reorder(&auth, &actor, pr_number, current_pos, new_pos, queue_len)
                .map_err(|b| b.reason())?;
        Ok(PendingMutation::MergeTrainReorder { witness })
    }

    pub(crate) fn prove_merge_train_eject(
        &self,
        pr_number: u64,
    ) -> Result<PendingMutation, String> {
        let auth = self.caller_auth_context();
        let actor = self.active_actor_label().unwrap_or_default();
        let reason = normalize_merge_train_dequeue_reason(&self.mq_eject_reason)?;
        let witness =
            prove_merge_train_dequeue(&auth, &actor, pr_number).map_err(|b| b.reason())?;
        let (cancels_in_flight, active_batch_id) = self
            .snapshot
            .merge_train
            .as_ref()
            .and_then(|mt| {
                project_merge_queue_rows(mt)
                    .into_iter()
                    .find(|r| r.entry.pr_number == pr_number)
            })
            .map_or((false, None), |row| {
                (row.will_unwind_on_eject, row.batch_id)
            });
        Ok(PendingMutation::MergeTrainDequeue {
            witness,
            reason,
            cancels_in_flight,
            active_batch_id,
        })
    }

    pub(crate) fn prove_egglog_remote_action(&self) -> Result<VerifiedEgglogRemoteProof, String> {
        let payload = self
            .egglog_editor
            .as_ref()
            .map(text_editor::Content::text)
            .unwrap_or_default();
        prove_egglog_remote_proof(&self.url, &payload, self.egglog_inflight).map_err(|b| b.reason())
    }

    fn presence_heartbeat_task(&self) -> Task<Message> {
        let active_pane = self
            .rio_session
            .as_ref()
            .map(|s| (s.machine.as_str(), s.pane_id.as_str()));
        let active_cairn = self
            .cairn_inspected
            .as_ref()
            .map(|(r, c, _)| (r.as_str(), c.as_str()));
        let req = build_presence_heartbeat_request(self.tab, active_pane, active_cairn);
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        off_thread_task(
            move || client::send_presence_heartbeat(&url, &req),
            move |res| Message::PresenceHeartbeatSent(ep_gen, res),
        )
    }

    fn title(&self) -> String {
        format!("Kiln — {} ({})", tab_label(self.tab), self.url)
    }

    pub(crate) fn theme(&self) -> Theme {
        KilnPalette::for_mode(self.dark_mode).iced_theme()
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::time::every(POLL_INTERVAL).map(|_| Message::Tick),
            keyboard::on_key_press(|key, modifiers| Some(Message::KeyPressed(key, modifiers))),
        ];
        if self.tab == CockpitTab::Panes
            && let Some(session) = &self.rio_session
        {
            match session.transport {
                HcTransportKind::LivePty | HcTransportKind::CoordinatorStream => {
                    // ~30-60 FPS PTY/SSE reader drain ONLY while a live Rio session is attached.
                    subs.push(
                        iced::time::every(RIO_PTY_POLL_INTERVAL).map(|_| Message::RioPtyTick),
                    );
                }
                HcTransportKind::HttpSnapshot if self.pane_capture_live => {
                    subs.push(
                        iced::time::every(PANE_CAPTURE_POLL_INTERVAL)
                            .map(|_| Message::CapturePollTick),
                    );
                }
                HcTransportKind::HttpSnapshot => {}
            }
        }
        if self.tab == CockpitTab::Work
            && self.work_sub_view == WorkQueueSubView::LiveSlurm
            && self.slurm_live_tail
        {
            subs.push(iced::time::every(SLURM_LIVE_POLL_INTERVAL).map(|_| Message::SlurmLiveTick));
        }
        // Demand-driven 60 FPS frame stream: active ONLY while gauges are easing;
        // completely dormant (0% idle CPU) once settled!
        if self.gauges.is_animating() {
            subs.push(window::frames().map(Message::Frame));
        }
        Subscription::batch(subs)
    }

    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Noop => Task::none(),
            Message::Frame(now) => {
                let dt = self.last_frame.map_or(TARGET_FRAME_SECS, |prev| {
                    now.duration_since(prev).as_secs_f32()
                });
                self.last_frame = Some(now);
                if dt > 0.001 {
                    let instant_fps = (1.0 / dt).clamp(1.0, 240.0);
                    self.fps_estimate = self.fps_estimate * 0.85 + instant_fps * 0.15;
                }
                self.gauges.step(dt);
                if !self.gauges.is_animating() {
                    self.last_frame = None;
                }
                Task::none()
            }
            Message::Tick => {
                self.tick_count = self.tick_count.saturating_add(1);
                let mut tasks = Vec::new();
                let ep_gen = self.endpoint_gen;
                if !self.loading {
                    self.loading = true;
                    let url = self.url.clone();
                    let conn = self.active_hc_connection.clone();
                    let current_rv = self.last_watch_rv.max(self.snapshot.head_rv);
                    let periodic_full = self.tick_count.is_multiple_of(FULL_SYNC_EVERY_TICKS);
                    if current_rv > 0 && self.snapshot.observed_at_ms > 0 && !periodic_full {
                        tasks.push(off_thread_task(
                            move || {
                                client::poll_watch_or_resync_for_connection(&url, current_rv, &conn)
                            },
                            move |outcome| Message::WatchChecked(ep_gen, outcome),
                        ));
                    } else if self.snapshot.observed_at_ms > 0 {
                        let prev = self.snapshot.clone();
                        tasks.push(off_thread_task(
                            move || {
                                client::fetch_snapshot_cached_for_connection(
                                    &url,
                                    Some(&prev),
                                    &conn,
                                )
                                .map(Box::new)
                            },
                            move |outcome| Message::SnapshotChecked(ep_gen, outcome),
                        ));
                    } else {
                        tasks.push(off_thread_task(
                            move || Box::new(client::fetch_snapshot_for_connection(&url, &conn)),
                            move |snap| Message::SnapshotLoaded(ep_gen, snap),
                        ));
                    }
                }
                if self.url.starts_with("https://") && !self.sse_listening {
                    self.sse_listening = true;
                    let sse_url = self.url.clone();
                    tasks.push(off_thread_task(
                        move || client::wait_next_sse_event(&sse_url),
                        move |res| Message::SseEventArrived(ep_gen, res),
                    ));
                }
                if let Some(session) = &self.rio_session {
                    let now_ms = client::unix_now_ms();
                    if should_auto_renew_pane_control(
                        self.pane_control.as_ref(),
                        self.snapshot.whoami.as_ref(),
                        now_ms,
                        self.pane_control_renew_inflight,
                    ) && let Ok(witness) = prove_pane_control_acquire(
                        &self.caller_auth_context(),
                        &session.machine,
                        &session.pane_id,
                        self.current_pane_control_holder().as_ref(),
                        now_ms,
                        false,
                    ) {
                        self.pane_control_renew_inflight = true;
                        let url = self.url.clone();
                        let map_machine = session.machine.clone();
                        let map_pane = session.pane_id.clone();
                        tasks.push(off_thread_task(
                            move || client::acquire_pane_control(&url, &witness, None),
                            move |res| {
                                Message::PaneControlAutoRenewed(
                                    ep_gen,
                                    map_machine.clone(),
                                    map_pane.clone(),
                                    res,
                                )
                            },
                        ));
                    }
                    if self.tick_count.is_multiple_of(3) {
                        let url = self.url.clone();
                        let machine = session.machine.clone();
                        let pane_id = session.pane_id.clone();
                        tasks.push(off_thread_task(
                            move || client::fetch_pane_control(&url, &machine, &pane_id),
                            move |res| Message::PaneControlLoaded(ep_gen, res),
                        ));
                        tasks.push(self.presence_heartbeat_task());
                    }
                } else if self.cairn_inspected.is_some() && self.tick_count.is_multiple_of(5) {
                    tasks.push(self.presence_heartbeat_task());
                }
                Task::batch(tasks)
            }
            Message::RefreshNow => {
                let mut tasks = Vec::new();
                let ep_gen = self.endpoint_gen;
                let archived_task = self.invalidate_cairn_archived_cache();
                tasks.push(archived_task);
                if !self.loading {
                    self.loading = true;
                    let url = self.url.clone();
                    let conn = self.active_hc_connection.clone();
                    tasks.push(off_thread_task(
                        move || Box::new(client::fetch_snapshot_for_connection(&url, &conn)),
                        move |snap| Message::SnapshotLoaded(ep_gen, snap),
                    ));
                }
                if self.url.starts_with("https://") && !self.sse_listening {
                    self.sse_listening = true;
                    let sse_url = self.url.clone();
                    tasks.push(off_thread_task(
                        move || client::wait_next_sse_event(&sse_url),
                        move |res| Message::SseEventArrived(ep_gen, res),
                    ));
                }
                Task::batch(tasks)
            }
            Message::SnapshotLoaded(ep_gen, snap) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.loading = false;
                self.apply_loaded_snapshot(*snap);
                self.reconcile_active_hc_connection()
            }
            Message::SnapshotChecked(ep_gen, outcome) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.loading = false;
                match outcome {
                    FetchOutcome::Modified(snap) => {
                        self.apply_loaded_snapshot(*snap);
                        self.reconcile_active_hc_connection()
                    }
                    FetchOutcome::NotModified => {
                        // Server confirmed HTTP 304; refresh observation timestamp without re-parsing or UI churn.
                        self.snapshot.observed_at_ms = client::unix_now_ms();
                        self.snapshot.error = None;
                        Task::none()
                    }
                }
            }
            Message::WatchChecked(ep_gen, outcome) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                match outcome {
                    WatchStepOutcome::Batch(batch) => {
                        let since_rv = self.last_watch_rv.max(self.snapshot.head_rv);
                        match apply_watch_batch(
                            &mut self.snapshot,
                            since_rv,
                            &batch,
                            client::unix_now_ms(),
                        ) {
                            DeltaApplyOutcome::Applied {
                                cursor_rv,
                                deltas_applied,
                                ..
                            } => {
                                self.loading = false;
                                self.last_watch_rv = cursor_rv;
                                if deltas_applied > 0 {
                                    self.gauges.set_targets(&self.snapshot.machines);
                                }
                                Task::none()
                            }
                            DeltaApplyOutcome::FullResyncRequired { .. } => {
                                self.loading = true;
                                let url = self.url.clone();
                                let conn = self.active_hc_connection.clone();
                                off_thread_task(
                                    move || {
                                        Box::new(client::fetch_snapshot_for_connection(&url, &conn))
                                    },
                                    move |snap| Message::SnapshotLoaded(ep_gen, snap),
                                )
                            }
                        }
                    }
                    WatchStepOutcome::Resynced { reason, snapshot } => {
                        self.loading = false;
                        self.apply_loaded_snapshot(*snapshot);
                        if self.pending.is_none()
                            && self.snapshot.error.is_none()
                            && reason.contains("410")
                        {
                            self.notice = Some(
                                "Watch cursor expired (410); resynced full snapshot.".to_owned(),
                            );
                        }
                        self.reconcile_active_hc_connection()
                    }
                }
            }
            Message::SseEventArrived(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.sse_listening = false;
                match res {
                    Ok(_) => {
                        self.sse_live = true;
                        let mut tasks = Vec::new();
                        if !self.loading {
                            self.loading = true;
                            let url = self.url.clone();
                            let conn = self.active_hc_connection.clone();
                            let current_rv = self.last_watch_rv.max(self.snapshot.head_rv);
                            if current_rv > 0 && self.snapshot.observed_at_ms > 0 {
                                tasks.push(off_thread_task(
                                    move || {
                                        client::poll_watch_or_resync_for_connection(
                                            &url, current_rv, &conn,
                                        )
                                    },
                                    move |outcome| Message::WatchChecked(ep_gen, outcome),
                                ));
                            } else {
                                tasks.push(off_thread_task(
                                    move || {
                                        Box::new(client::fetch_snapshot_for_connection(&url, &conn))
                                    },
                                    move |snap| Message::SnapshotLoaded(ep_gen, snap),
                                ));
                            }
                        }
                        if self.url.starts_with("https://") {
                            self.sse_listening = true;
                            let sse_url = self.url.clone();
                            tasks.push(off_thread_task(
                                move || client::wait_next_sse_event(&sse_url),
                                move |ev| Message::SseEventArrived(ep_gen, ev),
                            ));
                        }
                        Task::batch(tasks)
                    }
                    Err(err) => {
                        self.sse_live = false;
                        if err.contains("TLS certificate") && self.snapshot.error.is_none() {
                            self.notice = Some(err);
                        }
                        Task::none()
                    }
                }
            }
            Message::KeyPressed(key, modifiers) => {
                // When the embedded Rio terminal is open and interactively focused, every keystroke
                // belongs exclusively to the terminal (never trigger Cockpit global shortcuts).
                if self.tab == CockpitTab::Panes
                    && self.rio_session.is_some()
                    && self.rio_interactive
                    && self.rio_focused
                {
                    return Task::none();
                }
                if matches!(key, Key::Named(keyboard::key::Named::Escape)) {
                    if self.pending.is_some() {
                        self.pending = None;
                        self.notice = Some("Cancelled.".to_owned());
                    } else if self.mq_eject_confirm_open {
                        self.mq_eject_confirm_open = false;
                        self.mq_eject_reason.clear();
                    } else if self.modules_drawer_open {
                        self.modules_drawer_open = false;
                    } else if self.tab == CockpitTab::Editor
                        && self.graph_editor.wiring_source().is_some()
                    {
                        self.graph_editor.cancel_wiring();
                    } else if !self.filter.is_empty() {
                        self.filter.clear();
                    }
                    return Task::none();
                }
                // Require Command/Ctrl without Alt so AltGr international typing or Alt-chords
                // inside text inputs/editors never accidentally trigger Cockpit shortcuts.
                let cmd = modifiers.command() && !modifiers.alt();
                if matches!(key, Key::Named(keyboard::key::Named::Tab)) && cmd {
                    let target = if modifiers.shift() {
                        let enabled = self.modules.enabled_tabs();
                        enabled
                            .iter()
                            .position(|t| *t == self.tab)
                            .and_then(|pos| {
                                let prev = if pos == 0 {
                                    enabled.len().saturating_sub(1)
                                } else {
                                    pos - 1
                                };
                                enabled.get(prev).copied()
                            })
                            .unwrap_or_else(|| self.modules.next_enabled(self.tab))
                    } else {
                        self.modules.next_enabled(self.tab)
                    };
                    return self.update(Message::SelectTab(target));
                }
                if cmd && let Key::Character(ref ch) = key {
                    match ch.as_str() {
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" if !modifiers.shift() => {
                            if let Ok(idx) = ch.parse::<usize>()
                                && let Some(target) = self.modules.tab_for_hotkey(idx)
                            {
                                return self.update(Message::SelectTab(target));
                            }
                        }
                        "m" | "M" if !modifiers.shift() => {
                            self.modules_drawer_open = !self.modules_drawer_open;
                            return Task::none();
                        }
                        "r" | "R" if !modifiers.shift() => return self.update(Message::RefreshNow),
                        "f" | "F"
                            if !modifiers.shift()
                                && !matches!(self.tab, CockpitTab::Egglog | CockpitTab::Editor) =>
                        {
                            return text_input::focus(filter_input_id());
                        }
                        "z" | "Z" if self.tab == CockpitTab::Editor => {
                            if modifiers.shift() || ch.as_str() == "Z" {
                                let _ = self.graph_editor.redo();
                            } else {
                                let _ = self.graph_editor.undo();
                            }
                            return Task::none();
                        }
                        "y" | "Y" if !modifiers.shift() && self.tab == CockpitTab::Editor => {
                            let _ = self.graph_editor.redo();
                            return Task::none();
                        }
                        "d" | "D" if !modifiers.shift() => {
                            self.dark_mode = !self.dark_mode;
                            return Task::none();
                        }
                        _ => {}
                    }
                }
                Task::none()
            }
            Message::SelectTab(tab) => {
                if !self.modules.is_enabled(tab) {
                    return Task::none();
                }
                let detached_rio = if tab != CockpitTab::Panes {
                    self.detach_rio_session()
                } else {
                    false
                };
                if tab == CockpitTab::Egglog && self.egglog_editor.is_none() {
                    self.egglog_editor =
                        Some(text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW));
                }
                self.tab = tab;
                let mut tasks = Vec::new();
                if detached_rio {
                    tasks.push(self.presence_heartbeat_task());
                }
                if tab == CockpitTab::Cairn
                    && self.snapshot.projects.is_empty()
                    && self.snapshot.cairn_changes.is_empty()
                    && !self.loading
                {
                    tasks.push(self.update(Message::RefreshNow));
                }
                Task::batch(tasks)
            }
            Message::ToggleModulesDrawer => {
                self.modules_drawer_open = !self.modules_drawer_open;
                Task::none()
            }
            Message::ToggleModule(tab) => {
                if !self.modules.toggle(tab) {
                    self.notice =
                        Some("At least one cockpit module must remain enabled.".to_owned());
                    return Task::none();
                }
                if tab == CockpitTab::Egglog {
                    if self.modules.is_enabled(CockpitTab::Egglog) {
                        self.egglog_editor.get_or_insert_with(|| {
                            text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW)
                        });
                    } else {
                        self.egglog_editor = None;
                        self.egglog_output = None;
                        self.egglog_inflight = false;
                    }
                }
                let next_tab = self.modules.ensure_active_tab(self.tab);
                if next_tab != self.tab {
                    if self.tab == CockpitTab::Panes {
                        self.detach_rio_session();
                    }
                    self.tab = next_tab;
                }
                save_persisted_modules(&self.modules);
                let verb = if self.modules.is_enabled(tab) {
                    "Enabled"
                } else {
                    "Disabled"
                };
                self.notice = Some(format!("{verb} {} module.", tab_label(tab)));
                Task::none()
            }
            Message::ResetModulesDefault => {
                self.modules = CockpitModuleConfig::default();
                self.egglog_editor = None;
                self.egglog_output = None;
                self.egglog_inflight = false;
                let next_tab = self.modules.ensure_active_tab(self.tab);
                if next_tab != self.tab {
                    if self.tab == CockpitTab::Panes {
                        self.detach_rio_session();
                    }
                    self.tab = next_tab;
                }
                save_persisted_modules(&self.modules);
                self.notice =
                    Some("Reset cockpit modules to defaults (Egglog Verifier off).".to_owned());
                Task::none()
            }
            Message::SwitchEndpoint(next_url) => {
                self.endpoint_gen = self.endpoint_gen.saturating_add(1);
                let ep_gen = self.endpoint_gen;
                self.tick_count = 0;
                self.url = next_url.trim().trim_end_matches('/').to_owned();
                self.pending = None;
                self.conflict_banner = None;
                self.notice = None;
                client::clear_etag_cache();
                self.active_hc_connection = HC_ALL_CONNECTION_ID.to_owned();
                self.hc_show_register_form = false;
                self.hc_register_form = HcConnectionRegisterForm::default();
                self.detach_rio_session();
                self.work_inspected_key = None;
                self.cairn_inspected = None;
                self.cairn_detail = None;
                self.cairn_detail_loading = false;
                self.cairn_validation = None;
                self.cairn_archived_loaded = false;
                self.cairn_archived_loading = false;
                self.cairn_archived_changes.clear();
                self.cairn_sync_inflight = false;
                self.slurm_cairn_dag_inflight = false;
                self.slurm_cairn_dag_form.last_wave = None;
                self.slurm_selected_job_id = None;
                self.slurm_job_detail = None;
                self.slurm_job_detail_loading = false;
                self.slurm_job_detail_error = None;
                self.egglog_inflight = false;
                self.remediation_preview = None;
                self.live_policy = None;
                self.autoscale_decision = None;
                self.last_watch_rv = 0;
                self.sse_live = false;
                self.sse_listening = false;
                self.loading = true;
                self.snapshot = CockpitSnapshot {
                    dispatch_state: "connecting".to_owned(),
                    ..CockpitSnapshot::default()
                };
                self.gauges = GaugeAnimator::default();
                let url = self.url.clone();
                let mut tasks = vec![off_thread_task(
                    move || Box::new(client::fetch_snapshot(&url)),
                    move |snap| Message::SnapshotLoaded(ep_gen, snap),
                )];
                if self.url.starts_with("https://") {
                    self.sse_listening = true;
                    let sse_url = self.url.clone();
                    tasks.push(off_thread_task(
                        move || client::wait_next_sse_event(&sse_url),
                        move |res| Message::SseEventArrived(ep_gen, res),
                    ));
                }
                Task::batch(tasks)
            }
            Message::ToggleTheme => {
                self.dark_mode = !self.dark_mode;
                Task::none()
            }
            Message::DismissNotice => {
                self.notice = None;
                Task::none()
            }
            Message::DismissConflict => {
                self.conflict_banner = None;
                Task::none()
            }
            Message::ReloadAfterConflict => {
                self.conflict_banner = None;
                self.notice = Some("Reloading latest state from coordinator…".to_owned());
                client::clear_etag_cache();
                let ep_gen = self.endpoint_gen;
                let url = self.url.clone();
                let conn = self.active_hc_connection.clone();
                self.loading = true;
                let mut tasks = vec![
                    self.invalidate_cairn_archived_cache(),
                    off_thread_task(
                        move || Box::new(client::fetch_snapshot_for_connection(&url, &conn)),
                        move |snap| Message::SnapshotLoaded(ep_gen, snap),
                    ),
                ];
                if let Some((repo, change_id, archived)) = &self.cairn_inspected {
                    let detail_url = self.url.clone();
                    let detail_repo = repo.clone();
                    let detail_id = change_id.clone();
                    let map_repo = repo.clone();
                    let map_id = change_id.clone();
                    let detail_arch = *archived;
                    tasks.push(off_thread_task(
                        move || {
                            client::fetch_cairn_detail(
                                &detail_url,
                                &detail_repo,
                                &detail_id,
                                detail_arch,
                            )
                        },
                        move |r| {
                            Message::CairnDetailLoaded(ep_gen, map_repo.clone(), map_id.clone(), r)
                        },
                    ));
                }
                if let Some(session) = &self.rio_session {
                    let ctrl_url = self.url.clone();
                    let machine = session.machine.clone();
                    let pane_id = session.pane_id.clone();
                    tasks.push(off_thread_task(
                        move || client::fetch_pane_control(&ctrl_url, &machine, &pane_id),
                        move |res| Message::PaneControlLoaded(ep_gen, res),
                    ));
                }
                Task::batch(tasks)
            }
            Message::FilterChanged(value) => {
                self.filter = value;
                Task::none()
            }
            Message::NudgeChanged(value) => {
                self.nudge_text = value;
                Task::none()
            }
            Message::FinalizerReasonChanged(value) => {
                self.finalizer_reason = value;
                Task::none()
            }
            Message::RequestMutation(mutation) => {
                if let PendingMutation::MergeTrainDequeue { reason, .. } = &mutation
                    && let Err(err) = normalize_merge_train_dequeue_reason(reason)
                {
                    self.notice = Some(err);
                    return Task::none();
                }
                self.pending = Some(mutation);
                Task::none()
            }
            Message::CancelMutation => {
                self.pending = None;
                self.notice = None;
                Task::none()
            }
            Message::ConfirmMutation => {
                let Some(mutation) = self.pending.take() else {
                    return Task::none();
                };
                if let Err(reason) =
                    check_freshness(self.snapshot.observed_at_ms, client::unix_now_ms())
                {
                    self.notice = Some(reason);
                    return Task::none();
                }
                let url = self.url.clone();
                let conn = self.active_hc_connection.clone();
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::execute_mutation_for_connection(&url, &mutation, &conn),
                    move |res| Message::MutationFinished(ep_gen, res),
                )
            }
            Message::MutationFinished(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                match res {
                    Ok(outcome) => {
                        self.notice = Some(outcome.message.clone());
                        if let Some(policy) = outcome.live_policy {
                            self.live_policy = Some(policy);
                        }
                        if let Some(decision) = outcome.autoscale_decision {
                            self.autoscale_decision = Some(decision);
                        }
                        if let Some(validation) = outcome.cairn_validation {
                            self.cairn_validation = Some(validation);
                        }
                        if let Some(wave) = outcome.slurm_cairn_dag_wave {
                            self.slurm_cairn_dag_form.last_wave = Some(wave);
                            self.slurm_cairn_dag_open = true;
                        }
                        if let Some(profile) = outcome.registered_hc_connection {
                            self.hc_show_register_form = false;
                            self.hc_register_form = HcConnectionRegisterForm::default();
                            self.active_hc_connection = profile.id;
                            self.detach_rio_session();
                        }
                        if let Some(removed_id) = outcome.removed_hc_connection_id
                            && self.active_hc_connection.eq_ignore_ascii_case(&removed_id)
                        {
                            self.active_hc_connection = HC_ALL_CONNECTION_ID.to_owned();
                            self.detach_rio_session();
                        }
                        let mut invalidated_archived = false;
                        if outcome.message.starts_with("Archived Cairn change") {
                            invalidated_archived = true;
                            if let Some((_, _, archived)) = &mut self.cairn_inspected {
                                *archived = true;
                            }
                        }
                        if outcome.message.starts_with("Enqueued PR #") {
                            self.mq_show_enqueue_form = false;
                            self.mq_enqueue_form = MergeTrainEnqueueForm::default();
                        }
                        if outcome.message.starts_with("Dequeued PR #") {
                            self.mq_eject_confirm_open = false;
                            self.mq_eject_reason.clear();
                        }
                        if outcome.message == "Merge train paused." {
                            self.mq_pause_reason.clear();
                        }
                        self.loading = true;
                        let url = self.url.clone();
                        let conn = self.active_hc_connection.clone();
                        let mut tasks = vec![off_thread_task(
                            move || Box::new(client::fetch_snapshot_for_connection(&url, &conn)),
                            move |snap| Message::SnapshotLoaded(ep_gen, snap),
                        )];
                        if invalidated_archived {
                            tasks.push(self.invalidate_cairn_archived_cache());
                        }
                        if let Some((repo, change_id, archived)) = &self.cairn_inspected {
                            let detail_url = self.url.clone();
                            let detail_repo = repo.clone();
                            let detail_id = change_id.clone();
                            let map_repo = repo.clone();
                            let map_id = change_id.clone();
                            let detail_arch = *archived;
                            tasks.push(off_thread_task(
                                move || {
                                    client::fetch_cairn_detail(
                                        &detail_url,
                                        &detail_repo,
                                        &detail_id,
                                        detail_arch,
                                    )
                                },
                                move |r| {
                                    Message::CairnDetailLoaded(
                                        ep_gen,
                                        map_repo.clone(),
                                        map_id.clone(),
                                        r,
                                    )
                                },
                            ));
                        }
                        Task::batch(tasks)
                    }
                    Err(MutationError::Conflict(banner)) => {
                        self.notice = None;
                        self.conflict_banner = Some(banner);
                        Task::none()
                    }
                    Err(MutationError::Message(err)) => {
                        self.notice = Some(format!("Action failed: {err}"));
                        Task::none()
                    }
                }
            }
            Message::PreviewRemediation => {
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                self.notice = Some("Running read-only remediation dry-run...".to_owned());
                let payload = serde_json::json!({
                    "report": {
                        "repository": "onixresearch/kiln",
                        "branch": "main",
                        "revision": "HEAD",
                        "candidate_id": "cockpit-dry-run",
                        "source": { "kind": "nix_eval" },
                        "error_summary": "cockpit dry-run remediation probe"
                    }
                });
                off_thread_task(
                    move || client::fetch_remediation_plan(&url, payload),
                    move |res| Message::RemediationPreviewed(ep_gen, res),
                )
            }
            Message::RemediationPreviewed(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                match res {
                    Ok(preview) => {
                        self.notice = Some(format!(
                            "Remediation dry-run: {} ({})",
                            preview.action,
                            abbreviate_id(&preview.fingerprint, 12),
                        ));
                        self.remediation_preview = Some(preview);
                    }
                    Err(err) => {
                        self.notice = Some(format!("Remediation dry-run unavailable: {err}"));
                    }
                }
                Task::none()
            }
            Message::SelectComputeScaleProvider(provider) => {
                self.compute_scale_provider = provider;
                Task::none()
            }
            Message::PlanComputeScale => {
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let provider = compute_provider_wire_str(self.compute_scale_provider);
                let (queue_depth, active_workers, idle_workers, pressure_permille) =
                    live_scale_observation(&self.snapshot);
                self.notice = Some(format!(
                    "Running read-only compute autoscale plan ({provider})..."
                ));
                let payload = build_compute_scale_payload(&ComputeScaleInput {
                    pool_id: DEFAULT_AUTOSCALE_POOL_ID,
                    provider,
                    min_workers: DEFAULT_AUTOSCALE_MIN_WORKERS,
                    max_workers: DEFAULT_AUTOSCALE_MAX_WORKERS,
                    queue_depth,
                    active_workers,
                    idle_workers,
                    pressure_permille,
                });
                off_thread_task(
                    move || client::fetch_compute_scale_plan(&url, payload),
                    move |res| Message::ComputeScalePlanned(ep_gen, res),
                )
            }
            Message::ComputeScalePlanned(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                match res {
                    Ok(decision) => {
                        self.notice = Some(format!(
                            "Scale plan [{}]: {} ({} -> {}, delta {})",
                            decision.pool_id,
                            decision.action,
                            decision.current_workers,
                            decision.target_workers,
                            decision.delta
                        ));
                        self.autoscale_decision = Some(decision);
                    }
                    Err(err) => {
                        self.notice = Some(format!("Scale plan unavailable: {err}"));
                    }
                }
                Task::none()
            }
            Message::ClaimRenewSessionInputChanged(value) => {
                self.claim_renew_session_input = value;
                Task::none()
            }
            Message::RequestRenewSession(explicit_session) => {
                match self.prove_renew_session(explicit_session.as_deref()) {
                    Ok(mutation) => {
                        if let PendingMutation::RenewSession { witness, .. } = &mutation {
                            self.claim_renew_session_input = witness.as_inner().session.clone();
                        }
                        self.update(Message::RequestMutation(mutation))
                    }
                    Err(err) => {
                        self.notice = Some(err);
                        Task::none()
                    }
                }
            }
            Message::SlurmPartitionChanged(value) => {
                self.slurm_submit_form.partition = value;
                Task::none()
            }
            Message::SlurmCpusChanged(value) => {
                self.slurm_submit_form.cpus = value;
                Task::none()
            }
            Message::SlurmMemChanged(value) => {
                self.slurm_submit_form.mem_mb = value;
                Task::none()
            }
            Message::SlurmGpusChanged(value) => {
                self.slurm_submit_form.gpus = value;
                Task::none()
            }
            Message::SlurmTimeChanged(value) => {
                self.slurm_submit_form.time_min = value;
                Task::none()
            }
            Message::SlurmCommandChanged(value) => {
                self.slurm_submit_form.command = value;
                Task::none()
            }
            Message::SubmitSlurmJobForm => match self.prove_slurm_submit_form() {
                Ok(mutation) => self.update(Message::RequestMutation(mutation)),
                Err(err) => {
                    self.notice = Some(err);
                    Task::none()
                }
            },
            Message::SetWorkSubView(sub) => {
                self.work_sub_view = sub;
                if sub == WorkQueueSubView::LiveSlurm {
                    if self.slurm_selected_job_id.is_none()
                        && let Some(first_id) = self
                            .snapshot
                            .slurm_status
                            .as_ref()
                            .and_then(|s| s.jobs.first())
                            .map(|j| j.external_ref.clone())
                    {
                        self.slurm_selected_job_id = Some(first_id);
                    }
                    self.update(Message::RefreshSlurmLive)
                } else {
                    Task::none()
                }
            }
            Message::SetSlurmJobFilter(filter) => {
                self.slurm_job_filter = filter;
                Task::none()
            }
            Message::SelectSlurmJob(job_id) => {
                let trimmed = job_id.trim().to_owned();
                if trimmed.is_empty() {
                    return Task::none();
                }
                self.tab = CockpitTab::Work;
                self.work_sub_view = WorkQueueSubView::LiveSlurm;
                self.slurm_selected_job_id = Some(trimmed.clone());
                self.slurm_job_detail_loading = true;
                self.slurm_job_detail_error = None;
                let ep_gen = self.endpoint_gen;
                let url = self.url.clone();
                let target_id = trimmed.clone();
                off_thread_task(
                    move || client::fetch_slurm_job_detail(&url, &target_id),
                    move |res| Message::SlurmJobDetailLoaded(ep_gen, trimmed.clone(), res),
                )
            }
            Message::SlurmLookupJobInputChanged(value) => {
                self.slurm_lookup_job_input = value;
                Task::none()
            }
            Message::InspectSlurmLookupJob => {
                match validate_slurm_job_id(&self.slurm_lookup_job_input) {
                    Ok(valid_id) => self.update(Message::SelectSlurmJob(valid_id)),
                    Err(err) => {
                        self.slurm_job_detail_error = Some(err);
                        Task::none()
                    }
                }
            }
            Message::SetSlurmLogStream(stream) => {
                self.slurm_log_stream = stream;
                Task::none()
            }
            Message::ToggleSlurmLiveTail => {
                self.slurm_live_tail = !self.slurm_live_tail;
                if self.slurm_live_tail {
                    self.update(Message::RefreshSlurmLive)
                } else {
                    Task::none()
                }
            }
            Message::ToggleSlurmWorkSubmitForm => {
                self.slurm_work_submit_open = !self.slurm_work_submit_open;
                Task::none()
            }
            Message::RefreshSlurmLive | Message::SlurmLiveTick => {
                let ep_gen = self.endpoint_gen;
                let url = self.url.clone();
                let mut tasks = vec![off_thread_task(
                    move || client::fetch_slurm_status_live(&url),
                    move |res| Message::SlurmStatusLoaded(ep_gen, res),
                )];
                if let Some(job_id) = self.slurm_selected_job_id.clone()
                    && !self.slurm_job_detail_loading
                {
                    self.slurm_job_detail_loading = true;
                    let detail_url = self.url.clone();
                    let target_id = job_id.clone();
                    tasks.push(off_thread_task(
                        move || client::fetch_slurm_job_detail(&detail_url, &target_id),
                        move |res| Message::SlurmJobDetailLoaded(ep_gen, job_id.clone(), res),
                    ));
                }
                Task::batch(tasks)
            }
            Message::SlurmStatusLoaded(ep_gen, result) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                if let Ok(status) = result {
                    self.snapshot.slurm_status = status;
                    if self.slurm_selected_job_id.is_none()
                        && self.tab == CockpitTab::Work
                        && self.work_sub_view == WorkQueueSubView::LiveSlurm
                        && let Some(first_id) = self
                            .snapshot
                            .slurm_status
                            .as_ref()
                            .and_then(|s| s.jobs.first())
                            .map(|j| j.external_ref.clone())
                    {
                        return self.update(Message::SelectSlurmJob(first_id));
                    }
                }
                Task::none()
            }
            Message::SlurmJobDetailLoaded(ep_gen, job_id, result) => {
                if ep_gen != self.endpoint_gen
                    || self.slurm_selected_job_id.as_deref() != Some(job_id.as_str())
                {
                    return Task::none();
                }
                self.slurm_job_detail_loading = false;
                match result {
                    Ok(detail) => {
                        self.slurm_job_detail = Some(detail);
                        self.slurm_job_detail_error = None;
                    }
                    Err(err) => {
                        self.slurm_job_detail_error = Some(err);
                    }
                }
                Task::none()
            }
            Message::CopySlurmJobLog => {
                if let Some(detail) = &self.slurm_job_detail {
                    let body = format_slurm_job_log_text(detail, self.slurm_log_stream);
                    self.notice = Some(format!(
                        "Copied Slurm job {} {} log to clipboard.",
                        abbreviate_id(&detail.job.external_ref, 14),
                        self.slurm_log_stream.label()
                    ));
                    iced::clipboard::write(body)
                } else {
                    self.notice = Some("Select a Slurm job first to copy its logs.".to_owned());
                    Task::none()
                }
            }
            Message::SelectHcConnection(next_id) => {
                let effective = effective_hc_connections(&self.snapshot.hc_connections);
                let target = resolve_active_hc_connection(&next_id, &effective);
                self.active_hc_connection = target.clone();
                if self
                    .rio_session
                    .as_ref()
                    .is_some_and(|s| !s.connection_id.eq_ignore_ascii_case(&target))
                {
                    self.detach_rio_session();
                }
                let badge = format_hc_connection_header_badge(&target, &effective);
                self.notice = Some(format!("Switched terminal view to {badge}; loading panes…"));
                self.refresh_panes_for_active_connection()
            }
            Message::HcWindowsLoaded(ep_gen, conn_id, res) => {
                if ep_gen != self.endpoint_gen
                    || !conn_id.eq_ignore_ascii_case(&self.active_hc_connection)
                {
                    return Task::none();
                }
                match res {
                    Ok((panes, pane_meta)) => {
                        let count = panes.len();
                        self.snapshot.panes = panes;
                        self.snapshot.pane_meta = pane_meta;
                        let badge = format_hc_connection_header_badge(
                            &conn_id,
                            &self.snapshot.hc_connections,
                        );
                        self.notice = Some(format!("{badge}: {count} pane(s) loaded."));
                    }
                    Err(err) => {
                        self.notice = Some(format!("Failed to load panes for '{conn_id}': {err}"));
                    }
                }
                Task::none()
            }
            Message::ToggleHcRegisterForm => {
                self.hc_show_register_form = !self.hc_show_register_form;
                Task::none()
            }
            Message::HcRegisterLabelChanged(value) => {
                self.hc_register_form.label = value;
                Task::none()
            }
            Message::HcRegisterSocketChanged(value) => {
                self.hc_register_form.socket_path = value;
                Task::none()
            }
            Message::HcRegisterHerdrMachineChanged(value) => {
                self.hc_register_form.herdr_machine = value;
                Task::none()
            }
            Message::HcRegisterMachineChanged(value) => {
                self.hc_register_form.machine = value;
                Task::none()
            }
            Message::SubmitHcRegister => {
                match self.prove_hc_register_form() {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::RequestRemoveHcConnection(id, label) => {
                match self.prove_hc_remove(&id, &label) {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::OpenRioPane(machine, pane_id) => {
                // Stop & reap any previous local `hc attach` PTY or SSE stream before attaching anew.
                self.rio_session = None;
                let conn = self.active_hc_connection.clone();
                let socket_path = self.active_hc_socket_path();
                let terminal_id = self
                    .snapshot
                    .pane_meta
                    .get(&pane_meta_key(&machine, &pane_id))
                    .and_then(|m| m.terminal_id.clone());
                let stream_url = client::build_pane_stream_url(
                    &self.url,
                    &machine,
                    &pane_id,
                    !self.rio_interactive,
                    &conn,
                );
                let auth_header = client::auth_header_value();
                let prefer_coordinator_stream = self.url.starts_with("https://")
                    || (!conn.eq_ignore_ascii_case(HC_ALL_CONNECTION_ID) && socket_path.is_none());
                let session = HcRioSession::open_with_transport(
                    &machine,
                    &pane_id,
                    terminal_id.as_deref(),
                    self.rio_interactive,
                    self.rio_cols,
                    self.rio_rows,
                    stream_url,
                    auth_header,
                    prefer_coordinator_stream,
                    &conn,
                    socket_path.as_deref(),
                );
                let transport = session.transport;
                let needs_http =
                    transport == HcTransportKind::HttpSnapshot || session.needs_http_fallback;
                let target = session.target_address.clone();
                self.rio_focused = self.rio_interactive;
                self.rio_selection_text = None;
                self.rio_cursor_blink_ticks = 0;
                self.pane_control = None;
                self.pane_control_renew_inflight = false;
                self.rio_session = Some(session);

                let ep_gen = self.endpoint_gen;
                let ctrl_url = self.url.clone();
                let ctrl_machine = machine.clone();
                let ctrl_pane = pane_id.clone();
                let mut tasks = vec![
                    off_thread_task(
                        move || client::fetch_pane_control(&ctrl_url, &ctrl_machine, &ctrl_pane),
                        move |res| Message::PaneControlLoaded(ep_gen, res),
                    ),
                    self.presence_heartbeat_task(),
                ];

                if needs_http {
                    let url = self.url.clone();
                    let capture_conn = conn;
                    self.pane_capture_inflight = true;
                    self.capture_in_flight = Some((machine.clone(), pane_id.clone()));
                    self.notice = Some(format!("Rio HTTP capture {machine}:{pane_id}..."));
                    tasks.push(off_thread_task(
                        move || client::capture_pane(&url, &machine, &pane_id, &capture_conn),
                        move |res| Message::PaneCaptured(ep_gen, false, res),
                    ));
                } else {
                    self.pane_capture_inflight = false;
                    self.capture_in_flight = None;
                    let transport_str = transport.badge_label();
                    self.notice = Some(format!(
                        "Attached Rio {} ({transport_str}) to {target}",
                        if self.rio_interactive {
                            "INTERACTIVE"
                        } else {
                            "OBSERVE"
                        }
                    ));
                }
                Task::batch(tasks)
            }
            Message::PaneControlLoaded(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                if let Ok(state) = res
                    && let Some(session) = &self.rio_session
                    && session.machine == state.machine
                    && session.pane_id == state.pane_id
                {
                    self.pane_control = Some(state);
                }
                Task::none()
            }
            Message::AcquirePaneControl(force) => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let auth = self.caller_auth_context();
                let holder = self.current_pane_control_holder();
                let now_ms = client::unix_now_ms();
                let witness = match prove_pane_control_acquire(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                    force,
                ) {
                    Ok(w) => w,
                    Err(block) => {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                };
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::acquire_pane_control(&url, &witness, None),
                    move |res| Message::PaneControlMutated(ep_gen, res),
                )
            }
            Message::ReleasePaneControl(force) => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let auth = self.caller_auth_context();
                if force && !auth.is_admin() {
                    self.notice = Some(
                        "Insufficient role permission to force-release pane control.".to_owned(),
                    );
                    return Task::none();
                }
                let holder = self.current_pane_control_holder();
                let now_ms = client::unix_now_ms();
                let witness = match prove_pane_control_release(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                ) {
                    Ok(w) => w,
                    Err(block) => {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                };
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::release_pane_control(&url, &witness, force),
                    move |res| Message::PaneControlMutated(ep_gen, res),
                )
            }
            Message::PaneControlMutated(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                match res {
                    Ok(state) => {
                        let status_msg = match &state.controller {
                            Some(holder) => {
                                format!("Pane control held by {} (fence {}).", holder, state.fence)
                            }
                            None => format!(
                                "Released pane control on {}:{}.",
                                state.machine, state.pane_id
                            ),
                        };
                        if let Some(session) = &self.rio_session
                            && session.machine == state.machine
                            && session.pane_id == state.pane_id
                        {
                            self.pane_control = Some(state);
                        }
                        self.conflict_banner = None;
                        self.notice = Some(status_msg);
                    }
                    Err(MutationError::Conflict(banner)) => {
                        self.notice = None;
                        self.conflict_banner = Some(banner);
                    }
                    Err(MutationError::Message(err)) => {
                        self.notice = Some(format!("Pane control failed: {err}"));
                    }
                }
                Task::none()
            }
            Message::PaneControlAutoRenewed(ep_gen, machine, pane_id, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                let still_attached = self
                    .rio_session
                    .as_ref()
                    .is_some_and(|s| s.machine == machine && s.pane_id == pane_id);
                if still_attached {
                    self.pane_control_renew_inflight = false;
                }
                match res {
                    Ok(state) => {
                        if let Some(session) = &self.rio_session
                            && session.machine == state.machine
                            && session.pane_id == state.pane_id
                        {
                            self.pane_control = Some(state);
                        }
                    }
                    Err(MutationError::Conflict(banner)) => {
                        if still_attached {
                            self.conflict_banner = Some(banner);
                        }
                    }
                    Err(MutationError::Message(_)) => {}
                }
                Task::none()
            }
            Message::PresenceHeartbeatSent(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                if let Ok(entry) = res {
                    if let Some(existing) = self.snapshot.presence.iter_mut().find(|p| {
                        p.principal == entry.principal
                            && p.machine_of_caller == entry.machine_of_caller
                    }) {
                        *existing = entry;
                    } else {
                        self.snapshot.presence.push(entry);
                    }
                }
                Task::none()
            }
            Message::RioPtyTick => {
                if self.rio_interactive && self.rio_focused {
                    self.rio_cursor_blink_ticks = self.rio_cursor_blink_ticks.wrapping_add(1) % 32;
                } else {
                    self.rio_cursor_blink_ticks = 0;
                }
                let mut trigger_http_fallback: Option<(String, String, String)> = None;
                if let Some(session) = &mut self.rio_session {
                    session.drain_pty_events();
                    if session.needs_http_fallback && !self.pane_capture_inflight {
                        session.needs_http_fallback = false;
                        trigger_http_fallback = Some((
                            session.machine.clone(),
                            session.pane_id.clone(),
                            session.connection_id.clone(),
                        ));
                    }
                }
                if let Some((machine, pane_id, conn)) = trigger_http_fallback {
                    let url = self.url.clone();
                    let ep_gen = self.endpoint_gen;
                    self.pane_capture_inflight = true;
                    self.capture_in_flight = Some((machine.clone(), pane_id.clone()));
                    return off_thread_task(
                        move || client::capture_pane(&url, &machine, &pane_id, &conn),
                        move |res| Message::PaneCaptured(ep_gen, false, res),
                    );
                }
                Task::none()
            }
            Message::RioAction(action) => match action {
                RioTerminalAction::FocusChanged(focused) => {
                    self.rio_focused = focused;
                    if focused {
                        self.rio_cursor_blink_ticks = 0;
                    }
                    Task::none()
                }
                RioTerminalAction::Resized { cols, rows } => {
                    self.rio_cols = cols;
                    self.rio_rows = rows;
                    if let Some(session) = &mut self.rio_session {
                        session.resize(cols, rows);
                    }
                    Task::none()
                }
                RioTerminalAction::ScrollLines(delta) => {
                    if let Some(session) = &mut self.rio_session {
                        session.scroll(delta);
                    }
                    Task::none()
                }
                RioTerminalAction::ScrollToBottom => {
                    if let Some(session) = &mut self.rio_session {
                        session.scroll_to_bottom();
                    }
                    Task::none()
                }
                RioTerminalAction::SelectionChanged(selected) => {
                    self.rio_selection_text = selected;
                    Task::none()
                }
                RioTerminalAction::CopyRequested(selected) => {
                    let text = selected
                        .or_else(|| self.rio_selection_text.clone())
                        .or_else(|| {
                            self.rio_session
                                .as_ref()
                                .map(|s| s.grid.plain_text())
                                .filter(|t| !t.is_empty())
                        });
                    if let Some(content) = text {
                        self.notice = Some(format!(
                            "Copied {} byte(s) from Rio terminal to clipboard.",
                            content.len()
                        ));
                        clipboard::write(content)
                    } else {
                        self.notice =
                            Some("Rio terminal viewport is empty; nothing to copy.".to_owned());
                        Task::none()
                    }
                }
                RioTerminalAction::PasteRequested => {
                    if !self.rio_interactive {
                        return Task::none();
                    }
                    let Some(session) = &self.rio_session else {
                        return Task::none();
                    };
                    let auth = self.caller_auth_context();
                    let holder = self.current_pane_control_holder();
                    let now_ms = client::unix_now_ms();
                    if let Err(block) = prove_pane_window_input(
                        &auth,
                        &session.machine,
                        &session.pane_id,
                        holder.as_ref(),
                        now_ms,
                        PaneInputKind::Paste,
                        Some("x"),
                    ) {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                    clipboard::read().map(Message::RioClipboardLoaded)
                }
                RioTerminalAction::KeyInput(bytes) => {
                    if !self.rio_interactive {
                        return Task::none();
                    }
                    let Some(session) = &self.rio_session else {
                        return Task::none();
                    };
                    let auth = self.caller_auth_context();
                    let holder = self.current_pane_control_holder();
                    let now_ms = client::unix_now_ms();
                    let machine = session.machine.clone();
                    let pane_id = session.pane_id.clone();
                    let conn = session.connection_id.clone();
                    let is_live_pty = session.transport == HcTransportKind::LivePty;
                    let op = map_vt_bytes_to_window_op(&bytes);
                    let witness_result = match &op {
                        Some(WindowKeyOrText::Interrupt) => prove_pane_window_input(
                            &auth,
                            &machine,
                            &pane_id,
                            holder.as_ref(),
                            now_ms,
                            PaneInputKind::Interrupt,
                            None,
                        ),
                        Some(WindowKeyOrText::Keys(keys)) => {
                            let joined = keys.join(" ");
                            prove_pane_window_input(
                                &auth,
                                &machine,
                                &pane_id,
                                holder.as_ref(),
                                now_ms,
                                PaneInputKind::SendKeys,
                                Some(&joined),
                            )
                        }
                        Some(WindowKeyOrText::SendText(text)) => prove_pane_window_input(
                            &auth,
                            &machine,
                            &pane_id,
                            holder.as_ref(),
                            now_ms,
                            PaneInputKind::SendText,
                            Some(text),
                        ),
                        None if is_live_pty => prove_pane_window_input(
                            &auth,
                            &machine,
                            &pane_id,
                            holder.as_ref(),
                            now_ms,
                            PaneInputKind::Interrupt,
                            None,
                        ),
                        None => return Task::none(),
                    };
                    let witness = match witness_result {
                        Ok(w) => w,
                        Err(block) => {
                            self.notice = Some(block.reason());
                            return Task::none();
                        }
                    };
                    self.rio_cursor_blink_ticks = 0;
                    if let Some(session_mut) = &mut self.rio_session {
                        if session_mut.display_offset > 0 {
                            session_mut.scroll_to_bottom();
                        }
                        if is_live_pty {
                            if let Err(err) = session_mut.write_pty_bytes(&bytes) {
                                self.notice = Some(err);
                            }
                            return Task::none();
                        }
                    }
                    // CoordinatorStream / HTTP snapshot fallback interactive key forwarding.
                    let url = self.url.clone();
                    let ep_gen = self.endpoint_gen;
                    let mutation = match op {
                        Some(WindowKeyOrText::Interrupt) => {
                            PendingMutation::InterruptWindow { witness }
                        }
                        Some(WindowKeyOrText::Keys(keys)) => {
                            PendingMutation::SendWindowKeys { witness, keys }
                        }
                        Some(WindowKeyOrText::SendText(_)) => {
                            PendingMutation::SendWindowText { witness }
                        }
                        None => return Task::none(),
                    };
                    off_thread_task(
                        move || {
                            client::execute_mutation_for_connection(&url, &mutation, &conn)
                                .map(|o| o.message)
                        },
                        move |res| Message::RioWindowOpFinished(ep_gen, res),
                    )
                }
            },
            Message::RioCopy => self.update(Message::RioAction(RioTerminalAction::CopyRequested(
                self.rio_selection_text.clone(),
            ))),
            Message::ToggleRioMode => {
                if !self.rio_interactive
                    && !self
                        .caller_auth_context()
                        .permits_action(crate::core::ApiTokenAction::PaneControl)
                {
                    self.notice = Some(
                        "Read-only token: interactive terminal control requires operator role."
                            .to_owned(),
                    );
                    return Task::none();
                }
                self.rio_interactive = !self.rio_interactive;
                let Some(prev) = self.rio_session.take() else {
                    return Task::none();
                };
                let machine = prev.machine.clone();
                let pane_id = prev.pane_id.clone();
                drop(prev);
                self.update(Message::OpenRioPane(machine, pane_id))
            }
            Message::RioQuickSendChanged(value) => {
                self.rio_quick_send = value;
                Task::none()
            }
            Message::RioQuickSendSubmit => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let auth = self.caller_auth_context();
                let holder = self.current_pane_control_holder();
                let now_ms = client::unix_now_ms();
                let text_to_send = self.rio_quick_send.clone();
                let with_newline = format!("{text_to_send}\n");
                let witness = match prove_pane_window_input(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                    PaneInputKind::SendText,
                    Some(&with_newline),
                ) {
                    Ok(w) => w,
                    Err(block) => {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                };
                let is_live_pty =
                    session.transport == HcTransportKind::LivePty && session.interactive;
                let conn = session.connection_id.clone();
                if is_live_pty {
                    if let Some(session_mut) = &mut self.rio_session {
                        let mut payload = text_to_send.into_bytes();
                        payload.push(b'\r');
                        match session_mut.write_pty_bytes(&payload) {
                            Ok(()) => {
                                self.rio_quick_send.clear();
                            }
                            Err(err) => self.notice = Some(err),
                        }
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowText { witness };
                self.rio_quick_send.clear();
                off_thread_task(
                    move || {
                        client::execute_mutation_for_connection(&url, &mutation, &conn)
                            .map(|o| o.message)
                    },
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioSendCtrlC => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let auth = self.caller_auth_context();
                let holder = self.current_pane_control_holder();
                let now_ms = client::unix_now_ms();
                let witness = match prove_pane_window_input(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                    PaneInputKind::SendKeys,
                    Some("C-c"),
                ) {
                    Ok(w) => w,
                    Err(block) => {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                };
                let is_live_pty =
                    session.transport == HcTransportKind::LivePty && session.interactive;
                let conn = session.connection_id.clone();
                if is_live_pty {
                    if let Some(session_mut) = &mut self.rio_session
                        && let Err(err) = session_mut.write_pty_bytes(b"\x03")
                    {
                        self.notice = Some(err);
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowKeys {
                    witness,
                    keys: vec!["C-c".to_owned()],
                };
                off_thread_task(
                    move || {
                        client::execute_mutation_for_connection(&url, &mutation, &conn)
                            .map(|o| o.message)
                    },
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioSendEsc => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let auth = self.caller_auth_context();
                let holder = self.current_pane_control_holder();
                let now_ms = client::unix_now_ms();
                let witness = match prove_pane_window_input(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                    PaneInputKind::SendKeys,
                    Some("Escape"),
                ) {
                    Ok(w) => w,
                    Err(block) => {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                };
                let is_live_pty =
                    session.transport == HcTransportKind::LivePty && session.interactive;
                let conn = session.connection_id.clone();
                if is_live_pty {
                    if let Some(session_mut) = &mut self.rio_session
                        && let Err(err) = session_mut.write_pty_bytes(b"\x1b")
                    {
                        self.notice = Some(err);
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowKeys {
                    witness,
                    keys: vec!["Escape".to_owned()],
                };
                off_thread_task(
                    move || {
                        client::execute_mutation_for_connection(&url, &mutation, &conn)
                            .map(|o| o.message)
                    },
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioInterruptPane => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let auth = self.caller_auth_context();
                let holder = self.current_pane_control_holder();
                let now_ms = client::unix_now_ms();
                let witness = match prove_pane_window_input(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                    PaneInputKind::Interrupt,
                    None,
                ) {
                    Ok(w) => w,
                    Err(block) => {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                };
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let conn = session.connection_id.clone();
                let mutation = PendingMutation::InterruptWindow { witness };
                off_thread_task(
                    move || {
                        client::execute_mutation_for_connection(&url, &mutation, &conn)
                            .map(|o| o.message)
                    },
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioClipboardLoaded(opt_text) => {
                if !self.rio_interactive {
                    return Task::none();
                }
                let Some(pasted) = opt_text.filter(|s| !s.is_empty()) else {
                    return Task::none();
                };
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let auth = self.caller_auth_context();
                let holder = self.current_pane_control_holder();
                let now_ms = client::unix_now_ms();
                let witness = match prove_pane_window_input(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                    PaneInputKind::Paste,
                    Some(&pasted),
                ) {
                    Ok(w) => w,
                    Err(block) => {
                        self.notice = Some(block.reason());
                        return Task::none();
                    }
                };
                let is_live_pty = session.transport == HcTransportKind::LivePty;
                let conn = session.connection_id.clone();
                if is_live_pty {
                    if let Some(session_mut) = &mut self.rio_session
                        && let Err(err) = session_mut.write_pty_bytes(pasted.as_bytes())
                    {
                        self.notice = Some(err);
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowText { witness };
                off_thread_task(
                    move || {
                        client::execute_mutation_for_connection(&url, &mutation, &conn)
                            .map(|o| o.message)
                    },
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioWindowOpFinished(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                match res {
                    Ok(msg) => {
                        self.notice = Some(msg);
                        if let Some(session) = &self.rio_session
                            && session.transport == HcTransportKind::HttpSnapshot
                            && !self.pane_capture_inflight
                        {
                            let url = self.url.clone();
                            let machine = session.machine.clone();
                            let pane_id = session.pane_id.clone();
                            let conn = session.connection_id.clone();
                            self.pane_capture_inflight = true;
                            return off_thread_task(
                                move || client::capture_pane(&url, &machine, &pane_id, &conn),
                                move |cap_res| Message::PaneCaptured(ep_gen, true, cap_res),
                            );
                        }
                    }
                    Err(MutationError::Conflict(banner)) => {
                        self.notice = None;
                        self.conflict_banner = Some(banner);
                    }
                    Err(MutationError::Message(err)) => {
                        self.notice = Some(format!("Window command failed: {err}"));
                    }
                }
                Task::none()
            }
            Message::DetachRio => {
                let had = self.detach_rio_session();
                if had {
                    self.presence_heartbeat_task()
                } else {
                    Task::none()
                }
            }
            Message::CapturePollTick => {
                if self.tab != CockpitTab::Panes
                    || !self.pane_capture_live
                    || self.pane_capture_inflight
                {
                    return Task::none();
                }
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                if session.transport != HcTransportKind::HttpSnapshot {
                    return Task::none();
                }
                let url = self.url.clone();
                let machine = session.machine.clone();
                let pane_id = session.pane_id.clone();
                let conn = session.connection_id.clone();
                let ep_gen = self.endpoint_gen;
                self.pane_capture_inflight = true;
                off_thread_task(
                    move || client::capture_pane(&url, &machine, &pane_id, &conn),
                    move |res| Message::PaneCaptured(ep_gen, true, res),
                )
            }
            Message::TogglePaneCaptureLive => {
                self.pane_capture_live = !self.pane_capture_live;
                Task::none()
            }
            Message::PaneCaptured(ep_gen, is_poll, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                // Always clear both inflight flags on completion so neither `OPENING…` nor the
                // 3-second HTTP capture poll loop can ever deadlock after fallback or error.
                self.capture_in_flight = None;
                self.pane_capture_inflight = false;
                match res {
                    Ok(cap) => {
                        if let Some(session) = &mut self.rio_session
                            && session.machine == cap.machine
                            && session.pane_id == cap.pane_id
                        {
                            session.apply_http_snapshot(
                                &cap.text,
                                cap.columns,
                                cap.rows,
                                cap.osc_summary.clone(),
                                cap.truncated,
                                cap.format.clone(),
                            );
                            if !is_poll {
                                self.notice =
                                    Some(format!("Loaded Rio HTTP snapshot {}", cap.label));
                            }
                        }
                    }
                    Err(err) => {
                        if !is_poll {
                            self.notice = Some(format!("Capture failed: {err}"));
                        }
                    }
                }
                Task::none()
            }
            Message::SetWorkStatusFilter(filter) => {
                self.work_status_filter = filter;
                Task::none()
            }
            Message::ToggleWorkRepoFilter(repo) => {
                if self.work_repo_filter == repo {
                    self.work_repo_filter = None;
                } else {
                    self.work_repo_filter = repo;
                }
                Task::none()
            }
            Message::ToggleWorkMineOnly => {
                self.work_mine_only = !self.work_mine_only;
                let mine = self.work_mine_only;
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::fetch_work_scoped(&url, mine),
                    move |res| Message::WorkScopedLoaded(ep_gen, res),
                )
            }
            Message::WorkScopedLoaded(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                if let Ok(FetchOutcome::Modified(batch)) = res {
                    self.snapshot.work = batch.work;
                    self.snapshot.work_meta = batch.work_meta;
                    self.snapshot.work_summary = batch.work_summary;
                }
                Task::none()
            }
            Message::CycleWorkSortMode => {
                self.work_sort_mode = self.work_sort_mode.next();
                Task::none()
            }
            Message::ToggleWorkAdmitForm => {
                self.work_show_admit_form = !self.work_show_admit_form;
                Task::none()
            }
            Message::WorkAdmitRepoChanged(val) => {
                self.work_admit_form.repository = val;
                Task::none()
            }
            Message::WorkAdmitTitleChanged(val) => {
                self.work_admit_form.title = val;
                Task::none()
            }
            Message::WorkAdmitOutcomeChanged(val) => {
                self.work_admit_form.requested_outcome = val;
                Task::none()
            }
            Message::WorkAdmitPathsChanged(val) => {
                self.work_admit_form.permitted_paths = val;
                Task::none()
            }
            Message::WorkAdmitPriorityChanged(val) => {
                self.work_admit_form.priority = val;
                Task::none()
            }
            Message::WorkAdmitBudgetChanged(val) => {
                self.work_admit_form.budget_attempts = val;
                Task::none()
            }
            Message::ToggleWorkAdmitInteractive => {
                self.work_admit_form.interactive = !self.work_admit_form.interactive;
                Task::none()
            }
            Message::SubmitWorkAdmit => {
                match self.prove_work_admit_form() {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::ToggleInspectWork(key) => {
                if self.work_inspected_key.as_deref() == Some(key.as_str()) {
                    self.work_inspected_key = None;
                } else {
                    self.work_inspected_key = Some(key);
                }
                Task::none()
            }
            Message::ToggleWorkShowAll => {
                self.work_show_all = !self.work_show_all;
                Task::none()
            }
            Message::ToggleProjectEnrollForm => {
                self.project_show_enroll_form = !self.project_show_enroll_form;
                Task::none()
            }
            Message::ToggleProjectsShowAll => {
                self.projects_show_all = !self.projects_show_all;
                Task::none()
            }
            Message::ProjectEnrollRepoChanged(val) => {
                self.project_enroll_form.repository = val.clone();
                if !self.project_slug_edited {
                    let derived = val
                        .trim()
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_owned();
                    self.project_enroll_form.project = derived;
                }
                Task::none()
            }
            Message::ProjectEnrollSlugChanged(val) => {
                self.project_slug_edited = !val.trim().is_empty();
                self.project_enroll_form.project = val;
                Task::none()
            }
            Message::ProjectEnrollCheckoutChanged(val) => {
                self.project_enroll_form.checkout = val;
                Task::none()
            }
            Message::ToggleProjectEnrollMode => {
                self.project_enroll_form.dispatchable = !self.project_enroll_form.dispatchable;
                Task::none()
            }
            Message::SubmitProjectEnroll => {
                match self.prove_project_enroll_form() {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::SetCairnStageFilter(stage) => {
                self.cairn_stage_filter = stage;
                self.cairn_show_all = false;
                if stage == CairnStageFilter::Archived
                    && !self.cairn_archived_loaded
                    && !self.cairn_archived_loading
                {
                    return self.trigger_cairn_archived_fetch();
                }
                Task::none()
            }
            Message::CairnArchivedLoaded(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.cairn_archived_loading = false;
                match res {
                    Ok(archived) => {
                        self.cairn_archived_changes = archived;
                        self.cairn_archived_loaded = true;
                        let current = std::mem::take(&mut self.snapshot.cairn_changes);
                        self.snapshot.cairn_changes = merge_active_and_archived_cairn_changes(
                            current,
                            &self.cairn_archived_changes,
                        );
                        let merged_archived =
                            summarize_cairn_stages(&self.snapshot.cairn_changes).archived;
                        self.notice = Some(format!(
                            "Loaded {merged_archived} archived Cairn change(s)."
                        ));
                    }
                    Err(err) => {
                        self.notice = Some(format!("Failed to load archived Cairn changes: {err}"));
                    }
                }
                Task::none()
            }
            Message::ToggleCairnRepoFilter(repo) => {
                if self.cairn_repo_filter == repo {
                    self.cairn_repo_filter = None;
                } else {
                    self.cairn_repo_filter = repo;
                }
                self.cairn_show_all = false;
                Task::none()
            }
            Message::ToggleCairnShowAll => {
                self.cairn_show_all = !self.cairn_show_all;
                Task::none()
            }
            Message::OpenWorkInCairn(repository, change_id) => {
                if self.modules.is_enabled(CockpitTab::Cairn) {
                    if self.tab == CockpitTab::Panes {
                        self.detach_rio_session();
                    }
                    self.tab = CockpitTab::Cairn;
                    self.cairn_repo_filter = Some(repository.clone());
                    self.cairn_stage_filter = CairnStageFilter::All;
                    self.cairn_show_all = false;
                    self.slurm_cairn_dag_form.repository = repository.clone();
                    self.slurm_cairn_dag_form.root_change_id = Some(change_id.clone());
                    let archived = self
                        .snapshot
                        .cairn_changes
                        .iter()
                        .find(|c| c.repository == repository && c.change_id == change_id)
                        .is_some_and(|c| c.archived);
                    self.cairn_inspected = None;
                    return self
                        .update(Message::InspectCairnChange(repository, change_id, archived));
                }
                self.notice = Some(
                    "Enable the Cairn module (MODULES drawer) to inspect Cairn changes.".to_owned(),
                );
                Task::none()
            }
            Message::ToggleCairnCreateForm => {
                self.cairn_show_create_form = !self.cairn_show_create_form;
                if self.cairn_show_create_form
                    && self.cairn_create_form.repository.trim().is_empty()
                {
                    if let Some(repo) = &self.cairn_repo_filter {
                        self.cairn_create_form.repository = repo.clone();
                    } else if let Some(first_proj) = self.snapshot.projects.first() {
                        self.cairn_create_form.repository = first_proj.repository.clone();
                    }
                }
                Task::none()
            }
            Message::CairnCreateRepoChanged(val) => {
                self.cairn_create_form.repository = val;
                Task::none()
            }
            Message::CairnCreateIdChanged(val) => {
                self.cairn_create_form.change_id = val;
                Task::none()
            }
            Message::CairnCreateRequestChanged(val) => {
                self.cairn_create_form.request = val;
                Task::none()
            }
            Message::CairnCreateDomainChanged(val) => {
                self.cairn_create_form.domain = val;
                Task::none()
            }
            Message::SubmitCairnCreate => {
                match self.prove_cairn_create_form() {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::InspectCairnChange(repository, change_id, archived) => {
                let already_open = self
                    .cairn_inspected
                    .as_ref()
                    .is_some_and(|(r, c, _)| r == &repository && c == &change_id);
                if already_open {
                    self.cairn_inspected = None;
                    self.cairn_detail = None;
                    self.cairn_detail_loading = false;
                    self.cairn_validation = None;
                    return Task::none();
                }
                self.cairn_inspected = Some((repository.clone(), change_id.clone(), archived));
                self.cairn_detail = None;
                self.cairn_detail_loading = true;
                self.cairn_artifact_tab = CairnArtifactTab::Proposal;
                self.cairn_artifact_editor = text_editor::Content::new();
                self.cairn_depend_input.clear();
                self.cairn_validation = None;
                self.cairn_promote_form = CairnPromoteForm::default();
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let map_repo = repository.clone();
                let map_id = change_id.clone();
                Task::batch([
                    off_thread_task(
                        move || client::fetch_cairn_detail(&url, &repository, &change_id, archived),
                        move |res| {
                            Message::CairnDetailLoaded(
                                ep_gen,
                                map_repo.clone(),
                                map_id.clone(),
                                res,
                            )
                        },
                    ),
                    self.presence_heartbeat_task(),
                ])
            }
            Message::CloseCairnInspector => {
                self.cairn_inspected = None;
                self.cairn_detail = None;
                self.cairn_detail_loading = false;
                self.cairn_validation = None;
                Task::none()
            }
            Message::CairnDetailLoaded(ep_gen, repo, change_id, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                let matches_requested = self
                    .cairn_inspected
                    .as_ref()
                    .is_some_and(|(r, c, _)| r == &repo && c == &change_id);
                match res {
                    Ok(detail) => {
                        let matches_open = matches_requested
                            || self.cairn_inspected.as_ref().is_some_and(|(r, c, _)| {
                                r == &detail.repository && c == &detail.change_id
                            });
                        if matches_open {
                            self.cairn_detail_loading = false;
                            let initial_text = match self.cairn_artifact_tab {
                                CairnArtifactTab::Proposal => detail.proposal.as_str(),
                                CairnArtifactTab::Design => detail.design.as_str(),
                                CairnArtifactTab::Tasks => detail.tasks.as_str(),
                            };
                            self.cairn_artifact_editor =
                                text_editor::Content::with_text(initial_text);
                            self.cairn_detail = Some(detail);
                        }
                    }
                    Err(err) => {
                        if matches_requested {
                            self.cairn_detail_loading = false;
                            self.notice = Some(format!("Failed to load Cairn detail: {err}"));
                        }
                    }
                }
                Task::none()
            }
            Message::SelectCairnArtifactTab(next_tab) => {
                if self.cairn_artifact_tab == next_tab {
                    return Task::none();
                }
                let current_text = self.cairn_artifact_editor.text();
                if let Some(detail) = &mut self.cairn_detail {
                    match self.cairn_artifact_tab {
                        CairnArtifactTab::Proposal => detail.proposal = current_text,
                        CairnArtifactTab::Design => detail.design = current_text,
                        CairnArtifactTab::Tasks => detail.tasks = current_text,
                    }
                    let next_text = match next_tab {
                        CairnArtifactTab::Proposal => detail.proposal.as_str(),
                        CairnArtifactTab::Design => detail.design.as_str(),
                        CairnArtifactTab::Tasks => detail.tasks.as_str(),
                    };
                    self.cairn_artifact_editor = text_editor::Content::with_text(next_text);
                }
                self.cairn_artifact_tab = next_tab;
                Task::none()
            }
            Message::CairnArtifactEdited(action) => {
                self.cairn_artifact_editor.perform(action);
                Task::none()
            }
            Message::SaveCairnArtifact => {
                match self.prove_cairn_artifact_save() {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::CairnDependInputChanged(val) => {
                self.cairn_depend_input = val;
                Task::none()
            }
            Message::AddCairnDependency => {
                match self.prove_cairn_add_dependency() {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::ValidateCairnNow(repository, change_id) => {
                let witness = match self.prove_cairn_validate_target(&repository, &change_id, None)
                {
                    Ok(w) => w,
                    Err(err) => {
                        self.notice = Some(err);
                        return Task::none();
                    }
                };
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::CairnValidate { witness };
                self.notice = Some("Running Cairn gate validation...".to_owned());
                off_thread_task(
                    move || {
                        client::execute_mutation_for_connection(
                            &url,
                            &mutation,
                            HC_ALL_CONNECTION_ID,
                        )
                    },
                    move |res| Message::CairnValidatedNow(ep_gen, res),
                )
            }
            Message::CairnValidatedNow(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                match res {
                    Ok(outcome) => {
                        self.notice = Some(outcome.message);
                        if let Some(val) = outcome.cairn_validation {
                            self.cairn_validation = Some(val);
                        }
                        self.loading = true;
                        let url = self.url.clone();
                        let conn = self.active_hc_connection.clone();
                        off_thread_task(
                            move || Box::new(client::fetch_snapshot_for_connection(&url, &conn)),
                            move |snap| Message::SnapshotLoaded(ep_gen, snap),
                        )
                    }
                    Err(MutationError::Conflict(banner)) => {
                        self.notice = None;
                        self.conflict_banner = Some(banner);
                        Task::none()
                    }
                    Err(MutationError::Message(err)) => {
                        self.notice = Some(format!("Validation failed: {err}"));
                        Task::none()
                    }
                }
            }
            Message::CairnPromotePriorityChanged(val) => {
                self.cairn_promote_form.priority = val;
                Task::none()
            }
            Message::CairnPromoteBudgetChanged(val) => {
                self.cairn_promote_form.budget_attempts = val;
                Task::none()
            }
            Message::CairnPromotePathsChanged(val) => {
                self.cairn_promote_form.permitted_paths = val;
                Task::none()
            }
            Message::ToggleCairnPromoteInteractive => {
                self.cairn_promote_form.interactive = !self.cairn_promote_form.interactive;
                Task::none()
            }
            Message::SubmitCairnPromote => {
                match self.prove_cairn_promote_inspector() {
                    Ok(mutation) => {
                        self.pending = Some(mutation);
                        self.notice = None;
                    }
                    Err(err) => {
                        self.notice = Some(err);
                    }
                }
                Task::none()
            }
            Message::SyncAllCairns => {
                if self.cairn_sync_inflight {
                    return Task::none();
                }
                let witness = match self.prove_sync_all_cairns() {
                    Ok(w) => w,
                    Err(err) => {
                        self.notice = Some(err);
                        return Task::none();
                    }
                };
                self.cairn_sync_inflight = true;
                self.notice = Some("Syncing Cairn changes across enrolled projects...".to_owned());
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::sync_project_cairns(&url, &witness, false),
                    move |res| Message::CairnsSynced(ep_gen, res),
                )
            }
            Message::CairnsSynced(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.cairn_sync_inflight = false;
                match res {
                    Ok(resp) => {
                        self.notice = Some(format_projects_sync_cairns_notice(&resp));
                        self.loading = true;
                        let url = self.url.clone();
                        let conn = self.active_hc_connection.clone();
                        let mut tasks = vec![
                            self.invalidate_cairn_archived_cache(),
                            off_thread_task(
                                move || {
                                    Box::new(client::fetch_snapshot_for_connection(&url, &conn))
                                },
                                move |snap| Message::SnapshotLoaded(ep_gen, snap),
                            ),
                        ];
                        if self.work_mine_only {
                            let work_url = self.url.clone();
                            tasks.push(off_thread_task(
                                move || client::fetch_work_scoped(&work_url, true),
                                move |work_res| Message::WorkScopedLoaded(ep_gen, work_res),
                            ));
                        }
                        Task::batch(tasks)
                    }
                    Err(MutationError::Conflict(banner)) => {
                        self.notice = None;
                        self.conflict_banner = Some(banner);
                        Task::none()
                    }
                    Err(MutationError::Message(err)) => {
                        self.notice = Some(format!("Sync Cairns failed: {err}"));
                        Task::none()
                    }
                }
            }
            Message::ToggleSlurmCairnDagPanel => {
                self.slurm_cairn_dag_open = !self.slurm_cairn_dag_open;
                if self.slurm_cairn_dag_open {
                    if self.slurm_cairn_dag_form.repository.trim().is_empty() {
                        if let Some(repo) = &self.cairn_repo_filter {
                            self.slurm_cairn_dag_form.repository = repo.clone();
                        } else if let Some((repo, _, _)) = &self.cairn_inspected {
                            self.slurm_cairn_dag_form.repository = repo.clone();
                        } else if let Some(first_repo) = slurm_cairn_dag_candidate_repos(
                            &self.snapshot.projects,
                            &self.snapshot.cairn_changes,
                        )
                        .into_iter()
                        .next()
                        {
                            self.slurm_cairn_dag_form.repository = first_repo;
                        }
                    }
                    if self.slurm_cairn_dag_form.root_change_id.is_none()
                        && let Some((inspected_repo, inspected_id, archived)) =
                            &self.cairn_inspected
                        && !archived
                        && inspected_repo == &self.slurm_cairn_dag_form.repository
                    {
                        self.slurm_cairn_dag_form.root_change_id = Some(inspected_id.clone());
                    }
                }
                Task::none()
            }
            Message::PrepareSlurmCairnDag {
                repository,
                change_id,
            } => {
                self.slurm_cairn_dag_open = true;
                self.slurm_cairn_dag_form.repository = repository;
                self.slurm_cairn_dag_form.root_change_id = Some(change_id);
                Task::none()
            }
            Message::SlurmCairnDagRepoSelected(repo) => {
                if self.slurm_cairn_dag_form.repository != repo {
                    self.slurm_cairn_dag_form.repository = repo;
                    self.slurm_cairn_dag_form.root_change_id = self
                        .cairn_inspected
                        .as_ref()
                        .filter(|(r, _, archived)| {
                            !archived && r == &self.slurm_cairn_dag_form.repository
                        })
                        .map(|(_, cid, _)| cid.clone());
                }
                Task::none()
            }
            Message::SlurmCairnDagRootSelected(root) => {
                self.slurm_cairn_dag_form.root_change_id = root;
                Task::none()
            }
            Message::SlurmCairnDagRootInputChanged(raw) => {
                let trimmed = raw.trim();
                self.slurm_cairn_dag_form.root_change_id =
                    (!trimmed.is_empty()).then(|| trimmed.to_owned());
                Task::none()
            }
            Message::SlurmCairnDagAgentSelected(agent) => {
                self.slurm_cairn_dag_form.agent_kind = agent;
                Task::none()
            }
            Message::SlurmCairnDagPartitionSelected(partition) => {
                self.slurm_cairn_dag_form.partition = partition;
                Task::none()
            }
            Message::SlurmCairnDagCpusChanged(cpus) => {
                self.slurm_cairn_dag_form.cpus = cpus;
                Task::none()
            }
            Message::RunSlurmCairnDagForChange {
                repository,
                change_id,
                dry_run,
            } => {
                self.slurm_cairn_dag_form.repository = repository;
                self.slurm_cairn_dag_form.root_change_id = Some(change_id);
                self.update(Message::RunSlurmCairnDag { dry_run })
            }
            Message::RunSlurmCairnDag { dry_run } => {
                self.slurm_cairn_dag_form.dry_run = dry_run;
                let repo = self.slurm_cairn_dag_form.repository.clone();
                let root = self.slurm_cairn_dag_form.root_change_id.clone();
                if dry_run {
                    if self.slurm_cairn_dag_inflight {
                        return Task::none();
                    }
                    match self.prove_slurm_cairn_dag_plan_for(&repo, root.as_deref()) {
                        Ok(witness) => {
                            self.slurm_cairn_dag_inflight = true;
                            self.notice =
                                Some("Previewing Slurm Cairn DAG wave (dry-run)...".to_owned());
                            let url = self.url.clone();
                            let ep_gen = self.endpoint_gen;
                            off_thread_task(
                                move || client::plan_slurm_cairn_dag(&url, &witness),
                                move |res| Message::SlurmCairnDagLaunched(ep_gen, res),
                            )
                        }
                        Err(err) => {
                            self.notice = Some(err);
                            Task::none()
                        }
                    }
                } else {
                    match self.prove_slurm_cairn_dag_launch_for(&repo, root.as_deref()) {
                        Ok(witness) => self.update(Message::RequestMutation(
                            PendingMutation::LaunchSlurmCairnDag { witness },
                        )),
                        Err(err) => {
                            self.notice = Some(err);
                            Task::none()
                        }
                    }
                }
            }
            Message::SlurmCairnDagLaunched(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.slurm_cairn_dag_inflight = false;
                match res {
                    Ok(resp) => {
                        self.notice = Some(format_slurm_cairn_dag_launch_notice(&resp));
                        self.slurm_cairn_dag_form.last_wave = Some(resp);
                        Task::none()
                    }
                    Err(MutationError::Conflict(banner)) => {
                        self.notice = None;
                        self.conflict_banner = Some(banner);
                        Task::none()
                    }
                    Err(MutationError::Message(err)) => {
                        self.notice = Some(format!("Slurm DAG preview failed: {err}"));
                        Task::none()
                    }
                }
            }
            Message::EditorSwitchDomain(domain) => {
                self.graph_editor.switch_domain(domain);
                Task::none()
            }
            Message::EditorAddNode(kind) => {
                let title = format!(
                    "{} {}",
                    kind.label(),
                    self.graph_editor.graph().node_count() + 1
                );
                let _ = self
                    .graph_editor
                    .add_node(kind, title, kind.default_detail());
                Task::none()
            }
            Message::EditorSelectNode(node_id) => {
                self.graph_editor.select_node(node_id, false);
                Task::none()
            }
            Message::EditorFocusDiagnosticNode(node_id) => {
                let _ = self.graph_editor.focus_and_center_node(
                    node_id,
                    views::editor::DEFAULT_FIT_WIDTH,
                    views::editor::DEFAULT_FIT_HEIGHT,
                );
                Task::none()
            }
            Message::EditorClearSelection => {
                self.graph_editor.clear_selection();
                Task::none()
            }
            Message::EditorBeginDragNode(node_id, x, y) => {
                self.graph_editor.select_node(node_id, false);
                self.graph_editor.push_undo_checkpoint();
                let _ = self.graph_editor.move_node_live(node_id, x, y);
                Task::none()
            }
            Message::EditorDragNode(node_id, x, y) => {
                let _ = self.graph_editor.move_node_live(node_id, x, y);
                Task::none()
            }
            Message::EditorStartWiring(port_id) => {
                let _ = self.graph_editor.start_wiring(port_id);
                Task::none()
            }
            Message::EditorCommitWiring(port_id) => {
                let _ = self.graph_editor.commit_wiring(port_id);
                Task::none()
            }
            Message::EditorCancelWiring => {
                self.graph_editor.cancel_wiring();
                Task::none()
            }
            Message::EditorDisconnectEdge(edge_id) => {
                let _ = self.graph_editor.disconnect_edge(edge_id);
                Task::none()
            }
            Message::EditorDeleteSelected => {
                let _ = self.graph_editor.delete_selected();
                Task::none()
            }
            Message::EditorSnapSelectedNode => {
                if let Some(nid) = self.graph_editor.selected_node() {
                    let _ = self.graph_editor.snap_node_to_grid(nid);
                }
                Task::none()
            }
            Message::EditorAutoLayout => {
                self.graph_editor.run_auto_layout();
                Task::none()
            }
            Message::EditorToggleLayoutDirection => {
                self.graph_editor.toggle_layout_direction();
                Task::none()
            }
            Message::EditorUndo => {
                let _ = self.graph_editor.undo();
                Task::none()
            }
            Message::EditorRedo => {
                let _ = self.graph_editor.redo();
                Task::none()
            }
            Message::EditorPan(dx, dy) => {
                self.graph_editor.pan_by(dx, dy);
                Task::none()
            }
            Message::EditorZoomSet(zoom) => {
                self.graph_editor.set_zoom(zoom);
                Task::none()
            }
            Message::EditorZoomDelta(delta) => {
                let next = self.graph_editor.zoom + delta;
                self.graph_editor.set_zoom(next);
                Task::none()
            }
            Message::EditorFitView(w, h) => {
                self.graph_editor.fit_to_viewport(w, h);
                Task::none()
            }
            Message::EditorSelectedTitleChanged(title) => {
                if let Some(nid) = self.graph_editor.selected_node() {
                    let detail = self
                        .graph_editor
                        .meta(nid)
                        .map_or_else(String::new, |m| m.detail.clone());
                    let _ = self.graph_editor.update_node_properties(nid, title, detail);
                }
                Task::none()
            }
            Message::EditorSelectedDetailChanged(detail) => {
                if let Some(nid) = self.graph_editor.selected_node() {
                    let label = self
                        .graph_editor
                        .graph()
                        .node(nid)
                        .map_or_else(String::new, |n| n.label.clone());
                    let _ = self.graph_editor.update_node_properties(nid, label, detail);
                }
                Task::none()
            }
            Message::EditorSelectedSlugChanged(slug) => {
                if let Some(nid) = self.graph_editor.selected_node()
                    && let Some(meta) = self.graph_editor.meta(nid).cloned()
                {
                    let _ = self.graph_editor.update_node_metadata(
                        nid,
                        slug,
                        meta.profile,
                        meta.timeout_ms,
                    );
                }
                Task::none()
            }
            Message::EditorSelectedProfileChanged(profile) => {
                if let Some(nid) = self.graph_editor.selected_node()
                    && let Some(meta) = self.graph_editor.meta(nid).cloned()
                {
                    let _ = self.graph_editor.update_node_metadata(
                        nid,
                        meta.slug,
                        profile,
                        meta.timeout_ms,
                    );
                }
                Task::none()
            }
            Message::EditorSelectedTimeoutChanged(raw) => {
                if let Some(nid) = self.graph_editor.selected_node()
                    && let Some(meta) = self.graph_editor.meta(nid).cloned()
                {
                    let trimmed = raw.trim();
                    let parsed = if trimmed.is_empty() {
                        Some(0u64)
                    } else {
                        trimmed.parse::<u64>().ok()
                    };
                    if let Some(ms) = parsed {
                        let _ = self.graph_editor.update_node_metadata(
                            nid,
                            meta.slug,
                            meta.profile,
                            ms,
                        );
                    }
                }
                Task::none()
            }
            Message::EditorLoadCairnProject(repo) => {
                let summary = CairnProjectSummary::from_cockpit_snapshot(
                    &repo,
                    &self.snapshot.projects,
                    &self.snapshot.cairn_changes,
                    self.cairn_detail.as_ref(),
                );
                self.graph_editor.load_cairn_project_into(&summary);
                self.graph_editor.fit_to_viewport(
                    views::editor::DEFAULT_FIT_WIDTH,
                    views::editor::DEFAULT_FIT_HEIGHT,
                );
                Task::none()
            }
            Message::EditorSetExportFormat(fmt) => {
                self.graph_editor.export_format =
                    fmt.normalize_for_domain(self.graph_editor.domain);
                Task::none()
            }
            Message::EditorCopyExport => {
                let active_fmt = self
                    .graph_editor
                    .export_format
                    .normalize_for_domain(self.graph_editor.domain);
                self.graph_editor.export_format = active_fmt;
                let content = self.graph_editor.render_export_preview();
                let msg = format!(
                    "Copied {} export ({} bytes) to clipboard.",
                    active_fmt.label(),
                    content.len()
                );
                self.graph_editor.last_status = Some(msg.clone());
                self.notice = Some(msg);
                clipboard::write(content)
            }
            Message::EditorSaveExport => {
                let active_fmt = self
                    .graph_editor
                    .export_format
                    .normalize_for_domain(self.graph_editor.domain);
                self.graph_editor.export_format = active_fmt;
                let content = self.graph_editor.render_export_preview();
                let xdg = std::env::var("XDG_STATE_HOME").ok();
                let home = std::env::var("HOME").ok();
                let Some(path) = resolve_export_file_path(
                    xdg.as_deref(),
                    home.as_deref(),
                    &self.graph_editor.workflow_name,
                    active_fmt,
                ) else {
                    self.notice = Some("Cannot resolve export directory ($HOME unset).".to_owned());
                    return Task::none();
                };
                if let Some(parent) = path.parent()
                    && let Err(err) = std::fs::create_dir_all(parent)
                {
                    self.notice = Some(format!("Failed to create export dir: {err}"));
                    return Task::none();
                }
                match std::fs::write(&path, &content) {
                    Ok(()) => {
                        let msg = format!("Saved export to {}", path.display());
                        self.graph_editor.last_status = Some(msg.clone());
                        self.notice = Some(msg);
                    }
                    Err(err) => {
                        self.notice = Some(format!("Failed to write export: {err}"));
                    }
                }
                Task::none()
            }
            Message::EditorToggleImportBox => {
                self.editor_import_open = !self.editor_import_open;
                Task::none()
            }
            Message::EditorImportDraftChanged(draft) => {
                self.editor_import_draft = draft;
                Task::none()
            }
            Message::EditorApplyImportJson => {
                let raw = self.editor_import_draft.trim();
                let imported = match self.graph_editor.domain {
                    EditorDomain::Lattice => GraphEditorState::import_lattice_json(raw),
                    EditorDomain::Cairn => GraphEditorState::import_cairn_json(raw),
                };
                match imported {
                    Ok(next) => {
                        self.graph_editor.replace_from_imported(next);
                        self.graph_editor.fit_to_viewport(
                            views::editor::DEFAULT_FIT_WIDTH,
                            views::editor::DEFAULT_FIT_HEIGHT,
                        );
                        self.editor_import_open = false;
                        self.editor_import_draft.clear();
                        self.notice = Some("Imported graph JSON successfully.".to_owned());
                    }
                    Err(err) => {
                        self.graph_editor.last_error = Some(err.clone());
                        self.notice = Some(format!("Import failed: {err}"));
                    }
                }
                Task::none()
            }
            Message::EgglogEdited(action) => {
                self.egglog_editor
                    .get_or_insert_with(|| text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW))
                    .perform(action);
                Task::none()
            }
            Message::LoadEgglogSample(sample) => {
                self.egglog_editor = Some(text_editor::Content::with_text(sample));
                self.egglog_output = None;
                self.notice = Some("Loaded Egglog proof sample.".to_owned());
                Task::none()
            }
            Message::RunEgglogRemote => {
                if self.egglog_inflight {
                    return Task::none();
                }
                let payload = self
                    .egglog_editor
                    .get_or_insert_with(|| text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW))
                    .text();
                let proof = match prove_egglog_remote_proof(
                    &self.url,
                    &payload,
                    self.egglog_inflight,
                ) {
                    Ok(p) => p,
                    Err(block) => {
                        let msg = if matches!(block, crate::core::ActionBlock::EndpointUnsupported)
                        {
                            format!(
                                "Remote Egglog proof is REMOTE ONLY (served by kiln-web-service at {DEFAULT_REMOTE_URL}/api/verify/egglog, not local kiln-fleet {}). Click OFFLINE CHECK to verify locally, or click SWITCH -> REMOTE.",
                                self.url
                            )
                        } else if payload.trim().is_empty() {
                            "Egglog payload is empty — click WORKFLOW SAMPLE or MERGE SAMPLE, or enter proof JSON first.".to_owned()
                        } else {
                            block.reason()
                        };
                        self.notice = Some(msg.clone());
                        self.egglog_output = Some(msg);
                        return Task::none();
                    }
                };
                self.egglog_inflight = true;
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                self.notice = Some("Verifying via /api/verify/egglog...".to_owned());
                off_thread_task(
                    move || client::verify_egglog(&url, &proof),
                    move |res| Message::EgglogFinished(ep_gen, res),
                )
            }
            Message::RunEgglogOffline => {
                let payload = self
                    .egglog_editor
                    .get_or_insert_with(|| text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW))
                    .text();
                if payload.trim().is_empty() {
                    let msg = "Egglog payload is empty — click WORKFLOW SAMPLE or MERGE SAMPLE, or enter proof JSON first.".to_owned();
                    self.notice = Some(msg.clone());
                    self.egglog_output = Some(msg);
                    return Task::none();
                }
                match verify_egglog_offline(&payload) {
                    Ok(out) => {
                        self.notice = Some("Local offline proof complete.".to_owned());
                        self.egglog_output = Some(out);
                    }
                    Err(err) => {
                        self.notice = Some(format!("Offline check: {err}"));
                        self.egglog_output = Some(err);
                    }
                }
                Task::none()
            }
            Message::EgglogFinished(ep_gen, res) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.egglog_inflight = false;
                match res {
                    Ok(receipt) => {
                        self.notice = Some("Proof receipt received.".to_owned());
                        self.egglog_output = Some(receipt);
                    }
                    Err(err) => {
                        let lower = err.to_ascii_lowercase();
                        let display = if lower.contains("404") || lower.contains("no such route") {
                            format!(
                                "Endpoint does not serve /api/verify/egglog ({err}). Use OFFLINE CHECK locally or SWITCH -> REMOTE ({DEFAULT_REMOTE_URL})."
                            )
                        } else {
                            err
                        };
                        self.notice = Some(format!("Egglog error: {display}"));
                        self.egglog_output = Some(display);
                    }
                }
                Task::none()
            }
            Message::ClearEgglogOutput => {
                self.egglog_output = None;
                Task::none()
            }
            Message::SetMergeQueueFilter(filter) => {
                self.mq_filter = filter;
                Task::none()
            }
            Message::SelectMergeQueuePr(pr) => {
                if self.mq_selected_pr != pr {
                    self.mq_selected_pr = pr;
                    self.mq_eject_confirm_open = false;
                    self.mq_eject_reason.clear();
                    self.mq_reorder_pos_input.clear();
                }
                Task::none()
            }
            Message::MergeQueuePauseReasonChanged(val) => {
                self.mq_pause_reason = val;
                Task::none()
            }
            Message::ToggleMergeQueueEnqueueForm => {
                self.mq_show_enqueue_form = !self.mq_show_enqueue_form;
                if self.mq_show_enqueue_form {
                    if self.mq_enqueue_form.repository.is_empty()
                        && let Some(repo) = self
                            .snapshot
                            .merge_train
                            .as_ref()
                            .and_then(|mt| mt.repository.clone())
                    {
                        self.mq_enqueue_form.repository = repo;
                    }
                    if let Some(mt) = &self.snapshot.merge_train
                        && !mt.target_branch.is_empty()
                    {
                        self.mq_enqueue_form.target_branch = mt.target_branch.clone();
                    }
                    if self.mq_enqueue_form.author.is_empty()
                        && let Some(actor) = self.active_actor_label()
                    {
                        self.mq_enqueue_form.author = actor;
                    }
                }
                Task::none()
            }
            Message::MergeQueueEnqueuePrChanged(val) => {
                self.mq_enqueue_form.pr_number = val;
                Task::none()
            }
            Message::MergeQueueEnqueueRepoChanged(val) => {
                self.mq_enqueue_form.repository = val;
                Task::none()
            }
            Message::MergeQueueEnqueueBranchChanged(val) => {
                self.mq_enqueue_form.target_branch = val;
                Task::none()
            }
            Message::MergeQueueEnqueueShaChanged(val) => {
                self.mq_enqueue_form.head_sha = val;
                Task::none()
            }
            Message::MergeQueueEnqueueChangeIdChanged(val) => {
                self.mq_enqueue_form.change_id = val;
                Task::none()
            }
            Message::MergeQueueEnqueueAuthorChanged(val) => {
                self.mq_enqueue_form.author = val;
                Task::none()
            }
            Message::MergeQueueEnqueuePathsChanged(val) => {
                self.mq_enqueue_form.touched_paths = val;
                Task::none()
            }
            Message::ToggleMergeQueueEnqueueReviewed => {
                self.mq_enqueue_form.reviewed = !self.mq_enqueue_form.reviewed;
                Task::none()
            }
            Message::SubmitMergeQueueEnqueue => match self.prove_merge_train_enqueue_form() {
                Ok(mutation) => self.update(Message::RequestMutation(mutation)),
                Err(err) => {
                    self.notice = Some(err);
                    Task::none()
                }
            },
            Message::MergeQueueReorderPosChanged(val) => {
                self.mq_reorder_pos_input = val;
                Task::none()
            }
            Message::SubmitMergeQueueReorder(pr_number) => {
                match self.prove_merge_train_reorder_input(pr_number) {
                    Ok(mutation) => {
                        self.mq_reorder_pos_input.clear();
                        self.update(Message::RequestMutation(mutation))
                    }
                    Err(err) => {
                        self.notice = Some(err);
                        Task::none()
                    }
                }
            }
            Message::MergeQueueEjectReasonChanged(val) => {
                self.mq_eject_reason = val;
                Task::none()
            }
            Message::OpenMergeQueueEjectConfirm(pr_number) => {
                self.mq_selected_pr = Some(pr_number);
                self.mq_eject_confirm_open = true;
                Task::none()
            }
            Message::CloseMergeQueueEjectConfirm => {
                self.mq_eject_confirm_open = false;
                self.mq_eject_reason.clear();
                Task::none()
            }
            Message::SubmitMergeQueueEject(pr_number) => {
                match self.prove_merge_train_eject(pr_number) {
                    Ok(mutation) => self.update(Message::RequestMutation(mutation)),
                    Err(err) => {
                        self.notice = Some(err);
                        Task::none()
                    }
                }
            }
        }
    }

    pub(crate) fn view(&self) -> Element<'_, Message> {
        let p = KilnPalette::for_mode(self.dark_mode);
        let sidebar = self.view_sidebar(p);
        let workspace = self.view_workspace(p);

        row![sidebar, workspace]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_sidebar(&self, p: KilnPalette) -> Element<'_, Message> {
        let active_attempts = active_attempt_count(&self.snapshot.attempts);
        let firing =
            active_attempts > 0 || self.snapshot.dispatch_state.eq_ignore_ascii_case("running");

        let brand = row![
            theme::brand_mark(firing, 32.0),
            column![
                text("KILN").font(FONT_MONO_BOLD).size(16).color(SIDEBAR_FG),
                text("STEERING COCKPIT")
                    .font(FONT_MONO)
                    .size(10)
                    .color(SIDEBAR_MUTED),
            ]
            .spacing(1),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let mut nav =
            column![text("VIEWS").font(FONT_MONO).size(10).color(SIDEBAR_MUTED),].spacing(4);

        for (idx, &tab) in self.modules.enabled_tabs().iter().enumerate() {
            let label = module_spec(tab).label;
            let active = self.tab == tab;
            let count = match tab {
                CockpitTab::Machines => format!("{}", self.snapshot.machines.len()),
                CockpitTab::Claims => {
                    if self.snapshot.tokens.is_empty() {
                        format!("{}", self.snapshot.claims.len())
                    } else {
                        format!(
                            "{}/{}",
                            self.snapshot.claims.len(),
                            self.snapshot.tokens.len()
                        )
                    }
                }
                CockpitTab::Work => {
                    if self.snapshot.approvals.is_empty() {
                        format!("{}", self.snapshot.work.len())
                    } else {
                        format!(
                            "{}/{}",
                            self.snapshot.work.len(),
                            self.snapshot.approvals.len()
                        )
                    }
                }
                CockpitTab::MergeQueue => {
                    format_merge_queue_sidebar_badge(self.snapshot.merge_train.as_ref())
                }
                CockpitTab::Panes => {
                    format!("{active_attempts}/{}", self.snapshot.panes.len())
                }
                CockpitTab::Cairn => {
                    let counts = summarize_cairn_stages(&self.snapshot.cairn_changes);
                    format!("{}", counts.total_active)
                }
                CockpitTab::Editor => {
                    format!("{}", self.graph_editor.graph().node_count())
                }
                CockpitTab::Egglog => "EGG".to_owned(),
            };

            let indicator = container(Space::new(Length::Fixed(3.0), Length::Fixed(24.0))).style(
                move |_theme: &Theme| container::Style {
                    background: Some(iced::Background::Color(if active {
                        BRAND_RED
                    } else {
                        Color::TRANSPARENT
                    })),
                    ..Default::default()
                },
            );

            let label_row = row![
                text(format!("0{}", idx + 1))
                    .font(FONT_MONO)
                    .size(11)
                    .color(if active { BRAND_RED } else { SIDEBAR_MUTED })
                    .wrapping(text::Wrapping::None),
                text(label.to_uppercase())
                    .font(if active { FONT_MONO_BOLD } else { FONT_MONO })
                    .size(11)
                    .color(if active { SIDEBAR_FG } else { SIDEBAR_MUTED })
                    .wrapping(text::Wrapping::None)
                    .width(Length::Fill),
                text(count)
                    .font(FONT_MONO)
                    .size(11)
                    .color(if active { SIDEBAR_FG } else { SIDEBAR_MUTED })
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            let item_btn = button(label_row)
                .style(theme::sidebar_nav_button_style(active))
                .padding([7, 8])
                .width(Length::Fill)
                .on_press(Message::SelectTab(tab));

            nav = nav.push(row![indicator, item_btn].align_y(Alignment::Center));
        }

        let other_url = if self.url == DEFAULT_LOCAL_URL {
            DEFAULT_REMOTE_URL
        } else {
            DEFAULT_LOCAL_URL
        };
        let endpoint_label = format_endpoint_label(&self.url);
        let switch_label = if self.url == DEFAULT_LOCAL_URL {
            "SWITCH -> REMOTE"
        } else {
            "SWITCH -> LOCAL"
        };
        let cadence = if self.gauges.is_animating() {
            format!("{:.0} FPS", self.fps_estimate.round())
        } else {
            "IDLE 0%".to_owned()
        };

        let bearer_configured = client::has_bearer_token();
        let controls = column![
            text("CONTROL LINK")
                .font(FONT_MONO)
                .size(10)
                .color(SIDEBAR_MUTED),
            row![
                text(endpoint_label)
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(SIDEBAR_FG),
                horizontal_space(),
                text(if bearer_configured { "BEARER" } else { "PEER" })
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(if bearer_configured {
                        p.success
                    } else {
                        SIDEBAR_MUTED
                    }),
            ]
            .align_y(Alignment::Center),
            button(text(switch_label).font(FONT_MONO).size(10))
                .style(theme::sidebar_control_button_style())
                .padding([6, 8])
                .width(Length::Fill)
                .on_press(Message::SwitchEndpoint(other_url.to_owned())),
            row![
                button(
                    text(if self.loading { "SYNC…" } else { "SYNC" })
                        .font(FONT_MONO)
                        .size(10)
                )
                .style(theme::sidebar_control_button_style())
                .padding([6, 8])
                .width(Length::FillPortion(1))
                .on_press(Message::RefreshNow),
                button(
                    text(if self.dark_mode { "PAPER" } else { "DARK" })
                        .font(FONT_MONO)
                        .size(10)
                )
                .style(theme::sidebar_control_button_style())
                .padding([6, 8])
                .width(Length::FillPortion(1))
                .on_press(Message::ToggleTheme),
            ]
            .spacing(6),
            Space::with_height(4),
            row![
                text("RENDER").font(FONT_MONO).size(10).color(SIDEBAR_MUTED),
                horizontal_space(),
                text(cadence)
                    .font(FONT_MONO)
                    .size(10)
                    .color(if self.gauges.is_animating() {
                        p.success
                    } else {
                        SIDEBAR_MUTED
                    }),
            ],
            text(format!(
                "CTRL+1..{} · TAB · M · F · R · D",
                self.modules.enabled_tabs().len()
            ))
            .font(FONT_MONO)
            .size(9)
            .color(SIDEBAR_MUTED),
        ]
        .spacing(6);

        let nav_scroll = scrollable(nav.width(Length::Fill))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(4)
                    .scroller_width(4)
                    .spacing(2),
            ))
            .style(theme::sidebar_scrollable_style())
            .width(Length::Fill)
            .height(Length::Fill);

        let rail = column![
            brand,
            horizontal_rule(1).style(theme::sidebar_rule_style()),
            nav_scroll,
            horizontal_rule(1).style(theme::sidebar_rule_style()),
            controls,
        ]
        .spacing(12)
        .padding([16, 12])
        .width(Length::Fixed(240.0))
        .height(Length::Fill);

        container(rail)
            .width(Length::Fixed(240.0))
            .height(Length::Fill)
            .style(theme::sidebar_style())
            .into()
    }

    fn view_workspace(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut content = column![self.view_page_header(p), theme::title_rule(p),]
            .spacing(12)
            .width(Length::Fill);

        // Pin operator confirmation, conflict, error, and notice banners ABOVE the workspace
        // scrollable so actions triggered deep in a scrolled list always show immediate feedback,
        // while capping simultaneous multi-banner stacks in a shrink-to-fit scrollable tray so
        // narrow 800x600 viewports never crush dismiss buttons or starve the main workspace.
        let mut banner_items: Vec<Element<'_, Message>> = Vec::new();
        if let Some(pending) = &self.pending {
            banner_items.push(
                container(
                    column![
                        views::wrap_row(vec![
                            text("CONFIRM ACTION")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .color(p.warning)
                                .wrapping(text::Wrapping::None)
                                .into(),
                            row![
                                button(
                                    text("CONFIRM")
                                        .font(FONT_MONO_BOLD)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                )
                                .style(theme::danger_button_style(p))
                                .padding([5, 11])
                                .on_press(Message::ConfirmMutation),
                                button(
                                    text("ESC")
                                        .font(FONT_MONO)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                )
                                .style(theme::secondary_button_style(p))
                                .padding([5, 10])
                                .on_press(Message::CancelMutation),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .into(),
                        ])
                        .spacing(8.0)
                        .line_spacing(4.0)
                        .justify_between(true),
                        text(pending.summary())
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                )
                .padding([8, 14])
                .width(Length::Fill)
                .style(theme::confirm_banner_style(p))
                .into(),
            );
        }

        if let Some(conflict) = &self.conflict_banner {
            banner_items.push(
                container(
                    column![
                        views::wrap_row(vec![
                            text(&conflict.title)
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .color(p.warning)
                                .wrapping(text::Wrapping::None)
                                .into(),
                            row![
                                button(
                                    text("RELOAD LATEST")
                                        .font(FONT_MONO_BOLD)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                )
                                .style(theme::primary_button_style(p))
                                .padding([5, 11])
                                .on_press(Message::ReloadAfterConflict),
                                button(
                                    text("×")
                                        .font(FONT_MONO_BOLD)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                )
                                .style(theme::ghost_button_style(p))
                                .padding([3, 8])
                                .on_press(Message::DismissConflict),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .into(),
                        ])
                        .spacing(8.0)
                        .line_spacing(4.0)
                        .justify_between(true),
                        text(&conflict.detail)
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                )
                .padding([8, 14])
                .width(Length::Fill)
                .style(theme::confirm_banner_style(p))
                .into(),
            );
        }

        if let Some(err) = &self.snapshot.error {
            banner_items.push(
                container(
                    text(format!("ERR  {err}"))
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.danger)
                        .wrapping(text::Wrapping::WordOrGlyph),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::error_banner_style(p))
                .into(),
            );
        }
        if let Some(notice) = &self.notice {
            banner_items.push(
                container(
                    row![
                        text(notice)
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.info)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                        button(
                            text("×")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::ghost_button_style(p))
                        .padding([2, 7])
                        .on_press(Message::DismissNotice),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::notice_banner_style(p))
                .into(),
            );
        }
        if !banner_items.is_empty() {
            let banners_col = column(banner_items).spacing(8).width(Length::Fill);
            content = content.push(
                container(
                    scrollable(banners_col)
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::new()
                                .width(4)
                                .scroller_width(4)
                                .spacing(2),
                        ))
                        .style(theme::scrollable_style(p))
                        .width(Length::Fill)
                        .height(Length::Shrink),
                )
                .max_height(260.0)
                .width(Length::Fill),
            );
        }

        let mut scroll_body = column![].spacing(14).width(Length::Fill);
        if self.modules_drawer_open {
            scroll_body = scroll_body.push(views::render_modules_drawer(self, p));
        }
        let metrics_strip = self.view_metrics_strip(p);
        scroll_body = scroll_body.push(metrics_strip);

        if !matches!(self.tab, CockpitTab::Egglog | CockpitTab::Editor) {
            let mut filter_row = row![
                text("FILTER")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                text_input("Filter hosts, claims, repos, panes… (Ctrl+F)", &self.filter)
                    .id(filter_input_id())
                    .style(theme::input_style(p))
                    .on_input(Message::FilterChanged)
                    .width(Length::Fill)
                    .padding([7, 10])
                    .size(12),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            if self.tab == CockpitTab::Work {
                filter_row = filter_row.push(
                    button(
                        text(if self.work_mine_only {
                            "MINE ONLY [ON]"
                        } else {
                            "MINE ONLY"
                        })
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                    )
                    .style(theme::action_button_style(p, self.work_mine_only))
                    .padding([7, 10])
                    .on_press(Message::ToggleWorkMineOnly),
                );
            }

            if !self.filter.is_empty() {
                filter_row = filter_row.push(
                    button(
                        text("CLEAR")
                            .font(FONT_MONO)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([7, 10])
                    .on_press(Message::FilterChanged(String::new())),
                );
            }
            scroll_body = scroll_body.push(filter_row);
        }

        let body = views::render_active_view(self, p);
        scroll_body = scroll_body.push(body);

        content = content.push(
            scrollable(scroll_body)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new()
                        .width(6)
                        .scroller_width(6)
                        .spacing(4),
                ))
                .style(theme::scrollable_style(p))
                .width(Length::Fill)
                .height(Length::Fill),
        );

        container(content.padding([18, 20]))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::canvas_style(p))
            .into()
    }

    fn view_page_header(&self, p: KilnPalette) -> Element<'_, Message> {
        let now_ms = client::unix_now_ms();
        let (is_live, fresh_text) = match check_freshness(self.snapshot.observed_at_ms, now_ms) {
            Ok(age_ms) => (true, format!("{}S AGO", age_ms / 1_000)),
            Err(_) => (false, "STALE".to_owned()),
        };
        let stream_mode = if self.sse_live { "LIVE SSE" } else { "POLL 2S" };
        let is_paused = self.snapshot.dispatch_state == "paused";

        let spec = module_spec(self.tab);
        let (eyebrow, title) = (spec.kicker, spec.title);

        let dot_color = if is_live { p.success } else { p.danger };
        let conn_pill = container(
            row![
                theme::status_dot(dot_color, 7.0),
                text(format!("{stream_mode} · {fresh_text}"))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(dot_color)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .style(theme::connection_pill_style(p, is_live));

        let active_finalizers = self.snapshot.finalizers.len();
        let stuck_finalizers = self
            .snapshot
            .finalizers
            .iter()
            .filter(|f| f.phase.eq_ignore_ascii_case("finalizer_stuck"))
            .count();
        let rv_badge = signal_badge(
            p,
            SignalTone::Queued,
            format!("RV:{}", self.snapshot.head_rv),
        );
        let (fin_tone, fin_label) = if stuck_finalizers > 0 {
            (
                SignalTone::Danger,
                format!("FINALIZERS:{active_finalizers} ({stuck_finalizers} STUCK)"),
            )
        } else if active_finalizers > 0 {
            (
                SignalTone::Warning,
                format!("FINALIZERS:{active_finalizers}"),
            )
        } else {
            (SignalTone::Queued, "FINALIZERS:0".to_owned())
        };
        let fin_badge = signal_badge(p, fin_tone, fin_label);

        let dispatch_tone = if is_paused {
            SignalTone::Warning
        } else if self.snapshot.dispatch_state == "running" {
            SignalTone::Success
        } else {
            SignalTone::Queued
        };
        let dispatch_badge = signal_badge(
            p,
            dispatch_tone,
            format!("DISPATCH: {}", self.snapshot.dispatch_state.to_uppercase()),
        );

        let auth = self.caller_auth_context();
        let dispatch_btn = button(
            text(if is_paused { "RESUME" } else { "PAUSE" })
                .font(FONT_MONO_BOLD)
                .size(11)
                .wrapping(text::Wrapping::None),
        )
        .style(theme::action_button_style(p, is_paused))
        .padding([6, 12])
        .on_press_maybe(
            prove_dispatch_toggle(&auth, &self.snapshot.dispatch_state, !is_paused)
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::DispatchPause { witness })
                }),
        );

        let pending_approvals = self
            .snapshot
            .approvals
            .iter()
            .filter(|a| a.status.eq_ignore_ascii_case("pending"))
            .count();

        let mut telemetry_badges: Vec<Element<'_, Message>> =
            vec![conn_pill.into(), rv_badge, fin_badge];
        if let Some(whoami) = &self.snapshot.whoami {
            let (badge_label, badge_tone) = format_whoami_badge(whoami);
            telemetry_badges.push(signal_badge(p, badge_tone, badge_label));
        }
        if let Some(wi) = &self.snapshot.workload_identity {
            let kid_label = wi
                .active_kid
                .as_deref()
                .map_or_else(|| "none".to_owned(), |kid| abbreviate_id(kid, 8));
            telemetry_badges.push(signal_badge(
                p,
                SignalTone::Info,
                format!("OIDC {kid_label} ({}K)", wi.key_count),
            ));
        }
        if pending_approvals > 0 {
            telemetry_badges.push(signal_badge(
                p,
                SignalTone::Warning,
                format!("PR:{pending_approvals}"),
            ));
        }

        let modules_btn_label = if self.modules_drawer_open {
            format!(
                "MODULES ({}/{}) ^",
                self.modules.enabled_tabs().len(),
                COCKPIT_MODULES.len()
            )
        } else {
            format!(
                "MODULES ({}/{}) v",
                self.modules.enabled_tabs().len(),
                COCKPIT_MODULES.len()
            )
        };
        let modules_btn = button(
            text(modules_btn_label)
                .font(FONT_MONO_BOLD)
                .size(11)
                .wrapping(text::Wrapping::None),
        )
        .style(theme::action_button_style(p, self.modules_drawer_open))
        .padding([6, 12])
        .on_press(Message::ToggleModulesDrawer);

        let top_row = views::wrap_row(vec![
            column![
                text(eyebrow)
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph),
                text(title)
                    .font(FONT_SANS_BOLD)
                    .size(22)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(2)
            .into(),
            row![modules_btn, dispatch_badge, dispatch_btn]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
        ])
        .spacing(12.0)
        .line_spacing(6.0)
        .justify_between(true);

        column![
            top_row,
            views::wrap_row(telemetry_badges)
                .spacing(8.0)
                .line_spacing(6.0),
        ]
        .spacing(8)
        .width(Length::Fill)
        .into()
    }

    fn view_metrics_strip(&self, p: KilnPalette) -> Element<'_, Message> {
        let avail_hosts = self
            .snapshot
            .machines
            .iter()
            .filter(|m| m.health.eq_ignore_ascii_case("available") && !m.draining)
            .count();
        let total_hosts = self.snapshot.machines.len();
        let blocked_work = self.snapshot.work.iter().filter(|w| w.blocked).count();
        let active_attempts = active_attempt_count(&self.snapshot.attempts);
        let active_finalizers = self.snapshot.finalizers.len();
        let stuck_finalizers = self
            .snapshot
            .finalizers
            .iter()
            .filter(|f| f.phase.eq_ignore_ascii_case("finalizer_stuck"))
            .count();

        let strip = row![
            metric_cell(
                p,
                "HOSTS",
                format!("{avail_hosts} / {total_hosts}"),
                if avail_hosts > 0 { p.success } else { p.danger },
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            metric_cell(
                p,
                "CLAIMS",
                format!("{}", self.snapshot.claims.len()),
                p.foreground,
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            metric_cell(
                p,
                "WORK",
                if blocked_work > 0 {
                    format!("{} ({blocked_work}B)", self.snapshot.work.len())
                } else {
                    format!("{}", self.snapshot.work.len())
                },
                p.foreground,
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            metric_cell(
                p,
                "ATTEMPTS",
                format!("{active_attempts} / {}", self.snapshot.panes.len()),
                if active_attempts > 0 {
                    p.info
                } else {
                    p.foreground
                },
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            metric_cell(
                p,
                "RV / FIN",
                if stuck_finalizers > 0 {
                    format!(
                        "RV:{} · {active_finalizers} ({stuck_finalizers}!)",
                        self.snapshot.head_rv
                    )
                } else {
                    format!("RV:{} · F:{active_finalizers}", self.snapshot.head_rv)
                },
                if stuck_finalizers > 0 {
                    p.danger
                } else if active_finalizers > 0 {
                    p.warning
                } else {
                    p.foreground
                },
            ),
        ]
        .height(Length::Fixed(72.0))
        .width(Length::Fill);

        container(strip)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }
}

pub(crate) fn live_scale_observation(snap: &CockpitSnapshot) -> (u32, u32, u32, u16) {
    let queue_depth =
        u32::try_from(snap.work.iter().filter(|w| !w.blocked).count()).unwrap_or(u32::MAX);
    let active_workers = u32::try_from(active_attempt_count(&snap.attempts)).unwrap_or(u32::MAX);
    let idle_total = snap
        .machines
        .iter()
        .filter(|m| m.health.eq_ignore_ascii_case("available") && !m.draining)
        .fold(0u64, |acc, m| acc.saturating_add(m.free_slots));
    let idle_workers = u32::try_from(idle_total).unwrap_or(u32::MAX);
    let max_cpu_pct = snap
        .machines
        .iter()
        .filter(|m| m.health.eq_ignore_ascii_case("available"))
        .filter_map(|m| m.cpu_pct)
        .max();
    let pressure_permille = max_cpu_pct.map_or(DEFAULT_AUTOSCALE_PRESSURE_PERMILLE, |pct| {
        u16::try_from(pct.saturating_mul(10))
            .unwrap_or(1_000)
            .min(1_000)
    });
    (queue_depth, active_workers, idle_workers, pressure_permille)
}

#[cfg(test)]
mod pass34_tests {
    use super::*;
    use crate::core::SAMPLE_EGGLOG_MERGE;

    fn test_app(url: &str, tab: CockpitTab) -> CockpitApp {
        let mut modules = CockpitModuleConfig::default();
        if tab == CockpitTab::Egglog {
            let _ = modules.toggle(CockpitTab::Egglog);
        }
        let (mut app, _) = CockpitApp::new(url.to_owned(), modules, tab);
        app.loading = false;
        app
    }

    #[test]
    fn keyboard_shortcuts_respect_rio_focus_and_reject_alt_and_altgr() {
        let mut app = test_app(DEFAULT_LOCAL_URL, CockpitTab::Panes);
        app.filter = "aspen3".to_owned();
        app.rio_session = Some(
            HcRioSession::new_headless_http_snapshot("aspen3", "t1", "all", 80, 24, "hi\r\n")
                .unwrap_or_else(|e| unreachable!("{e}")),
        );
        app.rio_interactive = true;
        app.rio_focused = true;

        // While Rio is open + interactive + focused, global shortcuts MUST NOT fire.
        let _ = app.update(Message::KeyPressed(
            Key::Character("d".into()),
            Modifiers::CTRL,
        ));
        let _ = app.update(Message::KeyPressed(
            Key::Character("m".into()),
            Modifiers::CTRL,
        ));
        let _ = app.update(Message::KeyPressed(
            Key::Character("1".into()),
            Modifiers::CTRL,
        ));
        let _ = app.update(Message::KeyPressed(
            Key::Named(keyboard::key::Named::Escape),
            Modifiers::empty(),
        ));
        assert!(!app.dark_mode);
        assert!(!app.modules_drawer_open);
        assert_eq!(app.tab, CockpitTab::Panes);
        assert_eq!(app.filter, "aspen3");

        // Unfocus Rio: Alt and AltGr (Ctrl+Alt) and Ctrl+Shift+D MUST NOT trigger global shortcuts.
        app.rio_focused = false;
        for mods in [
            Modifiers::ALT,
            Modifiers::CTRL | Modifiers::ALT,
            Modifiers::CTRL | Modifiers::SHIFT,
        ] {
            let _ = app.update(Message::KeyPressed(Key::Character("d".into()), mods));
            let _ = app.update(Message::KeyPressed(Key::Character("m".into()), mods));
            assert!(!app.dark_mode, "mods {mods:?} must not toggle dark_mode");
            assert!(
                !app.modules_drawer_open,
                "mods {mods:?} must not toggle modules_drawer"
            );
        }

        // Plain Ctrl+D toggles dark mode cleanly, and Ctrl+Shift+Tab cycles backward.
        let _ = app.update(Message::KeyPressed(
            Key::Character("d".into()),
            Modifiers::CTRL,
        ));
        assert!(app.dark_mode);
        let prev_tab = app.tab;
        let _ = app.update(Message::KeyPressed(
            Key::Named(keyboard::key::Named::Tab),
            Modifiers::CTRL | Modifiers::SHIFT,
        ));
        assert_ne!(app.tab, prev_tab);
    }

    #[test]
    fn inflight_flags_reset_cleanly_on_capture_fallback_stale_events_and_endpoint_switch() {
        let mut app = test_app(DEFAULT_LOCAL_URL, CockpitTab::Panes);
        app.snapshot.head_rv = 1183;
        app.snapshot.hc_connections_rv = 0;
        // Cross-namespace CAS RV fix: must NOT fall back to fleet head_rv!
        assert_eq!(app.current_hc_expected_rv(), None);
        app.snapshot.hc_connections_rv = 4;
        assert_eq!(app.current_hc_expected_rv(), Some(4));

        // Simulate Rio fallback capture completion (is_poll = true or false, Ok or Err):
        // must clear BOTH `capture_in_flight` and `pane_capture_inflight` so neither deadlocks!
        app.pane_capture_inflight = true;
        app.capture_in_flight = Some(("aspen3".to_owned(), "t1".to_owned()));
        let ep = app.endpoint_gen;
        let _ = app.update(Message::PaneCaptured(
            ep,
            true,
            Err("temporary timeout".to_owned()),
        ));
        assert!(!app.pane_capture_inflight);
        assert!(app.capture_in_flight.is_none());

        // PaneControlAutoRenewed with stale ep_gen must NOT clobber active renew flag.
        app.rio_session = Some(
            HcRioSession::new_headless_http_snapshot("aspen3", "t1", "all", 80, 24, "ok\r\n")
                .unwrap_or_else(|e| unreachable!("{e}")),
        );
        app.pane_control_renew_inflight = true;
        let _ = app.update(Message::PaneControlAutoRenewed(
            ep.saturating_sub(1),
            "aspen3".to_owned(),
            "t1".to_owned(),
            Err(MutationError::Message("stale".to_owned())),
        ));
        assert!(app.pane_control_renew_inflight);
        let _ = app.update(Message::PaneControlAutoRenewed(
            ep,
            "aspen3".to_owned(),
            "t1".to_owned(),
            Err(MutationError::Message("err".to_owned())),
        ));
        assert!(!app.pane_control_renew_inflight);

        // Stale CairnDetailLoaded for change A must NOT clear cairn_detail_loading for change B!
        app.cairn_inspected = Some(("org/repo".to_owned(), "change-b".to_owned(), false));
        app.cairn_detail_loading = true;
        let _ = app.update(Message::CairnDetailLoaded(
            ep,
            "org/repo".to_owned(),
            "change-a".to_owned(),
            Err("404".to_owned()),
        ));
        assert!(app.cairn_detail_loading);
        let _ = app.update(Message::CairnDetailLoaded(
            ep,
            "org/repo".to_owned(),
            "change-b".to_owned(),
            Err("404".to_owned()),
        ));
        assert!(!app.cairn_detail_loading);

        // SwitchEndpoint trims trailing slash and resets every inflight flag cleanly.
        app.cairn_sync_inflight = true;
        app.slurm_cairn_dag_inflight = true;
        app.cairn_detail_loading = true;
        app.cairn_archived_loading = true;
        app.pane_capture_inflight = true;
        app.capture_in_flight = Some(("aspen3".to_owned(), "t1".to_owned()));
        app.pane_control_renew_inflight = true;
        app.egglog_inflight = true;
        let _ = app.update(Message::SwitchEndpoint(
            "https://kiln.blr.dev///".to_owned(),
        ));
        assert_eq!(app.url, "https://kiln.blr.dev");
        assert!(!app.cairn_sync_inflight);
        assert!(!app.slurm_cairn_dag_inflight);
        assert!(!app.cairn_detail_loading);
        assert!(!app.cairn_archived_loading);
        assert!(!app.pane_capture_inflight);
        assert!(app.capture_in_flight.is_none());
        assert!(!app.pane_control_renew_inflight);
        assert!(!app.egglog_inflight);
        assert!(app.rio_session.is_none());
    }

    #[test]
    fn egglog_local_remote_only_guidance_empty_guard_and_lazy_init() {
        let mut app = test_app(DEFAULT_LOCAL_URL, CockpitTab::Egglog);

        // On local http://127.0.0.1:8095, RUN REMOTE PROOF shows crystal-clear actionable guidance.
        let _ = app.update(Message::RunEgglogRemote);
        assert!(!app.egglog_inflight);
        assert!(
            app.egglog_output
                .as_deref()
                .is_some_and(|o| o.contains("REMOTE ONLY") && o.contains("OFFLINE CHECK"))
        );

        // Empty editor payload is cleanly rejected for both offline and remote.
        app.egglog_editor = Some(text_editor::Content::with_text("   \n  "));
        let _ = app.update(Message::RunEgglogOffline);
        assert!(
            app.egglog_output
                .as_deref()
                .is_some_and(|o| o.contains("empty"))
        );

        // Loading MERGE SAMPLE + OFFLINE CHECK works cleanly.
        let _ = app.update(Message::LoadEgglogSample(SAMPLE_EGGLOG_MERGE));
        let _ = app.update(Message::RunEgglogOffline);
        assert!(
            app.egglog_output
                .as_deref()
                .is_some_and(|o| o.contains("verified") || o.contains("semantic_merge"))
        );

        // Lazy init on EgglogEdited when egglog_editor is None.
        app.egglog_editor = None;
        let _ = app.update(Message::EgglogEdited(text_editor::Action::Edit(
            text_editor::Edit::Insert(' '),
        )));
        assert!(app.egglog_editor.is_some());

        // On remote https:// endpoint, RunEgglogRemote sets egglog_inflight and EgglogFinished resets it
        // and enriches cryptic 404 errors.
        let _ = app.update(Message::SwitchEndpoint(DEFAULT_REMOTE_URL.to_owned()));
        let ep = app.endpoint_gen;
        let _ = app.update(Message::RunEgglogRemote);
        assert!(app.egglog_inflight);
        let _ = app.update(Message::EgglogFinished(
            ep,
            Err("HTTP 404: no such route".to_owned()),
        ));
        assert!(!app.egglog_inflight);
        assert!(
            app.egglog_output
                .as_deref()
                .is_some_and(|o| o.contains("OFFLINE CHECK") && o.contains("SWITCH -> REMOTE"))
        );
    }
}
