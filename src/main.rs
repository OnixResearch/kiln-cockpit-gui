//! Minimal 60 FPS native Rust `iced` desktop Steering Cockpit for Kiln Factory.
//!
//! - Zero blocking I/O on the UI or async runtime threads (every HTTP/SSE call
//!   runs off-thread via keep-alive `ureq::Agent` pools + oneshot channels).
//! - Demand-driven 60 FPS gauge interpolation (`window::frames()` runs ONLY
//!   while telemetry gauges are actively easing, dropping to 0% idle CPU at rest).
//! - Minimal NASA-1975 visual design: hairline dividers, tight spacing, zero
//!   unnecessary nested chrome, full keyboard steering (`Ctrl+1..6`, `Ctrl+F`,
//!   `Ctrl+R`, `Ctrl+D`, `Esc`).

mod client;
mod core;
mod rio_terminal;
mod theme;

use std::time::{Duration, Instant};

use iced::clipboard;
use iced::font::{Family, Style as FontStyle, Weight};
use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{
    Space, button, canvas, column, container, horizontal_rule, horizontal_space, progress_bar, row,
    scrollable, text, text_editor, text_input, vertical_rule,
};
use iced::{Alignment, Color, Element, Font, Length, Subscription, Task, Theme, window};
use kiln_fleet_core::wire_types::{PaneControlStateDto, PresenceEntryDto};

use crate::client::{
    MutationError, MutationOutcome, PaneCaptureResult, WatchStepOutcome, WorkScopeBatch,
};
use crate::core::{
    AutoscaleDecisionView, AutoscaleProviderKind, CLAIM_RENEW_MINUTES, COCKPIT_TABS,
    COMPUTE_SCALE_PROVIDERS, CairnArtifactTab, CairnChangeDetailView, CairnCreateForm,
    CairnPromoteForm, CairnStageFilter, CairnValidationResultView, CallerPermissions,
    CockpitSnapshot, CockpitTab, ComputeScaleInput, ConflictBanner, DEFAULT_AUTOSCALE_MAX_WORKERS,
    DEFAULT_AUTOSCALE_MIN_WORKERS, DEFAULT_AUTOSCALE_POOL_ID, DEFAULT_AUTOSCALE_PRESSURE_PERMILLE,
    DEFAULT_CAIRN_ARCHIVE_REASON, DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS,
    DEFAULT_CAIRN_PROMOTE_PRIORITY, DEFAULT_FORCE_CLEAR_REASON, DEFAULT_LOCAL_URL,
    DEFAULT_NUDGE_TEMPLATE, DEFAULT_REMOTE_URL, DEFAULT_SLURM_CANCEL_REASON,
    DEFAULT_WORK_CANCEL_REASON, DeltaApplyOutcome, FetchOutcome, GaugeAnimator, LivePolicyView,
    MAX_MACHINE_SLOT_CAP, MAX_TOP_CAIRN_REPOS, MAX_TOP_WORK_REPOS, MAX_WORK_PRIORITY,
    PendingMutation, ProjectEnrollForm, RemediationPreview, SAMPLE_EGGLOG_MERGE,
    SAMPLE_EGGLOG_WORKFLOW, SlurmSubmitForm, TARGET_FRAME_SECS, WORK_PAGE_SIZE, WorkAdmitForm,
    WorkSortMode, WorkStatusFilter, abbreviate_id, active_attempt_count, active_claim_sessions,
    apply_watch_batch, build_compute_scale_payload, build_panes_view_model,
    build_presence_heartbeat_request, build_renew_session_request, build_slurm_submit_request,
    check_freshness, classify_attempt_phase_tone, classify_cairn_stage_tone,
    classify_claim_ttl_badge, classify_egglog_output, classify_herdr_pane_badge,
    classify_merge_train_status_tone, classify_slurm_partition_tone, classify_slurm_phase_tone,
    classify_work_badge, compute_provider_label, compute_provider_wire_str, condition_signal_tone,
    default_compute_scale_provider, derive_pane_control_ui_at, filter_and_sort_work_scoped,
    filter_cairn_changes, finalizer_clearable_keys, format_condition_badge_label,
    format_endpoint_label, format_herdr_pane_subtitle, format_machine_conditions_summary,
    format_plain_snapshot, format_slurm_elapsed_limit, format_slurm_max_time,
    format_viewing_indicator, format_whoami_badge, format_work_secondary_meta,
    machine_matches_filter, matches_filter, merge_train_entry_matches_filter,
    normalize_attempt_prompt, normalize_force_clear_reason, pane_meta_key, project_matches_filter,
    should_auto_renew_pane_control, slurm_mutation_allowed, summarize_cairn_repos,
    summarize_cairn_stages, summarize_fairness_strip, summarize_work_queue, summarize_work_repos,
    tab_label, validate_cairn_create_form, validate_cairn_promote_inputs,
    validate_project_enroll_form, validate_work_admit_form, verify_egglog_offline,
    viewers_for_cairn_change, viewers_for_pane, work_meta_key,
};
use crate::rio_terminal::{HcRioSession, HcTransportKind, RioTerminalAction, RioTerminalCanvas};
use crate::theme::{
    BRAND_RED, EDITOR_FG, EDITOR_MUTED, KilnPalette, SIDEBAR_FG, SIDEBAR_MUTED, SignalTone,
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const PANE_CAPTURE_POLL_INTERVAL: Duration = Duration::from_secs(3);
const RIO_PTY_POLL_INTERVAL: Duration = Duration::from_millis(33);
const RIO_VIEWPORT_HEIGHT: f32 = 460.0;
const RIO_DEFAULT_COLS: u16 = 110;
const RIO_DEFAULT_ROWS: u16 = 25;
/// Run a full snapshot refresh every N poll ticks (~10s) so live telemetry gauges,
/// panes, attempts, dispatch state, tokens, and approvals stay fresh alongside
/// 2-second incremental `/v1/watch` control-plane deltas.
const FULL_SYNC_EVERY_TICKS: u64 = 5;

const FONT_MONO: Font = Font {
    family: Family::Name("Berkeley Mono"),
    ..Font::MONOSPACE
};
const FONT_MONO_BOLD: Font = Font {
    family: Family::Name("Berkeley Mono"),
    weight: Weight::Bold,
    ..Font::MONOSPACE
};
const FONT_MONO_ITALIC: Font = Font {
    family: Family::Name("Berkeley Mono"),
    style: FontStyle::Italic,
    ..Font::MONOSPACE
};
const FONT_MONO_BOLD_ITALIC: Font = Font {
    family: Family::Name("Berkeley Mono"),
    weight: Weight::Bold,
    style: FontStyle::Italic,
    ..Font::MONOSPACE
};
const FONT_SANS: Font = Font {
    family: Family::Name("Liberation Sans"),
    ..Font::DEFAULT
};
const FONT_SANS_BOLD: Font = Font {
    family: Family::Name("Liberation Sans"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};
const FONT_SANS_SEMI: Font = Font {
    family: Family::Name("Liberation Sans"),
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

fn filter_input_id() -> text_input::Id {
    text_input::Id::new("cockpit-filter-input")
}

/// Run a blocking operation on an OS thread without stalling the 60 FPS UI
/// loop or Tokio worker threads.
fn off_thread_task<T, F, M>(work: F, map: M) -> Task<Message>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    M: Fn(T) -> Message + Send + 'static,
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

fn main() -> iced::Result {
    let mut url_override: Option<String> = None;
    let mut once = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--once" => once = true,
            "--url" => {
                if let Some(u) = args.next() {
                    url_override = Some(u.trim_end_matches('/').to_owned());
                }
            }
            "--help" | "-h" => {
                println!(
                    "usage: kiln-cockpit-gui [--url URL] [--once]\n\n\
                     Minimal 60 FPS native iced desktop Steering Cockpit for Kiln Factory.\n\
                     Shortcuts: Ctrl+1..6 tabs, Ctrl+F filter, Ctrl+R refresh, Ctrl+D theme, Esc cancel."
                );
                return Ok(());
            }
            _ => {}
        }
    }

    let initial_url = url_override.unwrap_or_else(client::resolve_default_url);
    if once {
        let snap = client::fetch_snapshot(&initial_url);
        print!("{}", format_plain_snapshot(&initial_url, &snap));
        if snap.error.is_some() {
            std::process::exit(1);
        }
        return Ok(());
    }

    iced::application(CockpitApp::title, CockpitApp::update, CockpitApp::view)
        .default_font(FONT_SANS)
        .subscription(CockpitApp::subscription)
        .theme(CockpitApp::theme)
        .window_size((1220.0, 760.0))
        .run_with(move || CockpitApp::new(initial_url))
}

struct CockpitApp {
    url: String,
    endpoint_gen: u64,
    tick_count: u64,
    tab: CockpitTab,
    dark_mode: bool,
    filter: String,
    nudge_text: String,
    finalizer_reason: String,
    last_watch_rv: u64,
    sse_live: bool,
    sse_listening: bool,
    snapshot: CockpitSnapshot,
    gauges: GaugeAnimator,
    last_frame: Option<Instant>,
    fps_estimate: f32,
    pending: Option<PendingMutation>,
    conflict_banner: Option<ConflictBanner>,
    notice: Option<String>,
    loading: bool,
    rio_session: Option<HcRioSession>,
    pane_control: Option<PaneControlStateDto>,
    pane_control_renew_inflight: bool,
    rio_focused: bool,
    rio_interactive: bool,
    rio_quick_send: String,
    rio_cols: u16,
    rio_rows: u16,
    pane_capture_live: bool,
    pane_capture_inflight: bool,
    capture_in_flight: Option<(String, String)>,
    claim_renew_session_input: String,
    work_status_filter: WorkStatusFilter,
    work_repo_filter: Option<String>,
    work_mine_only: bool,
    work_sort_mode: WorkSortMode,
    work_show_admit_form: bool,
    work_admit_form: WorkAdmitForm,
    work_inspected_key: Option<String>,
    work_show_all: bool,
    remediation_preview: Option<RemediationPreview>,
    live_policy: Option<LivePolicyView>,
    compute_scale_provider: AutoscaleProviderKind,
    autoscale_decision: Option<AutoscaleDecisionView>,
    slurm_submit_form: SlurmSubmitForm,
    project_show_enroll_form: bool,
    project_enroll_form: ProjectEnrollForm,
    project_slug_edited: bool,
    cairn_stage_filter: CairnStageFilter,
    cairn_repo_filter: Option<String>,
    cairn_show_create_form: bool,
    cairn_create_form: CairnCreateForm,
    cairn_inspected: Option<(String, String, bool)>,
    cairn_detail: Option<CairnChangeDetailView>,
    cairn_detail_loading: bool,
    cairn_artifact_tab: CairnArtifactTab,
    cairn_artifact_editor: text_editor::Content,
    cairn_depend_input: String,
    cairn_validation: Option<CairnValidationResultView>,
    cairn_promote_form: CairnPromoteForm,
    egglog_editor: text_editor::Content,
    egglog_output: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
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
    OpenRioPane(String, String),
    PaneControlLoaded(u64, Result<PaneControlStateDto, String>),
    AcquirePaneControl(bool),
    ReleasePaneControl(bool),
    PaneControlMutated(u64, Result<PaneControlStateDto, MutationError>),
    PaneControlAutoRenewed(u64, Result<PaneControlStateDto, MutationError>),
    PresenceHeartbeatSent(u64, Result<PresenceEntryDto, String>),
    RioPtyTick,
    RioAction(RioTerminalAction),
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
    ToggleProjectEnrollForm,
    ProjectEnrollRepoChanged(String),
    ProjectEnrollSlugChanged(String),
    ProjectEnrollCheckoutChanged(String),
    ToggleProjectEnrollMode,
    SubmitProjectEnroll,
    SetCairnStageFilter(CairnStageFilter),
    ToggleCairnRepoFilter(Option<String>),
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
    EgglogEdited(text_editor::Action),
    LoadEgglogSample(&'static str),
    RunEgglogRemote,
    RunEgglogOffline,
    EgglogFinished(Result<String, String>),
    ClearEgglogOutput,
}

impl CockpitApp {
    fn new(url: String) -> (Self, Task<Message>) {
        let initial_url = url.clone();
        let start_sse = url.starts_with("https://");
        let ep_gen = 1u64;
        let app = Self {
            url: url.clone(),
            endpoint_gen: ep_gen,
            tick_count: 0,
            tab: CockpitTab::Machines,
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
            rio_session: None,
            pane_control: None,
            pane_control_renew_inflight: false,
            rio_focused: false,
            rio_interactive: false,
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
            remediation_preview: None,
            live_policy: None,
            compute_scale_provider: default_compute_scale_provider(),
            autoscale_decision: None,
            slurm_submit_form: SlurmSubmitForm::default(),
            project_show_enroll_form: false,
            project_enroll_form: ProjectEnrollForm::default(),
            project_slug_edited: false,
            cairn_stage_filter: CairnStageFilter::All,
            cairn_repo_filter: None,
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
            egglog_editor: text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW),
            egglog_output: None,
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

    fn detach_rio_session(&mut self) {
        self.rio_session = None;
        self.pane_control = None;
        self.pane_control_renew_inflight = false;
        self.rio_focused = false;
        self.pane_capture_inflight = false;
        self.capture_in_flight = None;
    }

    fn current_expected_rv(&self) -> Option<u64> {
        let rv = self.last_watch_rv.max(self.snapshot.head_rv);
        (rv > 0).then_some(rv)
    }

    fn caller_permissions(&self) -> CallerPermissions {
        CallerPermissions::from_whoami(self.snapshot.whoami.as_ref())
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

    fn theme(&self) -> Theme {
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
        // Demand-driven 60 FPS frame stream: active ONLY while gauges are easing;
        // completely dormant (0% idle CPU) once settled!
        if self.gauges.is_animating() {
            subs.push(window::frames().map(Message::Frame));
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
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
                    let current_rv = self.last_watch_rv.max(self.snapshot.head_rv);
                    let periodic_full = self.tick_count.is_multiple_of(FULL_SYNC_EVERY_TICKS);
                    if current_rv > 0 && self.snapshot.observed_at_ms > 0 && !periodic_full {
                        tasks.push(off_thread_task(
                            move || client::poll_watch_or_resync(&url, current_rv),
                            move |outcome| Message::WatchChecked(ep_gen, outcome),
                        ));
                    } else if self.snapshot.observed_at_ms > 0 {
                        let prev = self.snapshot.clone();
                        tasks.push(off_thread_task(
                            move || client::fetch_snapshot_cached(&url, Some(&prev)).map(Box::new),
                            move |outcome| Message::SnapshotChecked(ep_gen, outcome),
                        ));
                    } else {
                        tasks.push(off_thread_task(
                            move || Box::new(client::fetch_snapshot(&url)),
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
                    ) {
                        self.pane_control_renew_inflight = true;
                        let url = self.url.clone();
                        let machine = session.machine.clone();
                        let pane_id = session.pane_id.clone();
                        tasks.push(off_thread_task(
                            move || {
                                client::acquire_pane_control(&url, &machine, &pane_id, None, false)
                            },
                            move |res| Message::PaneControlAutoRenewed(ep_gen, res),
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
                if !self.loading {
                    self.loading = true;
                    let url = self.url.clone();
                    tasks.push(off_thread_task(
                        move || Box::new(client::fetch_snapshot(&url)),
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
                self.last_watch_rv = snap.head_rv;
                self.gauges.set_targets(&snap.machines);
                self.snapshot = *snap;
                Task::none()
            }
            Message::SnapshotChecked(ep_gen, outcome) => {
                if ep_gen != self.endpoint_gen {
                    return Task::none();
                }
                self.loading = false;
                match outcome {
                    FetchOutcome::Modified(snap) => {
                        self.last_watch_rv = snap.head_rv;
                        self.gauges.set_targets(&snap.machines);
                        self.snapshot = *snap;
                    }
                    FetchOutcome::NotModified => {
                        // Server confirmed HTTP 304; refresh observation timestamp without re-parsing or UI churn.
                        self.snapshot.observed_at_ms = client::unix_now_ms();
                        self.snapshot.error = None;
                    }
                }
                Task::none()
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
                                off_thread_task(
                                    move || Box::new(client::fetch_snapshot(&url)),
                                    move |snap| Message::SnapshotLoaded(ep_gen, snap),
                                )
                            }
                        }
                    }
                    WatchStepOutcome::Resynced { reason, snapshot } => {
                        self.loading = false;
                        self.last_watch_rv = snapshot.head_rv;
                        self.gauges.set_targets(&snapshot.machines);
                        self.snapshot = *snapshot;
                        if self.pending.is_none()
                            && self.snapshot.error.is_none()
                            && reason.contains("410")
                        {
                            self.notice = Some(
                                "Watch cursor expired (410); resynced full snapshot.".to_owned(),
                            );
                        }
                        Task::none()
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
                            let current_rv = self.last_watch_rv.max(self.snapshot.head_rv);
                            if current_rv > 0 && self.snapshot.observed_at_ms > 0 {
                                tasks.push(off_thread_task(
                                    move || client::poll_watch_or_resync(&url, current_rv),
                                    move |outcome| Message::WatchChecked(ep_gen, outcome),
                                ));
                            } else {
                                tasks.push(off_thread_task(
                                    move || Box::new(client::fetch_snapshot(&url)),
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
                    Err(_) => {
                        self.sse_live = false;
                        Task::none()
                    }
                }
            }
            Message::KeyPressed(key, modifiers) => {
                if self.tab == CockpitTab::Panes && self.rio_interactive && self.rio_focused {
                    return Task::none();
                }
                if matches!(key, Key::Named(keyboard::key::Named::Escape)) {
                    if self.pending.is_some() {
                        self.pending = None;
                        self.notice = Some("Cancelled.".to_owned());
                    } else if !self.filter.is_empty() {
                        self.filter.clear();
                    }
                    return Task::none();
                }
                if (modifiers.control() || modifiers.alt())
                    && let Key::Character(ref ch) = key
                {
                    match ch.as_str() {
                        "1" => return self.update(Message::SelectTab(CockpitTab::Machines)),
                        "2" => return self.update(Message::SelectTab(CockpitTab::Claims)),
                        "3" => return self.update(Message::SelectTab(CockpitTab::Work)),
                        "4" => return self.update(Message::SelectTab(CockpitTab::Panes)),
                        "5" => return self.update(Message::SelectTab(CockpitTab::Cairn)),
                        "6" => return self.update(Message::SelectTab(CockpitTab::Egglog)),
                        "r" | "R" => return self.update(Message::RefreshNow),
                        "f" | "F" if self.tab != CockpitTab::Egglog => {
                            return text_input::focus(filter_input_id());
                        }
                        "d" | "D" => {
                            self.dark_mode = !self.dark_mode;
                            return Task::none();
                        }
                        _ => {}
                    }
                }
                Task::none()
            }
            Message::SelectTab(tab) => {
                if tab != CockpitTab::Panes {
                    self.detach_rio_session();
                }
                self.tab = tab;
                if tab == CockpitTab::Cairn
                    && self.snapshot.projects.is_empty()
                    && self.snapshot.cairn_changes.is_empty()
                    && !self.loading
                {
                    return self.update(Message::RefreshNow);
                }
                Task::none()
            }
            Message::SwitchEndpoint(next_url) => {
                self.endpoint_gen = self.endpoint_gen.saturating_add(1);
                let ep_gen = self.endpoint_gen;
                self.tick_count = 0;
                self.url = next_url;
                self.pending = None;
                self.conflict_banner = None;
                self.notice = None;
                client::clear_etag_cache();
                self.detach_rio_session();
                self.work_inspected_key = None;
                self.cairn_inspected = None;
                self.cairn_detail = None;
                self.cairn_detail_loading = false;
                self.cairn_validation = None;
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
                self.loading = true;
                let mut tasks = vec![off_thread_task(
                    move || Box::new(client::fetch_snapshot(&url)),
                    move |snap| Message::SnapshotLoaded(ep_gen, snap),
                )];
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
                if let PendingMutation::ForceClearFinalizer { reason, .. } = &mutation
                    && let Err(err) = normalize_force_clear_reason(reason)
                {
                    self.notice = Some(err);
                    return Task::none();
                }
                if let PendingMutation::PromptAttempt { message, .. } = &mutation
                    && let Err(err) = normalize_attempt_prompt(message)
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
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation),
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
                        if outcome.message.starts_with("Archived Cairn change")
                            && let Some((_, _, archived)) = &mut self.cairn_inspected
                        {
                            *archived = true;
                        }
                        self.loading = true;
                        let url = self.url.clone();
                        let mut tasks = vec![off_thread_task(
                            move || Box::new(client::fetch_snapshot(&url)),
                            move |snap| Message::SnapshotLoaded(ep_gen, snap),
                        )];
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
                            "Scale plan [{}]: {} ({} -> {}, Δ{})",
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
                let session_candidate = explicit_session
                    .filter(|s| !s.trim().is_empty())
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
                match build_renew_session_request(
                    &session_candidate,
                    None,
                    Some(CLAIM_RENEW_MINUTES),
                ) {
                    Ok(req) => {
                        self.claim_renew_session_input = req.session.clone();
                        self.update(Message::RequestMutation(PendingMutation::RenewSession {
                            session: req.session,
                            tool: req.tool,
                            lease_minutes: req.lease_minutes,
                        }))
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
            Message::SubmitSlurmJobForm => {
                let perms = self.caller_permissions();
                if !slurm_mutation_allowed(perms) {
                    self.notice =
                        Some("Insufficient role permission to submit Slurm jobs.".to_owned());
                    return Task::none();
                }
                let Some(slurm) = self.snapshot.slurm_status.as_ref().filter(|s| s.enabled) else {
                    self.notice =
                        Some("Slurm is unconfigured or disabled on this coordinator.".to_owned());
                    return Task::none();
                };
                let mut form = self.slurm_submit_form.clone();
                if form.partition.trim().is_empty()
                    && let Some(default_part) = slurm.default_partition.as_deref()
                {
                    form.partition = default_part.to_owned();
                }
                match build_slurm_submit_request(&form, self.current_expected_rv()) {
                    Ok(request) => {
                        self.update(Message::RequestMutation(PendingMutation::SubmitSlurmJob {
                            request,
                        }))
                    }
                    Err(err) => {
                        self.notice = Some(err);
                        Task::none()
                    }
                }
            }
            Message::OpenRioPane(machine, pane_id) => {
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
                );
                let auth_header = client::auth_header_value();
                let prefer_coordinator_stream = self.url.starts_with("https://");
                let session = HcRioSession::attach(
                    &machine,
                    &pane_id,
                    terminal_id.as_deref(),
                    self.rio_interactive,
                    self.rio_cols,
                    self.rio_rows,
                    stream_url,
                    auth_header,
                    prefer_coordinator_stream,
                );
                let transport = session.transport;
                let needs_http =
                    transport == HcTransportKind::HttpSnapshot || session.needs_http_fallback;
                let target = session.target_address.clone();
                self.rio_focused = self.rio_interactive;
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
                    self.pane_capture_inflight = true;
                    self.capture_in_flight = Some((machine.clone(), pane_id.clone()));
                    self.notice = Some(format!("Rio HTTP capture {machine}:{pane_id}..."));
                    tasks.push(off_thread_task(
                        move || client::capture_pane(&url, &machine, &pane_id),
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
                let perms = self.caller_permissions();
                if !perms.can_control_panes || (force && !perms.is_admin) {
                    self.notice = Some("Insufficient role permission for pane control.".to_owned());
                    return Task::none();
                }
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let url = self.url.clone();
                let machine = session.machine.clone();
                let pane_id = session.pane_id.clone();
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::acquire_pane_control(&url, &machine, &pane_id, None, force),
                    move |res| Message::PaneControlMutated(ep_gen, res),
                )
            }
            Message::ReleasePaneControl(force) => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let url = self.url.clone();
                let machine = session.machine.clone();
                let pane_id = session.pane_id.clone();
                let ep_gen = self.endpoint_gen;
                off_thread_task(
                    move || client::release_pane_control(&url, &machine, &pane_id, force),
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
                        self.pane_control = Some(state);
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
            Message::PaneControlAutoRenewed(ep_gen, res) => {
                self.pane_control_renew_inflight = false;
                if ep_gen != self.endpoint_gen {
                    return Task::none();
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
                        self.conflict_banner = Some(banner);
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
                let mut trigger_http_fallback: Option<(String, String)> = None;
                if let Some(session) = &mut self.rio_session {
                    session.drain_pty_events();
                    if session.needs_http_fallback && !self.pane_capture_inflight {
                        session.needs_http_fallback = false;
                        trigger_http_fallback =
                            Some((session.machine.clone(), session.pane_id.clone()));
                    }
                }
                if let Some((machine, pane_id)) = trigger_http_fallback {
                    let url = self.url.clone();
                    let ep_gen = self.endpoint_gen;
                    self.pane_capture_inflight = true;
                    self.capture_in_flight = Some((machine.clone(), pane_id.clone()));
                    return off_thread_task(
                        move || client::capture_pane(&url, &machine, &pane_id),
                        move |res| Message::PaneCaptured(ep_gen, true, res),
                    );
                }
                Task::none()
            }
            Message::RioAction(action) => match action {
                RioTerminalAction::FocusChanged(focused) => {
                    self.rio_focused = focused;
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
                RioTerminalAction::PasteRequested => {
                    clipboard::read().map(Message::RioClipboardLoaded)
                }
                RioTerminalAction::KeyInput(bytes) => {
                    let Some(session) = &mut self.rio_session else {
                        return Task::none();
                    };
                    if !self.rio_interactive {
                        return Task::none();
                    }
                    if session.transport == HcTransportKind::LivePty {
                        if let Err(err) = session.write_pty_bytes(&bytes) {
                            self.notice = Some(err);
                        }
                        return Task::none();
                    }
                    // HTTP snapshot fallback interactive key forwarding.
                    let url = self.url.clone();
                    let ep_gen = self.endpoint_gen;
                    let machine = session.machine.clone();
                    let pane_id = session.pane_id.clone();
                    if bytes == b"\x03" {
                        let mutation = PendingMutation::InterruptWindow { machine, pane_id };
                        return off_thread_task(
                            move || client::execute_mutation(&url, &mutation).map(|o| o.message),
                            move |res| Message::RioWindowOpFinished(ep_gen, res),
                        );
                    }
                    let key_name = match bytes.as_slice() {
                        b"\r" | b"\n" => Some("Enter".to_owned()),
                        b"\x7f" | b"\x08" => Some("BSpace".to_owned()),
                        b"\t" => Some("Tab".to_owned()),
                        b"\x1b" => Some("Escape".to_owned()),
                        b"\x1b[A" => Some("Up".to_owned()),
                        b"\x1b[B" => Some("Down".to_owned()),
                        b"\x1b[C" => Some("Right".to_owned()),
                        b"\x1b[D" => Some("Left".to_owned()),
                        b"\x1b[H" => Some("Home".to_owned()),
                        b"\x1b[F" => Some("End".to_owned()),
                        b"\x1b[5~" => Some("PPage".to_owned()),
                        b"\x1b[6~" => Some("NPage".to_owned()),
                        _ => None,
                    };
                    if let Some(k) = key_name {
                        let mutation = PendingMutation::SendWindowKeys {
                            machine,
                            pane_id,
                            keys: vec![k],
                        };
                        return off_thread_task(
                            move || client::execute_mutation(&url, &mutation).map(|o| o.message),
                            move |res| Message::RioWindowOpFinished(ep_gen, res),
                        );
                    }
                    if let Ok(text_str) = std::str::from_utf8(&bytes)
                        && !text_str.is_empty()
                        && !text_str.chars().any(char::is_control)
                    {
                        let mutation = PendingMutation::SendWindowText {
                            machine,
                            pane_id,
                            text: text_str.to_owned(),
                        };
                        return off_thread_task(
                            move || client::execute_mutation(&url, &mutation).map(|o| o.message),
                            move |res| Message::RioWindowOpFinished(ep_gen, res),
                        );
                    }
                    Task::none()
                }
            },
            Message::ToggleRioMode => {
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
                let text_to_send = self.rio_quick_send.clone();
                if text_to_send.trim().is_empty() {
                    return Task::none();
                }
                let Some(session) = &mut self.rio_session else {
                    return Task::none();
                };
                if session.transport == HcTransportKind::LivePty && session.interactive {
                    let mut payload = text_to_send.into_bytes();
                    payload.push(b'\r');
                    match session.write_pty_bytes(&payload) {
                        Ok(()) => {
                            self.rio_quick_send.clear();
                        }
                        Err(err) => self.notice = Some(err),
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowText {
                    machine: session.machine.clone(),
                    pane_id: session.pane_id.clone(),
                    text: format!("{text_to_send}\n"),
                };
                self.rio_quick_send.clear();
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation).map(|o| o.message),
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioSendCtrlC => {
                let Some(session) = &mut self.rio_session else {
                    return Task::none();
                };
                if session.transport == HcTransportKind::LivePty && session.interactive {
                    if let Err(err) = session.write_pty_bytes(b"\x03") {
                        self.notice = Some(err);
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowKeys {
                    machine: session.machine.clone(),
                    pane_id: session.pane_id.clone(),
                    keys: vec!["C-c".to_owned()],
                };
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation).map(|o| o.message),
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioSendEsc => {
                let Some(session) = &mut self.rio_session else {
                    return Task::none();
                };
                if session.transport == HcTransportKind::LivePty && session.interactive {
                    if let Err(err) = session.write_pty_bytes(b"\x1b") {
                        self.notice = Some(err);
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowKeys {
                    machine: session.machine.clone(),
                    pane_id: session.pane_id.clone(),
                    keys: vec!["Escape".to_owned()],
                };
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation).map(|o| o.message),
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioInterruptPane => {
                let Some(session) = &self.rio_session else {
                    return Task::none();
                };
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::InterruptWindow {
                    machine: session.machine.clone(),
                    pane_id: session.pane_id.clone(),
                };
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation).map(|o| o.message),
                    move |res| Message::RioWindowOpFinished(ep_gen, res),
                )
            }
            Message::RioClipboardLoaded(opt_text) => {
                let Some(pasted) = opt_text.filter(|s| !s.is_empty()) else {
                    return Task::none();
                };
                let Some(session) = &mut self.rio_session else {
                    return Task::none();
                };
                if !self.rio_interactive {
                    return Task::none();
                }
                if session.transport == HcTransportKind::LivePty {
                    if let Err(err) = session.write_pty_bytes(pasted.as_bytes()) {
                        self.notice = Some(err);
                    }
                    return Task::none();
                }
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::SendWindowText {
                    machine: session.machine.clone(),
                    pane_id: session.pane_id.clone(),
                    text: pasted,
                };
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation).map(|o| o.message),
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
                            self.pane_capture_inflight = true;
                            return off_thread_task(
                                move || client::capture_pane(&url, &machine, &pane_id),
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
                self.detach_rio_session();
                Task::none()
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
                let ep_gen = self.endpoint_gen;
                self.pane_capture_inflight = true;
                off_thread_task(
                    move || client::capture_pane(&url, &machine, &pane_id),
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
                if !is_poll {
                    self.capture_in_flight = None;
                    self.pane_capture_inflight = false;
                } else {
                    self.pane_capture_inflight = self.capture_in_flight.is_some();
                }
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
                match validate_work_admit_form(&self.work_admit_form) {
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
                match validate_project_enroll_form(&self.project_enroll_form) {
                    Ok(mut mutation) => {
                        if let PendingMutation::EnrollProject { expected_rv, .. } = &mut mutation {
                            *expected_rv = self.current_expected_rv();
                        }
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
                Task::none()
            }
            Message::ToggleCairnRepoFilter(repo) => {
                if self.cairn_repo_filter == repo {
                    self.cairn_repo_filter = None;
                } else {
                    self.cairn_repo_filter = repo;
                }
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
                match validate_cairn_create_form(&self.cairn_create_form) {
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
                Task::batch([
                    off_thread_task(
                        move || client::fetch_cairn_detail(&url, &repository, &change_id, archived),
                        move |res| match &res {
                            Ok(d) => Message::CairnDetailLoaded(
                                ep_gen,
                                d.repository.clone(),
                                d.change_id.clone(),
                                res,
                            ),
                            Err(_) => Message::CairnDetailLoaded(
                                ep_gen,
                                String::new(),
                                String::new(),
                                res,
                            ),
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
                self.cairn_detail_loading = false;
                match res {
                    Ok(detail) => {
                        let matches_open =
                            self.cairn_inspected.as_ref().is_some_and(|(r, c, _)| {
                                (r == &repo && c == &change_id)
                                    || (r == &detail.repository && c == &detail.change_id)
                            });
                        if matches_open {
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
                        self.notice = Some(format!("Failed to load Cairn detail: {err}"));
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
                let Some((repo, change_id, _)) = &self.cairn_inspected else {
                    return Task::none();
                };
                let content = self.cairn_artifact_editor.text();
                if content.trim().is_empty() {
                    self.notice = Some("Artifact content must not be empty.".to_owned());
                    return Task::none();
                }
                let expected_blake3 = self
                    .cairn_detail
                    .as_ref()
                    .and_then(|d| d.artifact_blake3(self.cairn_artifact_tab));
                self.pending = Some(PendingMutation::CairnUpdateArtifact {
                    repository: repo.clone(),
                    change_id: change_id.clone(),
                    artifact: self.cairn_artifact_tab.as_wire_str().to_owned(),
                    content,
                    expected_blake3,
                });
                Task::none()
            }
            Message::CairnDependInputChanged(val) => {
                self.cairn_depend_input = val;
                Task::none()
            }
            Message::AddCairnDependency => {
                let Some((repo, change_id, _)) = &self.cairn_inspected else {
                    return Task::none();
                };
                let dep = self.cairn_depend_input.trim().to_owned();
                if dep.is_empty() {
                    self.notice = Some("Enter a dependency change ID first.".to_owned());
                    return Task::none();
                }
                self.pending = Some(PendingMutation::CairnDepend {
                    repository: repo.clone(),
                    change_id: change_id.clone(),
                    dependency: dep,
                    action: "add".to_owned(),
                });
                Task::none()
            }
            Message::ValidateCairnNow(repository, change_id) => {
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let mutation = PendingMutation::CairnValidate {
                    repository,
                    change_id,
                };
                self.notice = Some("Running Cairn gate validation...".to_owned());
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation),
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
                        let url = self.url.clone();
                        off_thread_task(
                            move || Box::new(client::fetch_snapshot(&url)),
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
                let Some((repo, change_id, _)) = &self.cairn_inspected else {
                    return Task::none();
                };
                match validate_cairn_promote_inputs(
                    repo,
                    change_id,
                    &self.cairn_promote_form.priority,
                    self.cairn_promote_form.interactive,
                    &self.cairn_promote_form.permitted_paths,
                    &self.cairn_promote_form.budget_attempts,
                ) {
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
            Message::EgglogEdited(action) => {
                self.egglog_editor.perform(action);
                Task::none()
            }
            Message::LoadEgglogSample(sample) => {
                self.egglog_editor = text_editor::Content::with_text(sample);
                self.egglog_output = None;
                Task::none()
            }
            Message::RunEgglogRemote => {
                let url = self.url.clone();
                let payload = self.egglog_editor.text();
                self.notice = Some("Verifying via /api/verify/egglog...".to_owned());
                off_thread_task(
                    move || client::verify_egglog(&url, &payload),
                    Message::EgglogFinished,
                )
            }
            Message::RunEgglogOffline => {
                let payload = self.egglog_editor.text();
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
            Message::EgglogFinished(res) => {
                match res {
                    Ok(receipt) => {
                        self.notice = Some("Proof receipt received.".to_owned());
                        self.egglog_output = Some(receipt);
                    }
                    Err(err) => {
                        self.notice = Some(format!("Egglog error: {err}"));
                        self.egglog_output = Some(err);
                    }
                }
                Task::none()
            }
            Message::ClearEgglogOutput => {
                self.egglog_output = None;
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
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

        for (idx, &(tab, label)) in COCKPIT_TABS.iter().enumerate() {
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
                CockpitTab::Panes => {
                    format!("{active_attempts}/{}", self.snapshot.panes.len())
                }
                CockpitTab::Cairn => {
                    let counts = summarize_cairn_stages(&self.snapshot.cairn_changes);
                    format!("{}", counts.total_active)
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
                    .color(if active { BRAND_RED } else { SIDEBAR_MUTED }),
                text(label.to_uppercase())
                    .font(if active { FONT_MONO_BOLD } else { FONT_MONO })
                    .size(11)
                    .color(if active { SIDEBAR_FG } else { SIDEBAR_MUTED }),
                horizontal_space(),
                text(count).font(FONT_MONO).size(11).color(if active {
                    SIDEBAR_FG
                } else {
                    SIDEBAR_MUTED
                }),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            let item_btn = button(label_row)
                .style(theme::sidebar_nav_button_style(active))
                .padding([8, 10])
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
            text("CTRL+1..6 · F · R · D · ESC")
                .font(FONT_MONO)
                .size(9)
                .color(SIDEBAR_MUTED),
        ]
        .spacing(6);

        let rail = column![
            brand,
            horizontal_rule(1).style(theme::sidebar_rule_style()),
            nav,
            Space::with_height(Length::Fill),
            horizontal_rule(1).style(theme::sidebar_rule_style()),
            controls,
        ]
        .spacing(14)
        .padding([18, 14])
        .width(Length::Fixed(224.0))
        .height(Length::Fill);

        container(rail)
            .width(Length::Fixed(224.0))
            .height(Length::Fill)
            .style(theme::sidebar_style())
            .into()
    }

    fn view_workspace(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut content = column![
            self.view_page_header(p),
            theme::title_rule(p),
            self.view_metrics_strip(p),
        ]
        .spacing(14);

        if let Some(pending) = &self.pending {
            content = content.push(
                container(
                    row![
                        text("CONFIRM ACTION")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.warning),
                        text(pending.summary())
                            .size(13)
                            .color(p.foreground)
                            .width(Length::Fill),
                        button(text("CONFIRM").font(FONT_MONO_BOLD).size(11))
                            .style(theme::danger_button_style(p))
                            .padding([6, 12])
                            .on_press(Message::ConfirmMutation),
                        button(text("ESC").font(FONT_MONO).size(11))
                            .style(theme::secondary_button_style(p))
                            .padding([6, 10])
                            .on_press(Message::CancelMutation),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(theme::confirm_banner_style(p)),
            );
        }

        if let Some(conflict) = &self.conflict_banner {
            content = content.push(
                container(
                    row![
                        text(&conflict.title)
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.warning),
                        text(&conflict.detail)
                            .size(12)
                            .color(p.foreground)
                            .width(Length::Fill),
                        button(text("RELOAD LATEST").font(FONT_MONO_BOLD).size(11))
                            .style(theme::primary_button_style(p))
                            .padding([6, 12])
                            .on_press(Message::ReloadAfterConflict),
                        button(text("×").font(FONT_MONO_BOLD).size(11))
                            .style(theme::ghost_button_style(p))
                            .padding([4, 8])
                            .on_press(Message::DismissConflict),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(theme::confirm_banner_style(p)),
            );
        }

        if let Some(err) = &self.snapshot.error {
            content = content.push(
                container(
                    text(format!("ERR  {err}"))
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.danger),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::error_banner_style(p)),
            );
        }
        if let Some(notice) = &self.notice {
            content = content.push(
                container(
                    row![
                        text(notice)
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.info)
                            .width(Length::Fill),
                        button(text("×").font(FONT_MONO_BOLD).size(11))
                            .style(theme::ghost_button_style(p))
                            .padding([2, 7])
                            .on_press(Message::DismissNotice),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::notice_banner_style(p)),
            );
        }

        if self.tab != CockpitTab::Egglog {
            let mut filter_row = row![
                text("FILTER")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                text_input("Filter hosts, claims, repos, panes… (Ctrl+F)", &self.filter)
                    .id(filter_input_id())
                    .style(theme::input_style(p))
                    .on_input(Message::FilterChanged)
                    .width(Length::Fill)
                    .padding([7, 10])
                    .size(12),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            if self.tab == CockpitTab::Work {
                filter_row = filter_row.push(
                    button(
                        text(if self.work_mine_only {
                            "MINE ONLY ✓"
                        } else {
                            "MINE ONLY"
                        })
                        .font(FONT_MONO_BOLD)
                        .size(10),
                    )
                    .style(theme::action_button_style(p, self.work_mine_only))
                    .padding([7, 10])
                    .on_press(Message::ToggleWorkMineOnly),
                );
            }

            if !self.filter.is_empty() {
                filter_row = filter_row.push(
                    button(text("CLEAR").font(FONT_MONO).size(10))
                        .style(theme::secondary_button_style(p))
                        .padding([7, 10])
                        .on_press(Message::FilterChanged(String::new())),
                );
            }
            content = content.push(filter_row);
        }

        let body: Element<'_, Message> = match self.tab {
            CockpitTab::Machines => self.view_machines(p),
            CockpitTab::Claims => self.view_claims(p),
            CockpitTab::Work => self.view_work(p),
            CockpitTab::Panes => self.view_panes(p),
            CockpitTab::Cairn => self.view_cairn(p),
            CockpitTab::Egglog => self.view_egglog(p),
        };

        content = content.push(scrollable(body).height(Length::Fill));

        container(content.padding([20, 24]))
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

        let (eyebrow, title) = match self.tab {
            CockpitTab::Machines => ("FLEET TELEMETRY · PRESSURE & OIDC", "Enrolled Machines"),
            CockpitTab::Claims => (
                "COORDINATOR AUTHORITY · FENCES & API TOKENS",
                "Active Claims & Tokens",
            ),
            CockpitTab::Work => ("MERGE TRAIN · WORK QUEUE · PR GATES", "Merge & Work Queue"),
            CockpitTab::Panes => ("LIVE HERDR CORE (HC) · OSC 7501", "Active Attempts & Panes"),
            CockpitTab::Cairn => ("CAIRN LIFECYCLE · DYNAMIC PROJECTS", "Cairn & Projects"),
            CockpitTab::Egglog => ("FORMAL VERIFICATION · E-GRAPHS", "Egglog Proof Runner"),
        };

        let dot_color = if is_live { p.success } else { p.danger };
        let conn_pill = container(
            row![
                theme::status_dot(dot_color, 7.0),
                text(format!("{stream_mode} · {fresh_text}"))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(dot_color),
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

        let perms = self.caller_permissions();
        let dispatch_btn = button(
            text(if is_paused { "RESUME" } else { "PAUSE" })
                .font(FONT_MONO_BOLD)
                .size(11),
        )
        .style(theme::action_button_style(p, is_paused))
        .padding([6, 12])
        .on_press_maybe(perms.is_admin.then_some(Message::RequestMutation(
            PendingMutation::DispatchPause { pause: !is_paused },
        )));

        let pending_approvals = self
            .snapshot
            .approvals
            .iter()
            .filter(|a| a.status.eq_ignore_ascii_case("pending"))
            .count();

        let mut telemetry_badges = row![conn_pill, rv_badge, fin_badge]
            .spacing(8)
            .align_y(Alignment::Center);
        if let Some(whoami) = &self.snapshot.whoami {
            let (badge_label, badge_tone) = format_whoami_badge(whoami);
            telemetry_badges = telemetry_badges.push(signal_badge(p, badge_tone, badge_label));
        }
        if let Some(wi) = &self.snapshot.workload_identity {
            let kid_label = wi
                .active_kid
                .as_deref()
                .map_or_else(|| "none".to_owned(), |kid| abbreviate_id(kid, 8));
            telemetry_badges = telemetry_badges.push(signal_badge(
                p,
                SignalTone::Info,
                format!("OIDC {kid_label} ({}K)", wi.key_count),
            ));
        }
        if pending_approvals > 0 {
            telemetry_badges = telemetry_badges.push(signal_badge(
                p,
                SignalTone::Warning,
                format!("PR:{pending_approvals}"),
            ));
        }

        let top_row = row![
            column![
                text(eyebrow)
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                text(title)
                    .font(FONT_SANS_BOLD)
                    .size(22)
                    .color(p.foreground),
            ]
            .spacing(2),
            horizontal_space(),
            row![dispatch_badge, dispatch_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        ]
        .align_y(Alignment::End)
        .width(Length::Fill);

        column![top_row, telemetry_badges]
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
                "AVAILABLE HOSTS",
                format!("{avail_hosts} / {total_hosts}"),
                if avail_hosts > 0 { p.success } else { p.danger },
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            metric_cell(
                p,
                "OPEN CLAIMS",
                format!("{}", self.snapshot.claims.len()),
                p.foreground,
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            metric_cell(
                p,
                "QUEUED WORK",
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
                "ATTEMPTS / PANES",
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
                "RV / FINALIZERS",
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
        .height(Length::Fixed(66.0))
        .width(Length::Fill);

        container(strip)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_machines(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut rows = column![
            panel_header(
                p,
                "ENROLLED MACHINES & LIVE RESOURCE PRESSURE",
                "60 FPS DEMAND-DRIVEN TELEMETRY",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for m in &self.snapshot.machines {
            if !machine_matches_filter(m, &self.filter) {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let (state_label, tone) = if m.draining {
                ("DRAINING", SignalTone::Warning)
            } else if m.overloaded {
                ("OVERLOADED", SignalTone::Danger)
            } else if m.health.eq_ignore_ascii_case("available") {
                ("AVAILABLE", SignalTone::Success)
            } else {
                ("UNAVAILABLE", SignalTone::Danger)
            };

            let is_cordoned = m.cordon_reason.is_some();
            let mut header = row![
                text(&m.name)
                    .font(FONT_MONO_BOLD)
                    .size(15)
                    .color(p.foreground),
                signal_badge(p, tone, state_label.to_owned()),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if let Some(drift) = &m.drift_state {
                let (drift_label, drift_tone) = match drift.as_str() {
                    "in_sync" => ("IN_SYNC".to_owned(), SignalTone::Success),
                    "drifted" => ("DRIFTED".to_owned(), SignalTone::Warning),
                    "degraded" => ("DEGRADED".to_owned(), SignalTone::Danger),
                    other => (other.to_uppercase(), SignalTone::Queued),
                };
                header = header.push(signal_badge(p, drift_tone, drift_label));
            }
            if is_cordoned {
                header = header.push(signal_badge(
                    p,
                    SignalTone::Warning,
                    "[CORDONED]".to_owned(),
                ));
            }

            let live_slot_override = self
                .live_policy
                .as_ref()
                .and_then(|lp| lp.machine_slot_overrides.get(&m.name))
                .copied();
            let effective_cap = live_slot_override
                .unwrap_or_else(|| u32::try_from(m.cap_slots).unwrap_or(MAX_MACHINE_SLOT_CAP))
                .min(MAX_MACHINE_SLOT_CAP);
            let can_dec = effective_cap > 0;
            let can_inc = effective_cap < MAX_MACHINE_SLOT_CAP;
            let dec_slots = effective_cap.saturating_sub(1);
            let inc_slots = effective_cap.saturating_add(1).min(MAX_MACHINE_SLOT_CAP);

            header = header
                .push(horizontal_space())
                .push(
                    button(
                        text(if is_cordoned { "UNCORDON" } else { "CORDON" })
                            .font(FONT_MONO_BOLD)
                            .size(11),
                    )
                    .style(theme::action_button_style(p, is_cordoned))
                    .padding([5, 11])
                    .on_press(Message::RequestMutation(
                        PendingMutation::CordonMachine {
                            machine: m.name.clone(),
                            cordon: !is_cordoned,
                            reason: "kiln-cockpit-gui operator cordon".to_owned(),
                        },
                    )),
                )
                .push(
                    button(
                        text(if m.draining { "UNDRAIN" } else { "DRAIN" })
                            .font(FONT_MONO_BOLD)
                            .size(11),
                    )
                    .style(theme::action_button_style(p, m.draining))
                    .padding([5, 11])
                    .on_press(Message::RequestMutation(
                        PendingMutation::DrainMachine {
                            machine: m.name.clone(),
                            draining: !m.draining,
                        },
                    )),
                );

            let mut meta_row = row![
                text(format!("SLOTS {}/{}", m.free_slots, m.cap_slots))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                button(text("-1").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([3, 7])
                    .on_press_maybe(can_dec.then(|| {
                        Message::RequestMutation(PendingMutation::ReloadConfig {
                            machine_slot: Some((m.name.clone(), dec_slots)),
                            autonomous_reconcile: None,
                            auto_remediate: None,
                            reload_from_disk: false,
                        })
                    })),
                button(text("+1").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([3, 7])
                    .on_press_maybe(can_inc.then(|| {
                        Message::RequestMutation(PendingMutation::ReloadConfig {
                            machine_slot: Some((m.name.clone(), inc_slots)),
                            autonomous_reconcile: None,
                            auto_remediate: None,
                            reload_from_disk: false,
                        })
                    })),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if let Some(ov) = live_slot_override {
                meta_row =
                    meta_row.push(signal_badge(p, SignalTone::Info, format!("OVERRIDE:{ov}")));
            }

            meta_row = meta_row.push(
                text(format!("taints={}", m.taint_count))
                    .font(FONT_MONO)
                    .size(11)
                    .color(if m.taint_count > 0 {
                        p.warning
                    } else {
                        p.muted_foreground
                    }),
            );

            let mut item = column![header, meta_row].spacing(8);

            if !m.conditions.is_empty() || m.drift_detail.is_some() {
                let mut cond_row = row![
                    text("CONDITIONS")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                for cond in &m.conditions {
                    cond_row = cond_row.push(signal_badge(
                        p,
                        condition_signal_tone(cond),
                        format_condition_badge_label(cond),
                    ));
                }
                if let Some(detail) = &m.drift_detail {
                    cond_row = cond_row.push(
                        text(detail)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    );
                }
                item = item.push(cond_row);

                let cond_summary = format_machine_conditions_summary(&m.conditions);
                let has_attention = m.conditions.iter().any(|c| {
                    !c.reason.is_empty()
                        && (!c.status.eq_ignore_ascii_case("true")
                            || c.kind.eq_ignore_ascii_case("degraded"))
                });
                if has_attention && !cond_summary.is_empty() {
                    item = item.push(text(cond_summary).font(FONT_MONO).size(11).color(p.warning));
                }
            }

            if let Some(reason) = &m.cordon_reason {
                item = item.push(
                    text(format!("CORDON REASON: {reason}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.warning),
                );
            }

            if let (Some(cpu), Some(mem)) = (m.cpu_pct, m.mem_pct) {
                let smooth_cpu = self.gauges.display(&m.name, "cpu", cpu);
                let smooth_mem = self.gauges.display(&m.name, "mem", mem);
                let mut meters = row![
                    meter_block(p, "CPU", smooth_cpu),
                    meter_block(p, "RAM", smooth_mem),
                ]
                .spacing(18);
                if let Some(gpu) = m.gpu_pct {
                    let smooth_gpu = self.gauges.display(&m.name, "gpu", gpu);
                    meters = meters.push(meter_block(p, "GPU", smooth_gpu));
                }
                item = item.push(meters);
            } else {
                item = item.push(
                    text("NO PRESSURE SAMPLE RECEIVED")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                );
            }

            rows = rows.push(container(item).padding([14, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching hosts.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let machines_panel = container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        column![
            machines_panel,
            self.view_live_sdlc_panel(p),
            self.view_slurm_cluster_panel(p),
            self.view_workload_identity_panel(p),
            self.view_reconcile_plan_panel(p),
            self.view_finalizers_panel(p),
        ]
        .spacing(12)
        .into()
    }

    fn view_live_sdlc_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "LIVE SDLC CONTROL & COMPUTE AUTOSCALING",
                "POST /V1/CONFIG/RELOAD · /V1/COMPUTE/SCALE/{PLAN,APPLY}",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let auto_reconcile = self
            .live_policy
            .as_ref()
            .is_some_and(|lp| lp.autonomous_reconcile);
        let auto_remediate = self
            .live_policy
            .as_ref()
            .is_some_and(|lp| lp.auto_remediate);

        let mut policy_status = row![
            text("LIVE POLICY")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if let Some(lp) = &self.live_policy {
            policy_status = policy_status
                .push(signal_badge(
                    p,
                    SignalTone::Info,
                    format!("GEN:{}", lp.generation),
                ))
                .push(signal_badge(
                    p,
                    if lp.autonomous_reconcile {
                        SignalTone::Success
                    } else {
                        SignalTone::Queued
                    },
                    if lp.autonomous_reconcile {
                        "RECONCILE:ON".to_owned()
                    } else {
                        "RECONCILE:OFF".to_owned()
                    },
                ))
                .push(signal_badge(
                    p,
                    if lp.auto_remediate {
                        SignalTone::Success
                    } else {
                        SignalTone::Queued
                    },
                    if lp.auto_remediate {
                        "AUTO_REMEDIATE:ON".to_owned()
                    } else {
                        "AUTO_REMEDIATE:OFF".to_owned()
                    },
                ));
            if !lp.machine_slot_overrides.is_empty() {
                policy_status = policy_status.push(signal_badge(
                    p,
                    SignalTone::Warning,
                    format!("OVERRIDES:{}", lp.machine_slot_overrides.len()),
                ));
            }
        } else {
            policy_status = policy_status.push(signal_badge(
                p,
                SignalTone::Queued,
                "UNSYNCED (CLICK RELOAD DISK)".to_owned(),
            ));
        }

        let policy_actions = row![
            button(
                text(if auto_reconcile {
                    "RECONCILE: ON"
                } else {
                    "RECONCILE: OFF"
                })
                .font(FONT_MONO_BOLD)
                .size(10),
            )
            .style(theme::action_button_style(p, auto_reconcile))
            .padding([5, 10])
            .on_press(Message::RequestMutation(PendingMutation::ReloadConfig {
                machine_slot: None,
                autonomous_reconcile: Some(!auto_reconcile),
                auto_remediate: None,
                reload_from_disk: false,
            })),
            button(
                text(if auto_remediate {
                    "REMEDIATE: ON"
                } else {
                    "REMEDIATE: OFF"
                })
                .font(FONT_MONO_BOLD)
                .size(10),
            )
            .style(theme::action_button_style(p, auto_remediate))
            .padding([5, 10])
            .on_press(Message::RequestMutation(PendingMutation::ReloadConfig {
                machine_slot: None,
                autonomous_reconcile: None,
                auto_remediate: Some(!auto_remediate),
                reload_from_disk: false,
            })),
            button(text("RELOAD DISK").font(FONT_MONO_BOLD).size(10))
                .style(theme::primary_button_style(p))
                .padding([5, 10])
                .on_press(Message::RequestMutation(PendingMutation::ReloadConfig {
                    machine_slot: None,
                    autonomous_reconcile: None,
                    auto_remediate: None,
                    reload_from_disk: true,
                })),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        panel = panel
            .push(
                container(column![policy_status, policy_actions].spacing(8))
                    .padding([10, 16])
                    .width(Length::Fill),
            )
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

        let (queue_depth, active_workers, idle_workers, pressure_permille) =
            live_scale_observation(&self.snapshot);
        let selected_provider_wire = compute_provider_wire_str(self.compute_scale_provider);
        let mut provider_row = row![
            text("PROVIDER")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for kind in COMPUTE_SCALE_PROVIDERS {
            let active = self.compute_scale_provider == kind;
            provider_row = provider_row.push(
                button(
                    text(compute_provider_label(kind))
                        .font(FONT_MONO_BOLD)
                        .size(10),
                )
                .style(theme::action_button_style(p, active))
                .padding([3, 8])
                .on_press(Message::SelectComputeScaleProvider(kind)),
            );
        }

        let mut scale_info = row![
            text("COMPUTE SCALE")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        if let Some(dec) = &self.autoscale_decision {
            let tone = match dec.action.as_str() {
                "scale_up" => SignalTone::Success,
                "scale_down" => SignalTone::Info,
                "budget_capped" => SignalTone::Danger,
                "cooldown_active" => SignalTone::Warning,
                _ => SignalTone::Queued,
            };
            scale_info = scale_info
                .push(signal_badge(p, tone, dec.action.to_uppercase()))
                .push(
                    text(format!(
                        "{}  {} -> {} (Δ{})  ·  {}",
                        dec.pool_id, dec.current_workers, dec.target_workers, dec.delta, dec.reason
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.foreground)
                    .width(Length::Fill),
                );
        } else {
            scale_info = scale_info.push(
                text(format!(
                    "POOL {} ({}) · bounds {}..={} · q={} act={} idle={} p={}%",
                    DEFAULT_AUTOSCALE_POOL_ID,
                    selected_provider_wire,
                    DEFAULT_AUTOSCALE_MIN_WORKERS,
                    DEFAULT_AUTOSCALE_MAX_WORKERS,
                    queue_depth,
                    active_workers,
                    idle_workers,
                    pressure_permille / 10,
                ))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .width(Length::Fill),
            );
        }

        let scale_row = row![
            scale_info,
            button(text("SCALE PLAN").font(FONT_MONO_BOLD).size(10))
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press(Message::PlanComputeScale),
            button(text("SCALE APPLY").font(FONT_MONO_BOLD).size(10))
                .style(theme::primary_button_style(p))
                .padding([5, 10])
                .on_press(Message::RequestMutation(
                    PendingMutation::ApplyComputeScale {
                        pool_id: DEFAULT_AUTOSCALE_POOL_ID.to_owned(),
                        provider: selected_provider_wire.to_owned(),
                        min_workers: DEFAULT_AUTOSCALE_MIN_WORKERS,
                        max_workers: DEFAULT_AUTOSCALE_MAX_WORKERS,
                        queue_depth,
                        active_workers,
                        idle_workers,
                        pressure_permille,
                    },
                )),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        panel = panel.push(
            container(column![provider_row, scale_row].spacing(8))
                .padding([10, 16])
                .width(Length::Fill),
        );

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_slurm_cluster_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let can_mutate = slurm_mutation_allowed(perms);
        let slurm_opt = self.snapshot.slurm_status.as_ref();
        let slurm_enabled = slurm_opt.is_some_and(|s| s.enabled);

        let mut panel = column![
            panel_header(
                p,
                "SLURM CLUSTER",
                "GET /V1/SLURM/STATUS · POST /V1/SLURM/{SUBMIT,JOBS/:ID/CANCEL}",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        // Status header + active / max_in_flight
        let mut status_row = row![].spacing(8).align_y(Alignment::Center);
        match slurm_opt {
            Some(slurm) if slurm.enabled => {
                let cluster = slurm.cluster.as_deref().unwrap_or("default");
                status_row = status_row
                    .push(signal_badge(
                        p,
                        SignalTone::Success,
                        format!("SLURM ONLINE · {cluster}"),
                    ))
                    .push(signal_badge(
                        p,
                        SignalTone::Info,
                        format!("JOBS {}/{}", slurm.active_jobs, slurm.max_in_flight),
                    ));
                if let Some(def_part) = slurm.default_partition.as_deref() {
                    status_row = status_row.push(
                        text(format!("DEFAULT: {def_part}"))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    );
                }
            }
            Some(slurm) if slurm.configured => {
                let cluster = slurm.cluster.as_deref().unwrap_or("default");
                status_row = status_row.push(signal_badge(
                    p,
                    SignalTone::Warning,
                    format!("SLURM DISABLED · {cluster}"),
                ));
            }
            _ => {
                status_row = status_row.push(signal_badge(
                    p,
                    SignalTone::Queued,
                    "SLURM UNCONFIGURED".to_owned(),
                ));
            }
        }
        status_row = status_row.push(horizontal_space());
        if let Some(err) = slurm_opt.and_then(|s| s.error.as_deref()) {
            status_row = status_row.push(
                text(format!("ERR: {err}"))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.danger),
            );
        }
        panel = panel.push(container(status_row).padding([10, 16]).width(Length::Fill));

        // Partition summary cards
        if let Some(slurm) = slurm_opt
            && !slurm.partitions.is_empty()
        {
            panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            let mut cards_row = row![].spacing(8).align_y(Alignment::Center);
            for part in &slurm.partitions {
                let state_tone = classify_slurm_partition_tone(&part.state);
                let part_name = part.name.clone();
                let card_body = column![
                    row![
                        text(&part.name)
                            .font(FONT_MONO_BOLD)
                            .size(12)
                            .color(p.foreground),
                        signal_badge(p, state_tone, part.state.to_uppercase()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(format!(
                        "NODES {}/{} IDLE  ·  GPUS {}/{} FREE",
                        part.nodes_idle, part.nodes_total, part.gpus_idle, part.gpus_total
                    ))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
                    text(format!(
                        "CPUS {}/{}  ·  MAX {}",
                        part.cpus_idle,
                        part.cpus_total,
                        format_slurm_max_time(part.max_time_minutes)
                    ))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
                ]
                .spacing(3);
                cards_row = cards_row.push(
                    button(container(card_body).padding([6, 10]))
                        .style(theme::secondary_button_style(p))
                        .padding(0)
                        .on_press(Message::SlurmPartitionChanged(part_name)),
                );
            }
            panel = panel.push(
                container(
                    column![
                        text("PARTITIONS")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground),
                        cards_row,
                    ]
                    .spacing(6),
                )
                .padding([10, 16])
                .width(Length::Fill),
            );
        }

        // Active/recent Slurm jobs list
        if let Some(slurm) = slurm_opt
            && !slurm.jobs.is_empty()
        {
            panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            let mut jobs_col = column![
                text("SLURM JOBS")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
            ]
            .spacing(6);
            for job in &slurm.jobs {
                let phase_tone = classify_slurm_phase_tone(&job.phase);
                let short_corr = abbreviate_id(&job.correlation_id, 10);
                let elapsed_limit =
                    format_slurm_elapsed_limit(job.elapsed_secs, job.time_limit_minutes);
                let tenant_str = job.tenant.as_deref().unwrap_or("-");
                let mut job_row = row![
                    column![
                        row![
                            text(short_corr)
                                .font(FONT_MONO_BOLD)
                                .size(12)
                                .color(p.foreground),
                            signal_badge(p, SignalTone::Info, job.external_ref.clone()),
                            signal_badge(p, phase_tone, job.phase.to_uppercase()),
                            text(&job.partition)
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .color(p.muted_foreground),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        text(format!(
                            "{}  ·  {} GPU / {} CPU / {} MiB  ·  tenant: {}  ·  {}",
                            job.name, job.gpus, job.cpus, job.memory_mb, tenant_str, elapsed_limit
                        ))
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                job_row = job_row.push(
                    button(text("CANCEL").font(FONT_MONO_BOLD).size(10))
                        .style(theme::danger_button_style(p))
                        .padding([4, 9])
                        .on_press_maybe((can_mutate && slurm_enabled).then(|| {
                            Message::RequestMutation(PendingMutation::CancelSlurmJob {
                                job_id: job.correlation_id.clone(),
                                external_ref: job.external_ref.clone(),
                                reason: DEFAULT_SLURM_CANCEL_REASON.to_owned(),
                            })
                        })),
                );
                jobs_col = jobs_col.push(job_row);
            }
            panel = panel.push(container(jobs_col).padding([10, 16]).width(Length::Fill));
        } else if slurm_enabled {
            panel = panel
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text("No active or recent Slurm jobs.")
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    )
                    .padding([8, 16]),
                );
        }

        // Compact inline SUBMIT BATCH JOB form (RBAC-gated & disabled when !slurm.enabled)
        panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
        let form = &self.slurm_submit_form;
        let part_placeholder = slurm_opt
            .and_then(|s| s.default_partition.as_deref())
            .unwrap_or("partition");
        let submit_enabled = slurm_enabled && can_mutate;
        let submit_hint = if !slurm_enabled {
            Some("Slurm is unconfigured or disabled on coordinator — batch submission unavailable.")
        } else if !can_mutate {
            Some("Read-only role — operator (can_mutate_work) or admin required to submit jobs.")
        } else {
            None
        };

        let mut submit_col = column![
            row![
                text("SUBMIT BATCH JOB")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.foreground),
                horizontal_space(),
                text("POST /v1/slurm/submit")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            ]
            .align_y(Alignment::Center),
            row![
                text_input(part_placeholder, &form.partition)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmPartitionChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(104.0)),
                text_input("cpus", &form.cpus)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCpusChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(64.0)),
                text_input("mem_mb", &form.mem_mb)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmMemChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(86.0)),
                text_input("gpus", &form.gpus)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmGpusChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(62.0)),
                text_input("time_min", &form.time_min)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmTimeChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(78.0)),
                text_input("command (e.g. nix build .#check)", &form.command)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCommandChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fill),
                button(text("SUBMIT BATCH JOB").font(FONT_MONO_BOLD).size(10))
                    .style(theme::primary_button_style(p))
                    .padding([5, 11])
                    .on_press_maybe(submit_enabled.then_some(Message::SubmitSlurmJobForm)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        if let Some(hint) = submit_hint {
            submit_col = submit_col.push(
                text(hint)
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            );
        }

        panel = panel.push(
            container(submit_col)
                .padding([10, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
        );

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_workload_identity_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "WORKLOAD IDENTITY (OIDC / JWKS)",
                "/.WELL-KNOWN/OPENID-CONFIGURATION · /.WELL-KNOWN/JWKS.JSON",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if let Some(wi) = &self.snapshot.workload_identity {
            let kid_text = wi
                .active_kid
                .as_deref()
                .map_or_else(|| "none".to_owned(), |kid| abbreviate_id(kid, 16));
            let auth_badge = if client::has_bearer_token() {
                signal_badge(p, SignalTone::Success, "BEARER AUTH".to_owned())
            } else {
                signal_badge(p, SignalTone::Queued, "PEER AUTH".to_owned())
            };
            let body = column![
                row![
                    signal_badge(p, SignalTone::Info, format!("KID: {kid_text}")),
                    signal_badge(
                        p,
                        if wi.key_count > 0 {
                            SignalTone::Success
                        } else {
                            SignalTone::Warning
                        },
                        format!("JWKS KEYS: {}", wi.key_count),
                    ),
                    auth_badge,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!("ISSUER: {}  ·  JWKS: {}", wi.issuer, wi.jwks_uri))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            ]
            .spacing(6);
            panel = panel.push(container(body).padding([12, 16]).width(Length::Fill));
        } else {
            panel = panel.push(
                container(
                    text("Workload Identity OIDC/JWKS unavailable (older server or endpoint 404).")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(Length::Fill),
            );
        }

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_reconcile_plan_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "DRY-RUN RECONCILE & REMEDIATION PLAN",
                "GET /V1/RECONCILE/PLAN · POST /V1/REMEDIATE/{PLAN,APPLY}",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if let Some(plan) = &self.snapshot.reconcile_plan {
            let mode_badge = signal_badge(
                p,
                SignalTone::Info,
                if plan.dry_run {
                    "DRY_RUN".to_owned()
                } else {
                    "LIVE_PLAN".to_owned()
                },
            );
            let status_badge = if plan.halted {
                signal_badge(p, SignalTone::Danger, "HALTED".to_owned())
            } else {
                signal_badge(p, SignalTone::Success, "READY".to_owned())
            };

            let summary_row = row![
                mode_badge,
                status_badge,
                text(format!(
                    "DRIFT ACTIONS: {}  ·  FINALIZER ACTIONS: {}",
                    plan.drift_action_count, plan.finalizer_action_count
                ))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            let breakdown_row = text(format!(
                "HOSTS: IN_SYNC {} · DRIFTED {} · DEGRADED {}  |  ATTEMPTS: TERM {} · STUCK {}",
                plan.in_sync_count,
                plan.drifted_count,
                plan.degraded_count,
                plan.terminating_attempts,
                plan.stuck_attempts,
            ))
            .font(FONT_MONO)
            .size(11)
            .color(p.muted_foreground);

            let mut body = column![summary_row, breakdown_row].spacing(6);
            if let Some(reason) = &plan.halt_reason {
                body = body.push(
                    text(format!("HALT REASON: {reason}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.danger),
                );
            }
            panel = panel.push(container(body).padding([12, 16]).width(Length::Fill));
        } else {
            panel = panel.push(
                container(
                    text("Reconcile plan unavailable (endpoint 404 or disconnected).")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(Length::Fill),
            );
        }

        panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

        let mut remediation_info = row![
            text("REMEDIATION")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        if let Some(preview) = &self.remediation_preview {
            let tone = match preview.action.as_str() {
                "enqueue_repair_work" => SignalTone::Success,
                "escalate_operator" => SignalTone::Danger,
                "defer_cooldown" | "skip_active_duplicate" => SignalTone::Warning,
                _ => SignalTone::Queued,
            };
            remediation_info = remediation_info
                .push(signal_badge(p, tone, preview.action.to_uppercase()))
                .push(
                    text(format!(
                        "{}  ·  {}",
                        abbreviate_id(&preview.fingerprint, 12),
                        preview.reason
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.foreground)
                    .width(Length::Fill),
                );
        } else {
            remediation_info = remediation_info.push(
                text("Zero side-effects policy probe.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .width(Length::Fill),
            );
        }
        let remediation_error_summary = self.remediation_preview.as_ref().map_or_else(
            || "cockpit operator remediation trigger".to_owned(),
            |preview| preview.reason.clone(),
        );
        let remediation_row = row![
            remediation_info,
            button(text("PREVIEW").font(FONT_MONO_BOLD).size(10))
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press(Message::PreviewRemediation),
            button(text("APPLY REMEDIATION").font(FONT_MONO_BOLD).size(10))
                .style(theme::primary_button_style(p))
                .padding([5, 10])
                .on_press(Message::RequestMutation(
                    PendingMutation::ApplyRemediation {
                        repository: "onixresearch/kiln".to_owned(),
                        branch: "main".to_owned(),
                        revision: "HEAD".to_owned(),
                        candidate_id: "cockpit-live-remediate".to_owned(),
                        gate_name: "cargo-test".to_owned(),
                        error_summary: remediation_error_summary,
                    },
                )),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        panel = panel.push(
            container(remediation_row)
                .padding([10, 16])
                .width(Length::Fill),
        );

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_finalizers_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "LIFECYCLE FINALIZERS",
                "TERMINATING & STUCK CLEANUP OBLIGATIONS · POST /V1/FINALIZERS/{ID}/FORCE-CLEAR",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if self.snapshot.finalizers.is_empty() {
            panel = panel.push(
                container(
                    text("No active or stuck lifecycle finalizers.")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(Length::Fill),
            );
        } else {
            let reason_bar = container(
                row![
                    text("FORCE-CLEAR REASON")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground),
                    text_input(
                        "Single-line operator reason for force-clear…",
                        &self.finalizer_reason
                    )
                    .style(theme::input_style(p))
                    .on_input(Message::FinalizerReasonChanged)
                    .width(Length::Fill)
                    .padding([6, 10])
                    .size(11),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 16])
            .width(Length::Fill);
            panel = panel
                .push(reason_bar)
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

            for (idx, fin) in self.snapshot.finalizers.iter().enumerate() {
                if idx > 0 {
                    panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
                }
                let is_stuck = fin.phase.eq_ignore_ascii_case("finalizer_stuck");
                let is_terminal = fin.phase.eq_ignore_ascii_case("terminal");
                let tone = if is_stuck {
                    SignalTone::Danger
                } else if is_terminal {
                    SignalTone::Success
                } else {
                    SignalTone::Warning
                };

                let fin_header = row![
                    text(abbreviate_id(&fin.attempt, 20))
                        .font(FONT_MONO_BOLD)
                        .size(12)
                        .color(p.foreground),
                    signal_badge(p, tone, fin.phase.to_uppercase()),
                    text(format!("PENDING: {}", fin.pending_count))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                let mut row_col = column![fin_header].spacing(6);
                if fin.stuck_key.is_some() || fin.last_error.is_some() {
                    let detail = format!(
                        "{}{}",
                        fin.stuck_key
                            .as_deref()
                            .map_or_else(String::new, |k| format!("stuck_key={k}  ")),
                        fin.last_error.as_deref().unwrap_or(""),
                    );
                    row_col =
                        row_col.push(text(detail).font(FONT_MONO).size(11).color(if is_stuck {
                            p.danger
                        } else {
                            p.muted_foreground
                        }));
                }
                let clearable =
                    finalizer_clearable_keys(fin, &self.snapshot.finalizer_pending_keys);
                if !clearable.is_empty() {
                    let mut actions_row = row![].spacing(8).align_y(Alignment::Center);
                    for key in clearable {
                        let reason = self.finalizer_reason.clone();
                        actions_row = actions_row.push(
                            button(
                                text(format!("FORCE CLEAR {key}"))
                                    .font(FONT_MONO_BOLD)
                                    .size(10),
                            )
                            .style(theme::danger_button_style(p))
                            .padding([4, 9])
                            .on_press(Message::RequestMutation(
                                PendingMutation::ForceClearFinalizer {
                                    attempt_id: fin.attempt.clone(),
                                    key,
                                    reason,
                                },
                            )),
                        );
                    }
                    row_col = row_col.push(actions_row);
                }
                panel = panel.push(container(row_col).padding([10, 16]).width(Length::Fill));
            }
        }

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_claims(&self, p: KilnPalette) -> Element<'_, Message> {
        let now_ms = client::unix_now_ms();
        let active_sessions =
            active_claim_sessions(&self.snapshot.claims, &self.snapshot.claim_meta);
        let session_placeholder = active_sessions
            .first()
            .map(|(s, _)| s.as_str())
            .unwrap_or("session id");

        let mut session_bar = row![
            text("BATCH RENEW")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground),
            text_input(session_placeholder, &self.claim_renew_session_input)
                .style(theme::input_style(p))
                .on_input(Message::ClaimRenewSessionInputChanged)
                .padding([5, 8])
                .size(11)
                .width(Length::Fixed(180.0)),
            button(text("RENEW SESSION").font(FONT_MONO_BOLD).size(10))
                .style(theme::primary_button_style(p))
                .padding([5, 10])
                .on_press(Message::RequestRenewSession(None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        for (sess, sess_count) in active_sessions.iter().take(4) {
            session_bar = session_bar.push(
                button(
                    text(format!("{sess} ({sess_count})"))
                        .font(FONT_MONO)
                        .size(10),
                )
                .style(theme::secondary_button_style(p))
                .padding([4, 8])
                .on_press(Message::RequestRenewSession(Some(sess.clone()))),
            );
        }

        let mut rows = column![
            panel_header(
                p,
                "ACTIVE FLEET CLAIMS",
                "HARDENED BOUNDS · 30M MACHINE / 60M DEFAULT / 4H REPO",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(session_bar)
                .padding([8, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for c in &self.snapshot.claims {
            if !matches_filter(&self.filter, &c.scope)
                && !matches_filter(&self.filter, &c.holder)
                && !matches_filter(&self.filter, &c.purpose)
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let claim_meta = self.snapshot.claim_meta.get(&c.identity);
            let mut title_row = row![
                text(&c.scope)
                    .font(FONT_MONO_BOLD)
                    .size(13)
                    .color(p.foreground),
                signal_badge(p, SignalTone::Info, format!("#{}", c.fence)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if let Some(expires_ms) = claim_meta.and_then(|m| m.expires_ms) {
                let ttl = classify_claim_ttl_badge(expires_ms, now_ms);
                title_row = title_row.push(signal_badge(p, ttl.tone, ttl.label));
            }

            let claim_row = row![
                column![
                    title_row,
                    text(format!("{}  ·  {}", c.holder, c.purpose))
                        .size(12)
                        .color(p.muted_foreground),
                ]
                .spacing(4)
                .width(Length::Fill),
                button(
                    text(format!("+{CLAIM_RENEW_MINUTES}M RENEW"))
                        .font(FONT_MONO_BOLD)
                        .size(11),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press(Message::RequestMutation(PendingMutation::RenewClaim {
                    identity: c.identity.clone(),
                    fence: c.fence,
                    scope: c.scope.clone(),
                })),
                button(text("RELEASE").font(FONT_MONO_BOLD).size(11))
                    .style(theme::danger_button_style(p))
                    .padding([5, 10])
                    .on_press(Message::RequestMutation(PendingMutation::ReleaseClaim {
                        identity: c.identity.clone(),
                        fence: c.fence,
                        scope: c.scope.clone(),
                    })),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            rows = rows.push(container(claim_row).padding([10, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching active claims.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let claims_panel = container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        column![claims_panel, self.view_api_tokens_panel(p)]
            .spacing(12)
            .into()
    }

    fn view_api_tokens_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut rows = column![
            panel_header(
                p,
                "SCOPED API TOKENS",
                "GET /V1/TOKENS · REVOCABLE · SECRETS REDACTED",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for tok in &self.snapshot.tokens {
            let repo_matches = tok
                .allowed_repos
                .iter()
                .any(|repo| matches_filter(&self.filter, repo));
            if !matches_filter(&self.filter, &tok.token_id)
                && !matches_filter(&self.filter, &tok.label)
                && !matches_filter(&self.filter, &tok.owner)
                && !matches_filter(&self.filter, &tok.role)
                && !repo_matches
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let is_revoked = tok.revoked_at_ms.is_some();
            let (status_label, status_tone) = if is_revoked {
                ("REVOKED", SignalTone::Danger)
            } else {
                ("ACTIVE", SignalTone::Success)
            };
            let repos_summary = if tok.allowed_repos.is_empty() {
                "repos: none".to_owned()
            } else {
                format!("repos: {}", tok.allowed_repos.join(", "))
            };
            let label_prefix = if tok.label.is_empty() {
                String::new()
            } else {
                format!("{}  ·  ", tok.label)
            };

            let mut tok_row = row![
                column![
                    row![
                        text(abbreviate_id(&tok.token_id, 22))
                            .font(FONT_MONO_BOLD)
                            .size(13)
                            .color(p.foreground),
                        signal_badge(p, SignalTone::Info, tok.role.to_uppercase()),
                        signal_badge(p, status_tone, status_label.to_owned()),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(format!(
                        "{label_prefix}owner: {}  ·  {repos_summary}",
                        tok.owner
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if !is_revoked {
                tok_row = tok_row.push(
                    button(text("REVOKE").font(FONT_MONO_BOLD).size(11))
                        .style(theme::danger_button_style(p))
                        .padding([5, 10])
                        .on_press(Message::RequestMutation(PendingMutation::RevokeToken {
                            token_id: tok.token_id.clone(),
                        })),
                );
            }

            rows = rows.push(container(tok_row).padding([10, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching API tokens (or endpoint unavailable on server).")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_merge_train_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "MERGE QUEUE (MERGE TRAIN)",
                "GET /V1/MERGE-TRAIN/STATUS · FIFO BATCH & BISECT",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let Some(mt) = &self.snapshot.merge_train else {
            panel = panel.push(
                container(
                    text("Merge train unavailable (older server or endpoint 404).")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([8, 16])
                .width(Length::Fill),
            );
            return container(panel)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p))
                .into();
        };

        let repo_label = mt.repository.as_deref().unwrap_or("unassigned");
        let base_suffix = mt
            .target_base_sha
            .as_deref()
            .map(|sha| format!("  ·  base {}", abbreviate_id(sha, 8)))
            .unwrap_or_default();
        let status_badge = if mt.paused {
            signal_badge(p, SignalTone::Warning, "PAUSED".to_owned())
        } else {
            signal_badge(p, SignalTone::Success, "ACTIVE".to_owned())
        };

        let mut header_row = row![
            text(format!("{repo_label} -> {}{base_suffix}", mt.target_branch))
                .font(FONT_MONO_BOLD)
                .size(12)
                .color(p.foreground),
            status_badge,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if let Some(batch_id) = &mt.active_batch_id {
            let batch_prs = if mt.active_batch_prs.is_empty() {
                String::new()
            } else {
                let list = mt
                    .active_batch_prs
                    .iter()
                    .map(|pr| format!("#{pr}"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(" ({list})")
            };
            let (batch_tone, batch_prefix) = if mt.active_batch_is_bisect {
                (SignalTone::Warning, "BISECT BATCH")
            } else {
                (SignalTone::Info, "BATCH")
            };
            header_row = header_row.push(signal_badge(
                p,
                batch_tone,
                format!("{batch_prefix} {}{batch_prs}", abbreviate_id(batch_id, 12)),
            ));
        }

        if let Some(phase) = &mt.bisect_phase {
            header_row = header_row.push(signal_badge(
                p,
                SignalTone::Warning,
                format!("BISECT: {}", phase.to_uppercase()),
            ));
        }

        header_row = header_row.push(horizontal_space()).push(
            button(
                text(if mt.paused { "RESUME" } else { "PAUSE" })
                    .font(FONT_MONO_BOLD)
                    .size(11),
            )
            .style(theme::action_button_style(p, mt.paused))
            .padding([5, 11])
            .on_press(Message::RequestMutation(PendingMutation::MergeTrainPause {
                pause: !mt.paused,
            })),
        );

        let mut status_block = column![header_row].spacing(4);
        if mt.paused && (mt.paused_by.is_some() || mt.paused_reason.is_some()) {
            let by = mt.paused_by.as_deref().unwrap_or("operator");
            let reason_suffix = mt
                .paused_reason
                .as_deref()
                .map(|r| format!("  ·  {r}"))
                .unwrap_or_default();
            status_block = status_block.push(
                text(format!("PAUSED BY {by}{reason_suffix}"))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.warning),
            );
        }

        let ejected_total = mt
            .metrics
            .bisect_ejected_total
            .saturating_add(mt.metrics.logic_kickback_total);
        let metrics_strip = row![
            merge_train_metric_pill(p, "QUEUED", format!("{}", mt.queue.len()), p.foreground),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            merge_train_metric_pill(
                p,
                "LANDED",
                format!("{}", mt.metrics.landed_total),
                if mt.metrics.landed_total > 0 {
                    p.success
                } else {
                    p.foreground
                },
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            merge_train_metric_pill(
                p,
                "EJECTED",
                format!("{ejected_total}"),
                if ejected_total > 0 {
                    p.danger
                } else {
                    p.foreground
                },
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            merge_train_metric_pill(
                p,
                "AUTOFIX",
                format!("{}", mt.metrics.mechanical_autofix_total),
                if mt.metrics.mechanical_autofix_total > 0 {
                    p.info
                } else {
                    p.foreground
                },
            ),
        ]
        .height(Length::Fixed(42.0))
        .width(Length::Fill);

        panel = panel
            .push(
                container(status_block)
                    .padding([10, 16])
                    .width(Length::Fill),
            )
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
            .push(metrics_strip);

        let mut matched_count = 0usize;
        for entry in &mt.queue {
            if !merge_train_entry_matches_filter(entry, &self.filter) {
                continue;
            }
            panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            matched_count += 1;

            let tone = classify_merge_train_status_tone(&entry.status);
            let short_sha = if entry.head_sha.is_empty() {
                "n/a".to_owned()
            } else {
                entry.head_sha.chars().take(8).collect()
            };
            let mut meta_parts = vec![short_sha];
            if !entry.author.is_empty() {
                meta_parts.push(entry.author.clone());
            }
            if let Some(cid) = &entry.change_id {
                meta_parts.push(abbreviate_id(cid, 12));
            }
            let pr_row = row![
                text(format!("#{}", entry.position))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.muted_foreground)
                    .width(Length::Fixed(36.0)),
                text(format!("PR #{}", entry.pr_number))
                    .font(FONT_MONO_BOLD)
                    .size(12)
                    .color(p.foreground)
                    .width(Length::Fixed(76.0)),
                container(signal_badge(p, tone, entry.status.to_uppercase()))
                    .width(Length::Fixed(92.0)),
                text(meta_parts.join("  ·  "))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                button(text("DEQUEUE").font(FONT_MONO_BOLD).size(10))
                    .style(theme::danger_button_style(p))
                    .padding([4, 10])
                    .on_press(Message::RequestMutation(
                        PendingMutation::MergeTrainDequeue {
                            pr_number: entry.pr_number,
                        },
                    )),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            panel = panel.push(container(pr_row).padding([8, 16]).width(Length::Fill));
        }

        if matched_count == 0 {
            let empty_msg = if mt.queue.is_empty() {
                "Merge queue is empty."
            } else {
                "No matching queued PRs."
            };
            panel = panel
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text(empty_msg)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    )
                    .padding([8, 16])
                    .width(Length::Fill),
                );
        }

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_work(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let expected_rv = self.current_expected_rv();
        let counts = summarize_work_queue(
            &self.snapshot.work,
            &self.snapshot.work_meta,
            &self.snapshot.work_summary,
        );
        let top_repos = summarize_work_repos(&self.snapshot.work);
        let filtered_all = filter_and_sort_work_scoped(
            &self.snapshot.work,
            &self.snapshot.work_meta,
            self.work_status_filter,
            self.work_repo_filter.as_deref(),
            &self.filter,
            self.work_sort_mode,
            self.work_mine_only
                .then_some(self.snapshot.whoami.as_ref())
                .flatten(),
        );
        let total_matching = filtered_all.len();
        let display_limit = if self.work_show_all {
            total_matching
        } else {
            WORK_PAGE_SIZE
        };
        let visible_rows: Vec<_> = filtered_all.into_iter().take(display_limit).collect();

        // Action Bar row 1: Status filter pills + Sort toggle + Admit Work toggle.
        let status_pills = [
            (WorkStatusFilter::All, format!("ALL ({})", counts.total)),
            (
                WorkStatusFilter::FleetReady,
                format!("FLEET ({})", counts.fleet_ready),
            ),
            (
                WorkStatusFilter::Exhausted,
                format!("EXHAUSTED ({})", counts.exhausted),
            ),
            (
                WorkStatusFilter::Blocked,
                format!("BLOCKED ({})", counts.blocked),
            ),
            (
                WorkStatusFilter::Lattice,
                format!("LATTICE ({})", counts.lattice),
            ),
        ];
        let mut action_row = row![].spacing(6).align_y(Alignment::Center);
        for (filter_kind, label) in status_pills {
            let active = self.work_status_filter == filter_kind;
            action_row = action_row.push(
                button(text(label).font(FONT_MONO_BOLD).size(10))
                    .style(theme::action_button_style(p, active))
                    .padding([5, 9])
                    .on_press(Message::SetWorkStatusFilter(filter_kind)),
            );
        }
        if counts.truncated {
            action_row =
                action_row.push(signal_badge(p, SignalTone::Warning, "TRUNCATED".to_owned()));
        }
        action_row = action_row
            .push(horizontal_space())
            .push(
                button(text("MANAGE PROJECTS").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 10])
                    .on_press(Message::SelectTab(CockpitTab::Cairn)),
            )
            .push(
                button(
                    text(self.work_sort_mode.label())
                        .font(FONT_MONO_BOLD)
                        .size(10),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press(Message::CycleWorkSortMode),
            )
            .push(
                button(
                    text(if self.work_show_admit_form {
                        "CLOSE ADMIT"
                    } else {
                        "+ ADMIT WORK"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10),
                )
                .style(theme::action_button_style(p, !self.work_show_admit_form))
                .padding([5, 11])
                .on_press_maybe(
                    perms
                        .can_mutate_work
                        .then_some(Message::ToggleWorkAdmitForm),
                ),
            );

        // Action Bar row 2: Repo quick-filter chips (ALL REPOS + top 6).
        let mut repo_chips = row![
            button(
                text(format!("ALL REPOS ({})", self.snapshot.work.len()))
                    .font(FONT_MONO_BOLD)
                    .size(10),
            )
            .style(theme::action_button_style(
                p,
                self.work_repo_filter.is_none()
            ))
            .padding([4, 8])
            .on_press(Message::ToggleWorkRepoFilter(None)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (repo, count) in top_repos.into_iter().take(MAX_TOP_WORK_REPOS) {
            let active = self.work_repo_filter.as_deref() == Some(repo.as_str());
            let short_repo = repo.rsplit('/').next().unwrap_or(&repo);
            repo_chips = repo_chips.push(
                button(
                    text(format!("{short_repo} ({count})"))
                        .font(FONT_MONO)
                        .size(10),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::ToggleWorkRepoFilter(Some(repo))),
            );
        }

        let header_subtitle = if total_matching > visible_rows.len() {
            format!(
                "SHOWING {} OF {total_matching} MATCHING ({} TOTAL)",
                visible_rows.len(),
                counts.total
            )
        } else {
            format!("{total_matching} MATCHING · PRIORITY · STATE · ACTIONS")
        };

        let mut rows = column![
            panel_header(p, "QUEUED WORK ITEMS", header_subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![action_row, repo_chips].spacing(8))
                .padding([9, 16])
                .width(Length::Fill),
        ];

        if let Some(fairness) = &self.snapshot.fairness {
            let strip = summarize_fairness_strip(fairness);
            let mut fair_row = row![
                text("FAIR-SHARE")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
                signal_badge(p, SignalTone::Info, strip.total_label),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            if strip.tenant_pills.is_empty() {
                fair_row = fair_row.push(
                    text("No active tenant allocations")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                );
            } else {
                for pill in strip.tenant_pills.into_iter().take(6) {
                    let label = match pill.gpu_label {
                        Some(gpu) => format!(
                            "{} {} · {}% · {gpu} · Q{}",
                            pill.tenant, pill.slots_label, pill.share_pct, pill.queued
                        ),
                        None => format!(
                            "{} {} · {}% · Q{}",
                            pill.tenant, pill.slots_label, pill.share_pct, pill.queued
                        ),
                    };
                    fair_row = fair_row.push(signal_badge(p, pill.tone, label));
                }
            }

            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(fair_row)
                        .padding([7, 16])
                        .width(Length::Fill)
                        .style(theme::table_head_style(p)),
                );
        }

        if self.work_show_admit_form {
            let form = &self.work_admit_form;
            let admit_form_panel = container(
                column![
                    row![
                        text("ADMIT OPERATOR WORK ITEM")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text("POST /v1/work/admit")
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text_input("owner/repo", &form.repository)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitRepoChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(2)),
                        text_input("Work title", &form.title)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitTitleChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(3)),
                        text_input("Priority (1..255)", &form.priority)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitPriorityChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::Fixed(84.0)),
                        text_input("Budget (1..10)", &form.budget_attempts)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitBudgetChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::Fixed(80.0)),
                        button(
                            text(if form.interactive { "FLEET" } else { "LATTICE" })
                                .font(FONT_MONO_BOLD)
                                .size(10),
                        )
                        .style(theme::action_button_style(p, form.interactive))
                        .padding([6, 10])
                        .on_press(Message::ToggleWorkAdmitInteractive),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        text_input(
                            "Requested outcome / prompt for agent…",
                            &form.requested_outcome
                        )
                        .style(theme::input_style(p))
                        .on_input(Message::WorkAdmitOutcomeChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(3)),
                        text_input(
                            "Permitted paths (comma-separated, optional)",
                            &form.permitted_paths
                        )
                        .style(theme::input_style(p))
                        .on_input(Message::WorkAdmitPathsChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(2)),
                        button(text("ADMIT").font(FONT_MONO_BOLD).size(11))
                            .style(theme::primary_button_style(p))
                            .padding([6, 14])
                            .on_press_maybe(
                                perms.can_mutate_work.then_some(Message::SubmitWorkAdmit),
                            ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(8),
            )
            .padding([10, 16])
            .width(Length::Fill)
            .style(theme::table_head_style(p));
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(admit_form_panel);
        }

        rows = rows
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
            .push(
                container(
                    row![
                        text("PRIO")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(48.0)),
                        text("STATE")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(58.0)),
                        text("REPOSITORY")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::FillPortion(2)),
                        text("TITLE & DISPATCH")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::FillPortion(4)),
                        text("ACTIONS")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(276.0)),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([6, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            )
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

        for (idx, w) in visible_rows.iter().enumerate() {
            if idx > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            let item_key = work_meta_key(&w.repository, &w.title);
            let meta = self.snapshot.work_meta.get(&item_key);
            let work_id = meta
                .map(|m| {
                    if m.work_id.is_empty() {
                        m.identity.clone()
                    } else {
                        m.work_id.clone()
                    }
                })
                .unwrap_or_default();
            let has_id = !work_id.is_empty();
            let is_inspected = self.work_inspected_key.as_deref() == Some(item_key.as_str());

            let (status, tone) = classify_work_badge(w, meta);
            let mut title_col = column![
                text(abbreviate_id(&w.title, 120))
                    .font(FONT_SANS_SEMI)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
            .spacing(2)
            .width(Length::FillPortion(4));
            if let Some(secondary) = format_work_secondary_meta(w, meta) {
                title_col = title_col.push(
                    text(secondary)
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                );
            }

            let mut quick_actions = row![
                button(
                    text(if is_inspected { "CLOSE" } else { "INSPECT" })
                        .font(FONT_MONO_BOLD)
                        .size(10),
                )
                .style(theme::action_button_style(p, is_inspected))
                .padding([4, 8])
                .on_press(Message::ToggleInspectWork(item_key.clone())),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .width(Length::Fixed(276.0));

            if has_id {
                if status == "LAT" {
                    quick_actions = quick_actions.push(
                        button(text("→ FLEET").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 8])
                            .on_press_maybe(perms.can_mutate_work.then(|| {
                                Message::RequestMutation(PendingMutation::PromoteWorkFleet {
                                    work_id: work_id.clone(),
                                    title: w.title.clone(),
                                    interactive: true,
                                })
                            })),
                    );
                } else if status == "EXH" {
                    quick_actions = quick_actions.push(
                        button(text("+2 RETRY").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 8])
                            .on_press_maybe(perms.can_mutate_work.then(|| {
                                Message::RequestMutation(PendingMutation::ResetWorkBudget {
                                    work_id: work_id.clone(),
                                    title: w.title.clone(),
                                    add_attempts: 2,
                                })
                            })),
                    );
                }
                if w.priority < 90 {
                    quick_actions = quick_actions.push(
                        button(text("BOOST").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 8])
                            .on_press_maybe(perms.can_mutate_work.then(|| {
                                Message::RequestMutation(PendingMutation::ReprioritizeWork {
                                    work_id: work_id.clone(),
                                    title: w.title.clone(),
                                    priority: 90,
                                    expected_rv,
                                })
                            })),
                    );
                }
                quick_actions = quick_actions.push(
                    button(text("CANCEL").font(FONT_MONO_BOLD).size(10))
                        .style(theme::danger_button_style(p))
                        .padding([4, 8])
                        .on_press_maybe(perms.can_mutate_work.then(|| {
                            Message::RequestMutation(PendingMutation::CancelWork {
                                work_id: work_id.clone(),
                                title: w.title.clone(),
                                reason: DEFAULT_WORK_CANCEL_REASON.to_owned(),
                            })
                        })),
                );
            }

            let item_row = row![
                text(format!("P{:<3}", w.priority))
                    .font(FONT_MONO_BOLD)
                    .size(12)
                    .color(p.foreground)
                    .width(Length::Fixed(48.0)),
                container(signal_badge(p, tone, status.to_owned())).width(Length::Fixed(58.0)),
                text(abbreviate_id(&w.repository, 48))
                    .font(FONT_MONO)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::FillPortion(2)),
                title_col,
                quick_actions,
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            rows = rows.push(container(item_row).padding([9, 16]).width(Length::Fill));

            if is_inspected {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
                rows = rows.push(self.view_work_inspector_drawer(p, w, meta, &work_id));
            }
        }

        if visible_rows.is_empty() {
            rows = rows.push(
                container(
                    text("No matching queued work.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        if total_matching > WORK_PAGE_SIZE {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        row![
                            text(format!(
                                "Showing {} of {} matching items",
                                visible_rows.len(),
                                total_matching
                            ))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                            horizontal_space(),
                            button(
                                text(if self.work_show_all {
                                    format!("SHOW TOP {WORK_PAGE_SIZE}")
                                } else {
                                    format!("SHOW ALL ({total_matching})")
                                })
                                .font(FONT_MONO_BOLD)
                                .size(10),
                            )
                            .style(theme::secondary_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::ToggleWorkShowAll),
                        ]
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    )
                    .padding([8, 16])
                    .width(Length::Fill)
                    .style(theme::table_head_style(p)),
                );
        }

        let work_panel = container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        column![
            self.view_merge_train_panel(p),
            self.view_pr_approvals_panel(p),
            work_panel,
        ]
        .spacing(12)
        .into()
    }

    fn view_work_inspector_drawer<'a>(
        &self,
        p: KilnPalette,
        w: &'a crate::core::WorkRow,
        meta: Option<&'a crate::core::WorkItemMeta>,
        work_id: &str,
    ) -> Element<'a, Message> {
        let rev_label = meta
            .and_then(|m| m.revision)
            .map_or_else(|| "n/a".to_owned(), |r| r.to_string());
        let attempts_label = match meta {
            Some(m) => match m.budget_attempts {
                Some(budget) => format!("{}/{budget}", m.attempt_count),
                None => format!("{}", m.attempt_count),
            },
            None => "0".to_owned(),
        };
        let target_label = meta
            .map(|m| m.dispatch_target.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(if w.blocked {
                "blocked"
            } else if w.interactive {
                "fleet"
            } else {
                "lattice"
            });
        let deferral_label = meta
            .and_then(|m| m.deferral_reason.as_deref())
            .unwrap_or("none");
        let paths_label = meta
            .map(|m| &m.permitted_paths)
            .filter(|paths| !paths.is_empty())
            .map_or_else(
                || "unrestricted / none".to_owned(),
                |paths| paths.join(", "),
            );
        let sources_label = meta
            .map(|m| &m.sources)
            .filter(|srcs| !srcs.is_empty())
            .map_or_else(|| "n/a".to_owned(), |srcs| srcs.join("  ·  "));
        let outcome_label = meta
            .and_then(|m| m.requested_outcome.as_deref())
            .unwrap_or("(no requested_outcome in /v1/work summary)");

        let mut drawer = column![
            row![
                text(format!(
                    "WORK ID: {}",
                    if work_id.is_empty() {
                        "(unavailable)"
                    } else {
                        work_id
                    }
                ))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground),
                horizontal_space(),
                text(format!(
                    "REV: {rev_label}  ·  ATTEMPTS: {attempts_label}  ·  TARGET: {target_label}"
                ))
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            ]
            .align_y(Alignment::Center),
            text(format!("DEFERRAL: {deferral_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
            text(format!("PERMITTED PATHS: {paths_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
            text(format!("SOURCES: {sources_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
            text(format!("OUTCOME: {outcome_label}"))
                .font(FONT_SANS)
                .size(12)
                .color(p.foreground)
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(4);

        if !work_id.is_empty() {
            let perms = self.caller_permissions();
            let expected_rv = self.current_expected_rv();
            let p_minus_10 = w.priority.saturating_sub(10).max(1);
            let p_plus_10 = w.priority.saturating_add(10).min(MAX_WORK_PRIORITY);
            let next_interactive = !w.interactive;
            let controls = row![
                button(text("P-10").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: p_minus_10,
                            expected_rv,
                        })
                    })),
                button(text("P+10").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: p_plus_10,
                            expected_rv,
                        })
                    })),
                button(text("BOOST P90").font(FONT_MONO_BOLD).size(10))
                    .style(theme::primary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: 90,
                            expected_rv,
                        })
                    })),
                button(text("+2 RETRY").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ResetWorkBudget {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            add_attempts: 2,
                        })
                    })),
                button(
                    text(if next_interactive {
                        "→ FLEET"
                    } else {
                        "→ LATTICE"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 9])
                .on_press_maybe(perms.can_mutate_work.then(|| {
                    Message::RequestMutation(PendingMutation::PromoteWorkFleet {
                        work_id: work_id.to_owned(),
                        title: w.title.clone(),
                        interactive: next_interactive,
                    })
                })),
                horizontal_space(),
                button(text("CANCEL WORK").font(FONT_MONO_BOLD).size(10))
                    .style(theme::danger_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::CancelWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            reason: DEFAULT_WORK_CANCEL_REASON.to_owned(),
                        })
                    })),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            drawer = drawer.push(Space::with_height(4)).push(controls);
        }

        container(drawer)
            .padding([10, 22])
            .width(Length::Fill)
            .style(theme::table_head_style(p))
            .into()
    }

    fn view_pr_approvals_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        if self.snapshot.approvals.is_empty() {
            return container(panel_header(
                p,
                "PR CONTRIBUTOR APPROVALS QUEUE",
                "0 PENDING · CANDIDATE-BOUND",
            ))
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into();
        }

        let mut rows = column![
            panel_header(
                p,
                "PR CONTRIBUTOR APPROVALS QUEUE",
                "CANDIDATE-BOUND · APPROVE / REJECT",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for appr in &self.snapshot.approvals {
            if !matches_filter(&self.filter, &appr.approval_id)
                && !matches_filter(&self.filter, &appr.repository)
                && !matches_filter(&self.filter, &appr.candidate_id)
                && !matches_filter(&self.filter, &appr.revision)
                && !matches_filter(&self.filter, &appr.author)
                && !matches_filter(&self.filter, &appr.status)
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let is_pending = appr.status.eq_ignore_ascii_case("pending");
            let status_tone = if is_pending {
                SignalTone::Warning
            } else if appr.status.eq_ignore_ascii_case("approved") {
                SignalTone::Success
            } else if appr.status.eq_ignore_ascii_case("rejected") {
                SignalTone::Danger
            } else {
                SignalTone::Queued
            };

            let rev_short: String = appr.revision.chars().take(12).collect();
            let cand_short = abbreviate_id(&appr.candidate_id, 14);
            let mut detail = format!(
                "author: {}  ·  candidate: {}  ·  rev: {}",
                if appr.author.is_empty() {
                    "unknown"
                } else {
                    appr.author.as_str()
                },
                cand_short,
                if rev_short.is_empty() {
                    "n/a"
                } else {
                    rev_short.as_str()
                },
            );
            if let Some(decided_by) = &appr.decided_by {
                detail.push_str(&format!("  ·  by: {decided_by}"));
            }
            if let Some(reason) = &appr.reason {
                detail.push_str(&format!("  ·  {reason}"));
            }

            let mut appr_row = row![
                column![
                    row![
                        text(format!("{}#{}", appr.repository, appr.pull_request_number))
                            .font(FONT_MONO_BOLD)
                            .size(13)
                            .color(p.foreground),
                        signal_badge(p, status_tone, appr.status.to_uppercase()),
                        text(abbreviate_id(&appr.approval_id, 14))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(detail)
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if is_pending {
                appr_row = appr_row
                    .push(
                        button(text("APPROVE").font(FONT_MONO_BOLD).size(11))
                            .style(theme::primary_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::RequestMutation(
                                PendingMutation::DecidePrApproval {
                                    approval_id: appr.approval_id.clone(),
                                    expected_candidate_id: appr.candidate_id.clone(),
                                    approve: true,
                                    reason: Some("approved via kiln-cockpit-gui".to_owned()),
                                },
                            )),
                    )
                    .push(
                        button(text("REJECT").font(FONT_MONO_BOLD).size(11))
                            .style(theme::danger_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::RequestMutation(
                                PendingMutation::DecidePrApproval {
                                    approval_id: appr.approval_id.clone(),
                                    expected_candidate_id: appr.candidate_id.clone(),
                                    approve: false,
                                    reason: Some("rejected via kiln-cockpit-gui".to_owned()),
                                },
                            )),
                    );
            }

            rows = rows.push(container(appr_row).padding([10, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching PR contributor approvals.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_panes(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let nudge_bar = container(
            row![
                text("NUDGE PROMPT")
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.muted_foreground),
                text_input(
                    "Operator message delivered to selected attempt…",
                    &self.nudge_text
                )
                .style(theme::input_style(p))
                .on_input(Message::NudgeChanged)
                .width(Length::Fill)
                .padding([7, 10])
                .size(12),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(theme::framed_panel_style(p));

        let model = build_panes_view_model(
            &self.snapshot.attempts,
            &self.snapshot.panes,
            &self.snapshot.pane_meta,
            &self.filter,
        );

        let mut blocked_count = 0usize;
        let mut working_count = 0usize;
        let mut done_count = 0usize;
        let mut visible_pane_count = 0usize;
        for group in &model.groups {
            for item in &group.items {
                visible_pane_count += 1;
                let (label, _) = classify_herdr_pane_badge(
                    item.meta.and_then(|m| m.agent_status.as_deref()),
                    item.meta.is_none_or(|m| m.seen),
                );
                match label {
                    "● BLOCKED" => blocked_count += 1,
                    "● WORKING" => working_count += 1,
                    "● DONE" => done_count += 1,
                    _ => {}
                }
            }
        }
        let header_right = if visible_pane_count == 0 && model.unlinked_attempts.is_empty() {
            "STEERING & CAPTURE".to_owned()
        } else {
            format!(
                "{blocked_count} BLK · {working_count} WRK · {done_count} DONE · {visible_pane_count} PANES"
            )
        };

        let mut list_rows = column![
            panel_header(p, "LIVE ATTEMPTS & HERDR PANES", header_right),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut section_count = 0usize;

        for group in &model.groups {
            if section_count > 0 {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            section_count += 1;

            let mut group_path_parts = vec![group.machine.clone()];
            if !group.workspace_id.is_empty() {
                group_path_parts.push(group.workspace_id.clone());
            }
            if !group.tab_id.is_empty() {
                group_path_parts.push(group.tab_id.clone());
            }
            let group_heading = group_path_parts.join("  /  ");
            let group_count_label = if group.items.len() == 1 {
                "1 PANE".to_owned()
            } else {
                format!("{} PANES", group.items.len())
            };

            list_rows = list_rows.push(
                container(
                    row![
                        text(group_heading)
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text(group_count_label)
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([6, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            );

            for item in &group.items {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

                let pane = item.pane;
                let meta = item.meta;
                let (badge_label, badge_tone) = classify_herdr_pane_badge(
                    meta.and_then(|m| m.agent_status.as_deref()),
                    meta.is_none_or(|m| m.seen),
                );
                let is_viewing = self
                    .rio_session
                    .as_ref()
                    .is_some_and(|s| s.machine == pane.machine && s.pane_id == pane.pane_id);
                let is_capturing = self
                    .capture_in_flight
                    .as_ref()
                    .is_some_and(|(m, pid)| m == &pane.machine && pid == &pane.pane_id);

                let primary_label = item
                    .attempt
                    .map(|a| a.agent_name.clone())
                    .or_else(|| meta.and_then(|m| m.name.clone()))
                    .or_else(|| meta.and_then(|m| m.pane_label.clone()))
                    .unwrap_or_else(|| pane.pane_id.clone());

                let mut title_row = row![
                    signal_badge(p, badge_tone, badge_label.to_owned()),
                    text(primary_label.clone())
                        .font(FONT_MONO_BOLD)
                        .size(13)
                        .color(p.foreground),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                if primary_label != pane.pane_id {
                    title_row = title_row.push(
                        text(&pane.pane_id)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    );
                }

                if let Some(a) = item.attempt {
                    title_row = title_row
                        .push(signal_badge(
                            p,
                            classify_attempt_phase_tone(&a.phase),
                            a.phase.to_uppercase(),
                        ))
                        .push(
                            text(format!("{}  #{}", a.kind, a.fence))
                                .font(FONT_MONO)
                                .size(11)
                                .color(p.muted_foreground),
                        );
                }

                if let Some(m) = meta {
                    if m.focused {
                        title_row =
                            title_row.push(signal_badge(p, SignalTone::Info, "FOCUSED".to_owned()));
                    }
                    if let Some(scroll) = &m.scroll
                        && scroll.offset_from_bottom > 0
                    {
                        title_row = title_row.push(signal_badge(
                            p,
                            SignalTone::Queued,
                            format!("↑{}", scroll.offset_from_bottom),
                        ));
                    }
                }

                let other_viewers = viewers_for_pane(
                    &self.snapshot.presence,
                    &pane.machine,
                    &pane.pane_id,
                    self.snapshot.whoami.as_ref(),
                );
                if let Some(viewing_label) = format_viewing_indicator(&other_viewers) {
                    title_row =
                        title_row.push(text(viewing_label).font(FONT_MONO).size(10).color(p.info));
                }

                let subtitle = format_herdr_pane_subtitle(meta, &pane.command, &pane.title);
                let mut left_col = column![title_row].spacing(4).width(Length::Fill);
                if let Some(a) = item.attempt {
                    left_col = left_col.push(
                        text(format!("{}  ·  {subtitle}", a.repository))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    );
                } else {
                    left_col = left_col.push(
                        text(subtitle)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    );
                }

                let mut action_row = row![left_col].spacing(8).align_y(Alignment::Center);

                if let Some(a) = item.attempt {
                    let nudge = self.nudge_text.clone();
                    action_row = action_row
                        .push(
                            button(text("PROMPT").font(FONT_MONO_BOLD).size(11))
                                .style(theme::primary_button_style(p))
                                .padding([5, 10])
                                .on_press_maybe(perms.can_control_panes.then(|| {
                                    Message::RequestMutation(PendingMutation::PromptAttempt {
                                        attempt_id: a.attempt_id.clone(),
                                        agent_name: a.agent_name.clone(),
                                        message: nudge,
                                    })
                                })),
                        )
                        .push(
                            button(text("INTERRUPT").font(FONT_MONO_BOLD).size(11))
                                .style(theme::danger_button_style(p))
                                .padding([5, 10])
                                .on_press_maybe(perms.can_control_panes.then(|| {
                                    Message::RequestMutation(PendingMutation::InterruptAttempt {
                                        attempt_id: a.attempt_id.clone(),
                                        agent_name: a.agent_name.clone(),
                                    })
                                })),
                        );
                }

                let capture_label = if is_capturing {
                    "OPENING…"
                } else if is_viewing {
                    "VIEWING"
                } else {
                    "OPEN RIO"
                };
                let capture_highlighted = is_viewing || is_capturing;

                action_row = action_row.push(
                    button(text(capture_label).font(FONT_MONO_BOLD).size(11))
                        .style(theme::action_button_style(p, capture_highlighted))
                        .padding([5, 10])
                        .on_press(Message::OpenRioPane(
                            pane.machine.clone(),
                            pane.pane_id.clone(),
                        )),
                );

                list_rows =
                    list_rows.push(container(action_row).padding([10, 16]).width(Length::Fill));
            }
        }

        if !model.unlinked_attempts.is_empty() {
            if section_count > 0 {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            section_count += 1;

            list_rows = list_rows.push(
                container(
                    row![
                        text("UNLINKED ACTIVE ATTEMPTS")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text(format!("{} ATTEMPTS", model.unlinked_attempts.len()))
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([6, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            );

            for a in &model.unlinked_attempts {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
                let nudge = self.nudge_text.clone();
                let attempt_row = row![
                    column![
                        row![
                            text(&a.agent_name)
                                .font(FONT_MONO_BOLD)
                                .size(13)
                                .color(p.foreground),
                            signal_badge(
                                p,
                                classify_attempt_phase_tone(&a.phase),
                                a.phase.to_uppercase(),
                            ),
                            text(format!("{}@{}  #{}", a.kind, a.machine, a.fence))
                                .font(FONT_MONO)
                                .size(11)
                                .color(p.muted_foreground),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(&a.repository)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    button(text("PROMPT").font(FONT_MONO_BOLD).size(11))
                        .style(theme::primary_button_style(p))
                        .padding([5, 10])
                        .on_press_maybe(perms.can_control_panes.then(|| {
                            Message::RequestMutation(PendingMutation::PromptAttempt {
                                attempt_id: a.attempt_id.clone(),
                                agent_name: a.agent_name.clone(),
                                message: nudge,
                            })
                        })),
                    button(text("INTERRUPT").font(FONT_MONO_BOLD).size(11))
                        .style(theme::danger_button_style(p))
                        .padding([5, 10])
                        .on_press_maybe(perms.can_control_panes.then(|| {
                            Message::RequestMutation(PendingMutation::InterruptAttempt {
                                attempt_id: a.attempt_id.clone(),
                                agent_name: a.agent_name.clone(),
                            })
                        })),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                list_rows =
                    list_rows.push(container(attempt_row).padding([10, 16]).width(Length::Fill));
            }
        }

        if section_count == 0 {
            list_rows = list_rows.push(
                container(
                    text("No active attempts or matching Herdr panes.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let mut col = column![
            nudge_bar,
            container(list_rows)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p)),
        ]
        .spacing(12);

        if let Some(session) = &self.rio_session {
            let transport_tone = match session.transport {
                HcTransportKind::LivePty => SignalTone::Success,
                HcTransportKind::CoordinatorStream => SignalTone::Info,
                HcTransportKind::HttpSnapshot => SignalTone::Queued,
            };
            let ctrl_ui = derive_pane_control_ui_at(
                self.pane_control.as_ref(),
                self.snapshot.whoami.as_ref(),
                Some(client::unix_now_ms()),
            );
            let mut header_row = row![
                text(format!(
                    "RIO · {}:{}  {}×{}",
                    session.machine, session.pane_id, session.grid.columns, session.grid.rows
                ))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(EDITOR_FG),
                signal_badge(
                    p,
                    transport_tone,
                    session.transport.badge_label().to_owned(),
                ),
                signal_badge(p, ctrl_ui.tone, ctrl_ui.pill_label),
                button(
                    text(if self.rio_interactive {
                        "INTERACTIVE"
                    } else {
                        "OBSERVE"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10),
                )
                .style(theme::action_button_style(p, self.rio_interactive))
                .padding([3, 8])
                .on_press_maybe(perms.can_control_panes.then_some(Message::ToggleRioMode)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if ctrl_ui.show_acquire {
                header_row = header_row.push(
                    button(text("ACQUIRE CTRL").font(FONT_MONO_BOLD).size(10))
                        .style(theme::primary_button_style(p))
                        .padding([3, 8])
                        .on_press(Message::AcquirePaneControl(false)),
                );
            }
            if ctrl_ui.show_release {
                header_row = header_row.push(
                    button(text("RELEASE CTRL").font(FONT_MONO_BOLD).size(10))
                        .style(theme::sidebar_control_button_style())
                        .padding([3, 8])
                        .on_press(Message::ReleasePaneControl(false)),
                );
            }
            if ctrl_ui.show_takeover {
                header_row = header_row.push(
                    button(text("TAKE CTRL").font(FONT_MONO_BOLD).size(10))
                        .style(theme::danger_button_style(p))
                        .padding([3, 8])
                        .on_press(Message::AcquirePaneControl(true)),
                );
            }

            if session.osc_summary.is_some() {
                header_row =
                    header_row.push(signal_badge(p, SignalTone::Info, "OSC 7501".to_owned()));
            }
            if session.http_truncated {
                header_row =
                    header_row.push(signal_badge(p, SignalTone::Warning, "TRUNCATED".to_owned()));
            }
            if let Some(fmt) = &session.http_format
                && session.transport == HcTransportKind::HttpSnapshot
            {
                header_row = header_row.push(
                    text(fmt.to_uppercase())
                        .font(FONT_MONO)
                        .size(10)
                        .color(EDITOR_MUTED),
                );
            }

            if self.rio_interactive && self.rio_focused {
                header_row =
                    header_row.push(signal_badge(p, SignalTone::Success, "FOCUSED".to_owned()));
            }

            header_row = header_row.push(horizontal_space());

            if session.transport == HcTransportKind::HttpSnapshot {
                header_row = header_row
                    .push(signal_badge(
                        p,
                        if self.pane_capture_live {
                            SignalTone::Success
                        } else {
                            SignalTone::Queued
                        },
                        if self.pane_capture_live {
                            "POLL 3S".to_owned()
                        } else {
                            "PAUSED".to_owned()
                        },
                    ))
                    .push(
                        button(
                            text(if self.pane_capture_live {
                                "PAUSE"
                            } else {
                                "RESUME"
                            })
                            .font(FONT_MONO_BOLD)
                            .size(10),
                        )
                        .style(theme::sidebar_control_button_style())
                        .padding([3, 8])
                        .on_press(Message::TogglePaneCaptureLive),
                    );
            }

            header_row = header_row
                .push(
                    button(text("CTRL+C").font(FONT_MONO_BOLD).size(10))
                        .style(theme::sidebar_control_button_style())
                        .padding([3, 8])
                        .on_press_maybe(perms.can_control_panes.then_some(Message::RioSendCtrlC)),
                )
                .push(
                    button(text("ESC").font(FONT_MONO_BOLD).size(10))
                        .style(theme::sidebar_control_button_style())
                        .padding([3, 8])
                        .on_press_maybe(perms.can_control_panes.then_some(Message::RioSendEsc)),
                )
                .push(
                    button(text("INTERRUPT").font(FONT_MONO_BOLD).size(10))
                        .style(theme::danger_button_style(p))
                        .padding([3, 8])
                        .on_press_maybe(
                            perms.can_control_panes.then_some(Message::RioInterruptPane),
                        ),
                )
                .push(
                    button(text("DETACH").font(FONT_MONO_BOLD).size(10))
                        .style(theme::sidebar_control_button_style())
                        .padding([3, 8])
                        .on_press(Message::DetachRio),
                );

            let mut preview = column![
                header_row,
                horizontal_rule(1).style(theme::sidebar_rule_style()),
            ]
            .spacing(8);

            if let Some(osc) = &session.osc_summary {
                preview = preview.push(text(osc).font(FONT_MONO_BOLD).size(11).color(BRAND_RED));
            }
            if let Some(err) = &session.last_error {
                preview = preview.push(text(err).font(FONT_MONO).size(10).color(EDITOR_MUTED));
            }

            let rio_canvas = canvas(RioTerminalCanvas {
                grid: &session.grid,
                interactive: self.rio_interactive,
                focused: self.rio_focused,
                font_normal: FONT_MONO,
                font_bold: FONT_MONO_BOLD,
                font_italic: FONT_MONO_ITALIC,
                font_bold_italic: FONT_MONO_BOLD_ITALIC,
                on_action: Message::RioAction,
            })
            .width(Length::Fill)
            .height(Length::Fixed(RIO_VIEWPORT_HEIGHT));

            let quick_send_bar = row![
                text_input("Send text to terminal…", &self.rio_quick_send)
                    .style(theme::input_style(p))
                    .on_input(Message::RioQuickSendChanged)
                    .on_submit(Message::RioQuickSendSubmit)
                    .padding([6, 10])
                    .size(12)
                    .width(Length::Fill),
                button(text("SEND").font(FONT_MONO_BOLD).size(11))
                    .style(theme::primary_button_style(p))
                    .padding([6, 12])
                    .on_press_maybe(
                        perms
                            .can_control_panes
                            .then_some(Message::RioQuickSendSubmit),
                    ),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            preview = preview.push(rio_canvas).push(quick_send_bar);

            col = col.push(
                container(preview)
                    .padding(14)
                    .width(Length::Fill)
                    .style(theme::terminal_panel_style()),
            );
        }

        col.into()
    }

    fn view_cairn(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut col = column![
            self.view_cairn_projects_panel(p),
            self.view_cairn_lifecycle_panel(p),
        ]
        .spacing(12);

        if let Some((repo, change_id, _)) = &self.cairn_inspected {
            col = col.push(self.view_cairn_inspector(p, repo, change_id));
        }

        col.into()
    }

    fn view_cairn_projects_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let expected_rv = self.current_expected_rv();
        let total_projects = self.snapshot.projects.len();
        let dispatchable_count = self
            .snapshot
            .projects
            .iter()
            .filter(|proj| proj.mode.eq_ignore_ascii_case("dispatchable"))
            .count();
        let observed_count = total_projects.saturating_sub(dispatchable_count);
        let filtered_projects: Vec<_> = self
            .snapshot
            .projects
            .iter()
            .filter(|proj| project_matches_filter(proj, &self.filter))
            .collect();

        let subtitle = format!(
            "{total_projects} ENROLLED · {dispatchable_count} DISPATCHABLE · {observed_count} OBSERVED"
        );
        let mut rows = column![
            panel_header(p, "DYNAMIC PROJECTS", subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(
                row![
                    text(format!(
                        "SHOWING {} OF {total_projects} PROJECTS",
                        filtered_projects.len()
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                    horizontal_space(),
                    button(
                        text(if self.project_show_enroll_form {
                            "CLOSE ENROLL"
                        } else {
                            "+ ENROLL PROJECT"
                        })
                        .font(FONT_MONO_BOLD)
                        .size(10),
                    )
                    .style(theme::action_button_style(
                        p,
                        !self.project_show_enroll_form
                    ))
                    .padding([5, 11])
                    .on_press_maybe(
                        perms
                            .can_manage_projects
                            .then_some(Message::ToggleProjectEnrollForm),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .padding([9, 16])
            .width(Length::Fill),
        ];

        if self.project_show_enroll_form {
            let form = &self.project_enroll_form;
            let enroll_form = container(
                column![
                    row![
                        text("ENROLL DYNAMIC PROJECT")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text("POST /v1/projects/enroll")
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text_input("Repository owner/repo", &form.repository)
                            .style(theme::input_style(p))
                            .on_input(Message::ProjectEnrollRepoChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(2)),
                        text_input("Project slug", &form.project)
                            .style(theme::input_style(p))
                            .on_input(Message::ProjectEnrollSlugChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(1)),
                        text_input("Checkout path (optional /abs/path)", &form.checkout)
                            .style(theme::input_style(p))
                            .on_input(Message::ProjectEnrollCheckoutChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(3)),
                        button(
                            text(if form.dispatchable {
                                "DISPATCHABLE"
                            } else {
                                "OBSERVED"
                            })
                            .font(FONT_MONO_BOLD)
                            .size(10),
                        )
                        .style(theme::action_button_style(p, form.dispatchable))
                        .padding([6, 10])
                        .on_press(Message::ToggleProjectEnrollMode),
                        button(text("ENROLL").font(FONT_MONO_BOLD).size(11))
                            .style(theme::primary_button_style(p))
                            .padding([6, 14])
                            .on_press_maybe(
                                perms
                                    .can_manage_projects
                                    .then_some(Message::SubmitProjectEnroll),
                            ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(8),
            )
            .padding([10, 16])
            .width(Length::Fill)
            .style(theme::table_head_style(p));
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(enroll_form);
        }

        if filtered_projects.is_empty() {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text("No matching enrolled projects.")
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground),
                    )
                    .padding(14),
                );
        } else {
            for proj in filtered_projects {
                let is_dispatchable = proj.mode.eq_ignore_ascii_case("dispatchable");
                let mode_tone = if is_dispatchable {
                    SignalTone::Success
                } else {
                    SignalTone::Info
                };
                let mode_label = if is_dispatchable {
                    "DISPATCHABLE"
                } else {
                    "OBSERVED"
                };
                let source_label = if proj.source.eq_ignore_ascii_case("static") {
                    "STATIC"
                } else {
                    "DYNAMIC"
                };
                let checkout_label = proj
                    .checkout
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("(no local checkout)");

                let mut badges = row![
                    signal_badge(p, mode_tone, mode_label.to_owned()),
                    signal_badge(p, SignalTone::Queued, source_label.to_owned()),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                if proj.cairn_detected {
                    badges =
                        badges.push(signal_badge(p, SignalTone::Success, "CAIRN ✓".to_owned()));
                }
                if !proj.enabled {
                    badges =
                        badges.push(signal_badge(p, SignalTone::Warning, "DISABLED".to_owned()));
                }

                let proj_row = row![
                    column![
                        row![
                            text(abbreviate_id(&proj.repository, 48))
                                .font(FONT_MONO_BOLD)
                                .size(12)
                                .color(p.foreground),
                            text(format!("({})", proj.project))
                                .font(FONT_MONO)
                                .size(11)
                                .color(p.muted_foreground),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(abbreviate_id(checkout_label, 84))
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    badges,
                    button(text("REMOVE").font(FONT_MONO_BOLD).size(10))
                        .style(theme::danger_button_style(p))
                        .padding([4, 9])
                        .on_press_maybe(perms.can_manage_projects.then(|| {
                            Message::RequestMutation(PendingMutation::RemoveProject {
                                repository: proj.repository.clone(),
                                cancel_queued_work: false,
                                expected_rv,
                            })
                        })),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                rows = rows
                    .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                    .push(container(proj_row).padding([9, 16]).width(Length::Fill));
            }
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_cairn_lifecycle_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let counts = summarize_cairn_stages(&self.snapshot.cairn_changes);
        let top_repos = summarize_cairn_repos(&self.snapshot.cairn_changes);
        let filtered = filter_cairn_changes(
            &self.snapshot.cairn_changes,
            self.cairn_stage_filter,
            self.cairn_repo_filter.as_deref(),
            &self.filter,
        );

        let stage_pills = [
            (CairnStageFilter::All, format!("ALL ({})", counts.total)),
            (
                CairnStageFilter::Proposal,
                format!("PROPOSAL ({})", counts.proposal),
            ),
            (
                CairnStageFilter::Design,
                format!("DESIGN ({})", counts.design),
            ),
            (CairnStageFilter::Tasks, format!("TASKS ({})", counts.tasks)),
            (CairnStageFilter::Ready, format!("READY ({})", counts.ready)),
            (
                CairnStageFilter::Archived,
                format!("ARCHIVED ({})", counts.archived),
            ),
        ];

        let mut action_row = row![].spacing(6).align_y(Alignment::Center);
        for (stage_kind, label) in stage_pills {
            let active = self.cairn_stage_filter == stage_kind;
            action_row = action_row.push(
                button(text(label).font(FONT_MONO_BOLD).size(10))
                    .style(theme::action_button_style(p, active))
                    .padding([5, 9])
                    .on_press(Message::SetCairnStageFilter(stage_kind)),
            );
        }
        action_row = action_row.push(horizontal_space()).push(
            button(
                text(if self.cairn_show_create_form {
                    "CLOSE NEW CHANGE"
                } else {
                    "+ NEW CAIRN CHANGE"
                })
                .font(FONT_MONO_BOLD)
                .size(10),
            )
            .style(theme::action_button_style(p, !self.cairn_show_create_form))
            .padding([5, 11])
            .on_press_maybe(
                perms
                    .can_write_cairn
                    .then_some(Message::ToggleCairnCreateForm),
            ),
        );

        let mut repo_chips = row![
            button(
                text(format!("ALL REPOS ({})", self.snapshot.cairn_changes.len()))
                    .font(FONT_MONO_BOLD)
                    .size(10),
            )
            .style(theme::action_button_style(
                p,
                self.cairn_repo_filter.is_none()
            ))
            .padding([4, 8])
            .on_press(Message::ToggleCairnRepoFilter(None)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (repo, count) in top_repos.into_iter().take(MAX_TOP_CAIRN_REPOS) {
            let active = self.cairn_repo_filter.as_deref() == Some(repo.as_str());
            let short_repo = repo.rsplit('/').next().unwrap_or(&repo);
            repo_chips = repo_chips.push(
                button(
                    text(format!("{short_repo} ({count})"))
                        .font(FONT_MONO)
                        .size(10),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::ToggleCairnRepoFilter(Some(repo))),
            );
        }

        let subtitle = format!(
            "{} MATCHING · {} ACTIVE · {} READY · {} ARCHIVED",
            filtered.len(),
            counts.total_active,
            counts.ready,
            counts.archived,
        );
        let mut rows = column![
            panel_header(p, "CAIRN LIFECYCLE", subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![action_row, repo_chips].spacing(8))
                .padding([9, 16])
                .width(Length::Fill),
        ];

        if self.cairn_show_create_form {
            let form = &self.cairn_create_form;
            let mut create_col = column![
                row![
                    text("SCAFFOLD NEW CAIRN CHANGE")
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .color(p.foreground),
                    horizontal_space(),
                    text("POST /v1/cairn/create")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                ]
                .align_y(Alignment::Center),
                row![
                    text_input("Repository owner/repo", &form.repository)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateRepoChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text_input("Change ID (kebab-case)", &form.change_id)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateIdChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text_input("Domain (optional)", &form.domain)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateDomainChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(1)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text_input("Problem / Request description…", &form.request)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateRequestChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::Fill),
                    button(text("SCAFFOLD CHANGE").font(FONT_MONO_BOLD).size(11))
                        .style(theme::primary_button_style(p))
                        .padding([6, 14])
                        .on_press_maybe(
                            perms.can_write_cairn.then_some(Message::SubmitCairnCreate),
                        ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8);

            if !self.snapshot.projects.is_empty() {
                let mut quick_repos = row![
                    text("REPOS:")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                for proj in self.snapshot.projects.iter().take(MAX_TOP_CAIRN_REPOS) {
                    quick_repos = quick_repos.push(
                        button(text(proj.project.as_str()).font(FONT_MONO).size(10))
                            .style(theme::ghost_button_style(p))
                            .padding([3, 7])
                            .on_press(Message::CairnCreateRepoChanged(proj.repository.clone())),
                    );
                }
                create_col = create_col.push(quick_repos);
            }

            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(create_col)
                        .padding([10, 16])
                        .width(Length::Fill)
                        .style(theme::table_head_style(p)),
                );
        }

        if filtered.is_empty() {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text("No matching Cairn lifecycle changes.")
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground),
                    )
                    .padding(16),
                );
        } else {
            for change in filtered {
                let is_inspected = self
                    .cairn_inspected
                    .as_ref()
                    .is_some_and(|(r, c, _)| r == &change.repository && c == &change.change_id);
                let stage_tone = classify_cairn_stage_tone(&change.stage, change.archived);
                let stage_label = if change.archived {
                    "ARCHIVED".to_owned()
                } else {
                    change.stage.to_uppercase()
                };

                // Visual lifecycle stepper: PROPOSAL -> DESIGN -> TASKS X/Y -> READY
                let proposal_tone = if change.has_proposal {
                    SignalTone::Success
                } else {
                    SignalTone::Queued
                };
                let design_tone = if change.has_design {
                    SignalTone::Success
                } else if change.has_proposal {
                    SignalTone::Warning
                } else {
                    SignalTone::Queued
                };
                let tasks_tone = if change.has_tasks
                    && change.task_total > 0
                    && change.task_done >= change.task_total
                {
                    SignalTone::Success
                } else if change.has_tasks {
                    SignalTone::Info
                } else {
                    SignalTone::Queued
                };
                let ready_tone = if !change.archived && change.stage.eq_ignore_ascii_case("ready") {
                    SignalTone::Success
                } else {
                    SignalTone::Queued
                };

                let mut stepper = row![
                    signal_badge(p, proposal_tone, "PROPOSAL".to_owned()),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                    signal_badge(p, design_tone, "DESIGN".to_owned()),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                    signal_badge(
                        p,
                        tasks_tone,
                        format!("TASKS {}/{}", change.task_done, change.task_total),
                    ),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                    signal_badge(p, ready_tone, "READY".to_owned()),
                ]
                .spacing(5)
                .align_y(Alignment::Center);

                if !change.depends_on.is_empty() {
                    stepper = stepper.push(Space::with_width(8));
                    for dep in change.depends_on.iter().take(4) {
                        stepper =
                            stepper.push(signal_badge(p, SignalTone::Queued, format!("DEP:{dep}")));
                    }
                    if change.depends_on.len() > 4 {
                        stepper = stepper.push(
                            text(format!("+{}", change.depends_on.len().saturating_sub(4)))
                                .font(FONT_MONO)
                                .size(10)
                                .color(p.muted_foreground),
                        );
                    }
                }

                let mut title_row = row![
                    signal_badge(p, stage_tone, stage_label),
                    text(&change.change_id)
                        .font(FONT_MONO_BOLD)
                        .size(13)
                        .color(p.foreground),
                    text(&change.repository)
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                let cairn_viewers = viewers_for_cairn_change(
                    &self.snapshot.presence,
                    &change.repository,
                    &change.change_id,
                    self.snapshot.whoami.as_ref(),
                );
                if let Some(viewing_label) = format_viewing_indicator(&cairn_viewers) {
                    title_row =
                        title_row.push(text(viewing_label).font(FONT_MONO).size(10).color(p.info));
                }

                let mut info_col = column![title_row, stepper].spacing(6).width(Length::Fill);

                if !change.summary.is_empty() {
                    info_col = info_col.push(
                        text(abbreviate_id(&change.summary, 140))
                            .font(FONT_SANS)
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    );
                }

                let inspect_btn = button(
                    text(if is_inspected { "CLOSE" } else { "INSPECT" })
                        .font(FONT_MONO_BOLD)
                        .size(10),
                )
                .style(theme::action_button_style(p, is_inspected))
                .padding([5, 9])
                .on_press(Message::InspectCairnChange(
                    change.repository.clone(),
                    change.change_id.clone(),
                    change.archived,
                ));

                let validate_btn = button(text("VALIDATE").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press(Message::ValidateCairnNow(
                        change.repository.clone(),
                        change.change_id.clone(),
                    ));

                let promote_btn = button(text("PROMOTE").font(FONT_MONO_BOLD).size(10))
                    .style(theme::primary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe((!change.archived && perms.can_write_cairn).then(|| {
                        Message::RequestMutation(PendingMutation::CairnPromote {
                            repository: change.repository.clone(),
                            change_id: change.change_id.clone(),
                            priority: DEFAULT_CAIRN_PROMOTE_PRIORITY,
                            interactive: true,
                            permitted_paths: Vec::new(),
                            budget_attempts: DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS,
                        })
                    }));

                let archive_btn = button(text("ARCHIVE").font(FONT_MONO_BOLD).size(10))
                    .style(theme::danger_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe((!change.archived && perms.can_write_cairn).then(|| {
                        Message::RequestMutation(PendingMutation::CairnArchive {
                            repository: change.repository.clone(),
                            change_id: change.change_id.clone(),
                            reason: Some(DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
                        })
                    }));

                let card_row = row![
                    info_col,
                    row![inspect_btn, validate_btn, promote_btn, archive_btn]
                        .spacing(6)
                        .align_y(Alignment::Center),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                rows = rows
                    .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                    .push(container(card_row).padding([10, 16]).width(Length::Fill));
            }
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_cairn_inspector<'a>(
        &'a self,
        p: KilnPalette,
        repository: &'a str,
        change_id: &'a str,
    ) -> Element<'a, Message> {
        let mut body = column![
            panel_header(
                p,
                "CAIRN INSPECTOR & ARTIFACT EDITOR",
                format!("{repository} · {change_id}"),
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if self.cairn_detail_loading && self.cairn_detail.is_none() {
            body = body.push(
                container(
                    text("Loading Cairn artifacts and task checklist…")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
            return container(body)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p))
                .into();
        }

        let Some(detail) = &self.cairn_detail else {
            body = body.push(
                container(
                    row![
                        text("Cairn change detail unavailable.")
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground)
                            .width(Length::Fill),
                        button(text("CLOSE").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 9])
                            .on_press(Message::CloseCairnInspector),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(16),
            );
            return container(body)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p))
                .into();
        };

        let perms = self.caller_permissions();
        let stage_tone = classify_cairn_stage_tone(&detail.stage, detail.archived);
        let stage_label = if detail.archived {
            "ARCHIVED".to_owned()
        } else {
            detail.stage.to_uppercase()
        };

        // Top inspector bar: Artifact switcher tabs + stage badge + SAVE + CLOSE.
        let artifact_tabs = [
            CairnArtifactTab::Proposal,
            CairnArtifactTab::Design,
            CairnArtifactTab::Tasks,
        ];
        let mut tab_bar = row![
            signal_badge(p, stage_tone, stage_label),
            Space::with_width(6),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for tab_kind in artifact_tabs {
            let active = self.cairn_artifact_tab == tab_kind;
            tab_bar = tab_bar.push(
                button(text(tab_kind.label()).font(FONT_MONO_BOLD).size(10))
                    .style(theme::action_button_style(p, active))
                    .padding([5, 10])
                    .on_press(Message::SelectCairnArtifactTab(tab_kind)),
            );
        }
        let inspector_viewers = viewers_for_cairn_change(
            &self.snapshot.presence,
            &detail.repository,
            &detail.change_id,
            self.snapshot.whoami.as_ref(),
        );
        if let Some(viewing_label) = format_viewing_indicator(&inspector_viewers) {
            tab_bar = tab_bar.push(text(viewing_label).font(FONT_MONO).size(10).color(p.info));
        }
        if !detail.specs.is_empty() {
            tab_bar = tab_bar.push(
                text(format!("SPECS: {}", detail.specs.join(", ")))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            );
        }
        tab_bar = tab_bar
            .push(horizontal_space())
            .push(
                button(text("SAVE ARTIFACT").font(FONT_MONO_BOLD).size(10))
                    .style(theme::primary_button_style(p))
                    .padding([5, 12])
                    .on_press_maybe(
                        (!detail.archived && perms.can_write_cairn)
                            .then_some(Message::SaveCairnArtifact),
                    ),
            )
            .push(
                button(text("CLOSE").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 10])
                    .on_press(Message::CloseCairnInspector),
            );

        let editor = text_editor(&self.cairn_artifact_editor)
            .on_action(Message::CairnArtifactEdited)
            .style(theme::editor_style())
            .font(FONT_MONO)
            .height(Length::Fixed(240.0));

        // Task progress checklist preview ([x] / [ ]).
        let mut tasks_col = column![
            text(format!(
                "TASK PROGRESS CHECKLIST ({} ITEMS)",
                detail.task_items.len()
            ))
            .font(FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground),
        ]
        .spacing(4);
        if detail.task_items.is_empty() {
            tasks_col = tasks_col.push(
                text("No task checklist items parsed from tasks.md.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            );
        } else {
            for item in &detail.task_items {
                let mark = if item.done { "[x]" } else { "[ ]" };
                let mark_color = if item.done {
                    p.success
                } else {
                    p.muted_foreground
                };
                tasks_col = tasks_col.push(
                    row![
                        text(mark).font(FONT_MONO_BOLD).size(11).color(mark_color),
                        text(&item.text)
                            .font(FONT_SANS)
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
        }

        // Dependencies row (depends_on) with + ADD DEP input/button and per-dep × remove button.
        let mut deps_row = row![
            text("DEPENDENCIES:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if detail.depends_on.is_empty() {
            deps_row = deps_row.push(
                text("none")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            );
        } else {
            for dep in &detail.depends_on {
                deps_row = deps_row.push(
                    container(
                        row![
                            text(dep).font(FONT_MONO_BOLD).size(10).color(p.foreground),
                            button(text("×").font(FONT_MONO_BOLD).size(10))
                                .style(theme::ghost_button_style(p))
                                .padding([1, 5])
                                .on_press_maybe(perms.can_write_cairn.then(|| {
                                    Message::RequestMutation(PendingMutation::CairnDepend {
                                        repository: detail.repository.clone(),
                                        change_id: detail.change_id.clone(),
                                        dependency: dep.clone(),
                                        action: "remove".to_owned(),
                                    })
                                })),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([3, 7])
                    .style(theme::table_head_style(p)),
                );
            }
        }
        deps_row = deps_row
            .push(horizontal_space())
            .push(
                text_input("dep change-id", &self.cairn_depend_input)
                    .style(theme::input_style(p))
                    .on_input(Message::CairnDependInputChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(180.0)),
            )
            .push(
                button(text("+ ADD DEP").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(perms.can_write_cairn.then_some(Message::AddCairnDependency)),
            );

        // Live Gate Validation box.
        let mut validation_col = column![
            row![
                text("GATE VALIDATION")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
                horizontal_space(),
                button(text("VALIDATE GATES").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 11])
                    .on_press(Message::ValidateCairnNow(
                        detail.repository.clone(),
                        detail.change_id.clone(),
                    )),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        if let Some(val) = self
            .cairn_validation
            .as_ref()
            .filter(|v| v.repository == detail.repository && v.change_id == detail.change_id)
        {
            let (tone, badge) = if val.passed {
                (SignalTone::Success, "GATES PASSED")
            } else {
                (SignalTone::Danger, "GATES FAILED")
            };
            validation_col = validation_col.push(
                row![
                    signal_badge(p, tone, badge.to_owned()),
                    text(format!(
                        "STAGE: {}  ·  TASKS: {}/{}",
                        val.stage.to_uppercase(),
                        val.task_done,
                        val.task_total,
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.foreground),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            for err in &val.errors {
                validation_col = validation_col.push(
                    text(format!("ERR   {err}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.danger),
                );
            }
            for warn in &val.warnings {
                validation_col = validation_col.push(
                    text(format!("WARN  {warn}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.warning),
                );
            }
        } else {
            validation_col = validation_col.push(
                text("Click VALIDATE GATES to verify proposal, design, tasks, and spec deltas.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            );
        }

        // Promote controls + Archive button.
        let pform = &self.cairn_promote_form;
        let promote_row = row![
            text("PRIORITY")
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            text_input("1..255", &pform.priority)
                .style(theme::input_style(p))
                .on_input(Message::CairnPromotePriorityChanged)
                .padding([5, 8])
                .size(11)
                .width(Length::Fixed(64.0)),
            text("BUDGET")
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            text_input("1..10", &pform.budget_attempts)
                .style(theme::input_style(p))
                .on_input(Message::CairnPromoteBudgetChanged)
                .padding([5, 8])
                .size(11)
                .width(Length::Fixed(56.0)),
            text_input(
                "Permitted paths (comma-sep, optional)",
                &pform.permitted_paths
            )
            .style(theme::input_style(p))
            .on_input(Message::CairnPromotePathsChanged)
            .padding([5, 8])
            .size(11)
            .width(Length::Fill),
            button(
                text(if pform.interactive {
                    "FLEET"
                } else {
                    "LATTICE"
                })
                .font(FONT_MONO_BOLD)
                .size(10),
            )
            .style(theme::action_button_style(p, pform.interactive))
            .padding([5, 10])
            .on_press(Message::ToggleCairnPromoteInteractive),
            button(text("PROMOTE TO WORK QUEUE").font(FONT_MONO_BOLD).size(10),)
                .style(theme::primary_button_style(p))
                .padding([5, 12])
                .on_press_maybe(
                    (!detail.archived && perms.can_write_cairn)
                        .then_some(Message::SubmitCairnPromote),
                ),
            button(text("ARCHIVE CHANGE").font(FONT_MONO_BOLD).size(10))
                .style(theme::danger_button_style(p))
                .padding([5, 11])
                .on_press_maybe((!detail.archived && perms.can_write_cairn).then(|| {
                    Message::RequestMutation(PendingMutation::CairnArchive {
                        repository: detail.repository.clone(),
                        change_id: detail.change_id.clone(),
                        reason: Some(DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
                    })
                })),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        body = body.push(
            container(
                column![
                    tab_bar,
                    editor,
                    horizontal_rule(1).style(theme::hairline_rule_style(p)),
                    tasks_col,
                    horizontal_rule(1).style(theme::hairline_rule_style(p)),
                    deps_row,
                    horizontal_rule(1).style(theme::hairline_rule_style(p)),
                    container(validation_col)
                        .padding([8, 12])
                        .width(Length::Fill)
                        .style(theme::table_head_style(p)),
                    horizontal_rule(1).style(theme::hairline_rule_style(p)),
                    promote_row,
                ]
                .spacing(10),
            )
            .padding(14)
            .width(Length::Fill),
        );

        container(body)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_egglog(&self, p: KilnPalette) -> Element<'_, Message> {
        let controls = row![
            button(text("RUN REMOTE PROOF").font(FONT_MONO_BOLD).size(11))
                .style(theme::primary_button_style(p))
                .padding([7, 14])
                .on_press(Message::RunEgglogRemote),
            button(text("OFFLINE CHECK").font(FONT_MONO_BOLD).size(11))
                .style(theme::secondary_button_style(p))
                .padding([7, 12])
                .on_press(Message::RunEgglogOffline),
            horizontal_space(),
            button(text("WORKFLOW SAMPLE").font(FONT_MONO).size(10))
                .style(theme::ghost_button_style(p))
                .padding([6, 10])
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_WORKFLOW)),
            button(text("MERGE SAMPLE").font(FONT_MONO).size(10))
                .style(theme::ghost_button_style(p))
                .padding([6, 10])
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_MERGE)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let editor = text_editor(&self.egglog_editor)
            .on_action(Message::EgglogEdited)
            .style(theme::editor_style())
            .font(FONT_MONO)
            .height(Length::Fixed(230.0));

        let runner_panel = container(column![
            panel_header(
                p,
                "EGGLOG FORMAL PROOF RUNNER",
                "WORKFLOW EQUIVALENCE & 4-VERSION MERGE",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![controls, editor].spacing(10)).padding(14),
        ])
        .width(Length::Fill)
        .style(theme::framed_panel_style(p));

        let mut col = column![runner_panel].spacing(12);

        if let Some(out) = &self.egglog_output {
            let (tone, badge_label) = classify_egglog_output(out);
            col = col.push(
                container(
                    column![
                        row![
                            text("PROOF RECEIPT")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .color(EDITOR_MUTED),
                            signal_badge(p, tone, badge_label.to_owned()),
                            horizontal_space(),
                            button(text("CLEAR").font(FONT_MONO_BOLD).size(10))
                                .style(theme::sidebar_control_button_style())
                                .padding([3, 8])
                                .on_press(Message::ClearEgglogOutput),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        horizontal_rule(1).style(theme::sidebar_rule_style()),
                        scrollable(text(out).font(FONT_MONO).size(11).color(EDITOR_FG))
                            .height(Length::Fixed(220.0)),
                    ]
                    .spacing(8),
                )
                .padding(14)
                .width(Length::Fill)
                .style(theme::terminal_panel_style()),
            );
        }

        col.into()
    }
}

fn live_scale_observation(snap: &CockpitSnapshot) -> (u32, u32, u32, u16) {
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

fn panel_header<'a, M: 'a>(
    p: KilnPalette,
    title: &'a str,
    subtitle: impl text::IntoFragment<'a>,
) -> Element<'a, M> {
    container(
        row![
            text(title)
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground),
            horizontal_space(),
            text(subtitle)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .width(Length::Fill)
    .style(theme::table_head_style(p))
    .into()
}

fn metric_cell<'a, M: 'a>(
    p: KilnPalette,
    label: &'a str,
    value: String,
    value_color: Color,
) -> Element<'a, M> {
    container(
        column![
            text(label)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            text(value).font(FONT_MONO_BOLD).size(18).color(value_color),
        ]
        .spacing(4),
    )
    .padding([9, 14])
    .width(Length::FillPortion(1))
    .into()
}

fn merge_train_metric_pill<'a, M: 'a>(
    p: KilnPalette,
    label: &'a str,
    value: String,
    value_color: Color,
) -> Element<'a, M> {
    container(
        row![
            text(label)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            horizontal_space(),
            text(value).font(FONT_MONO_BOLD).size(14).color(value_color),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([8, 14])
    .width(Length::FillPortion(1))
    .into()
}

fn signal_badge<'a, M: 'a>(p: KilnPalette, tone: SignalTone, label: String) -> Element<'a, M> {
    let (fg, _bg) = p.signal(tone);
    container(text(label).font(FONT_MONO_BOLD).size(10).color(fg))
        .padding([3, 7])
        .style(theme::signal_badge_style(p, tone))
        .into()
}

fn meter_block<'a, M: 'a>(p: KilnPalette, label: &'a str, pct: f32) -> Element<'a, M> {
    let clamped = pct.clamp(0.0, 100.0);
    let pct_color = if clamped >= 90.0 {
        p.danger
    } else if clamped >= 75.0 {
        p.warning
    } else {
        p.foreground
    };

    column![
        row![
            text(label)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            horizontal_space(),
            text(format!("{clamped:>3.0}%"))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(pct_color),
        ],
        progress_bar(0.0..=100.0, clamped)
            .style(theme::meter_bar_style(p, clamped))
            .height(Length::Fixed(10.0)),
    ]
    .spacing(4)
    .width(Length::FillPortion(1))
    .into()
}
