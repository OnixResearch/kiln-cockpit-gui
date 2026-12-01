//! Minimal 60 FPS native Rust `iced` desktop Steering Cockpit for Kiln Factory.
//!
//! - Zero blocking I/O on the UI or async runtime threads (every HTTP/SSE call
//!   runs off-thread via keep-alive `ureq::Agent` pools + oneshot channels).
//! - Demand-driven 60 FPS gauge interpolation (`window::frames()` runs ONLY
//!   while telemetry gauges are actively easing, dropping to 0% idle CPU at rest).
//! - Minimal NASA-1975 visual design: hairline dividers, tight spacing, zero
//!   unnecessary nested chrome, full keyboard steering (`Ctrl+1..5`, `Ctrl+F`,
//!   `Ctrl+R`, `Ctrl+D`, `Esc`).

mod client;
mod core;
mod theme;

use std::time::{Duration, Instant};

use iced::font::{Family, Style as FontStyle, Weight};
use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{
    Space, button, column, container, horizontal_rule, horizontal_space, progress_bar, rich_text,
    row, scrollable, span, text, text_editor, text_input, vertical_rule,
};
use iced::{Alignment, Color, Element, Font, Length, Subscription, Task, Theme, window};

use crate::client::{MutationOutcome, PaneCaptureResult, WatchStepOutcome};
use crate::core::{
    AnsiRgb, AutoscaleDecisionView, CATPPUCCIN_MOCHA_TEXT, COCKPIT_TABS, CockpitSnapshot,
    CockpitTab, ComputeScaleInput, DEFAULT_AUTOSCALE_MAX_WORKERS, DEFAULT_AUTOSCALE_MIN_WORKERS,
    DEFAULT_AUTOSCALE_POOL_ID, DEFAULT_AUTOSCALE_PRESSURE_PERMILLE, DEFAULT_AUTOSCALE_PROVIDER,
    DEFAULT_FORCE_CLEAR_REASON, DEFAULT_LOCAL_URL, DEFAULT_NUDGE_TEMPLATE, DEFAULT_REMOTE_URL,
    DeltaApplyOutcome, GaugeAnimator, LivePolicyView, MAX_MACHINE_SLOT_CAP, PendingMutation,
    RemediationPreview, SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW, TARGET_FRAME_SECS,
    abbreviate_id, active_attempt_count, apply_watch_batch, build_compute_scale_payload,
    build_panes_view_model, check_freshness, classify_attempt_phase_tone, classify_egglog_output,
    classify_herdr_pane_badge, classify_merge_train_status_tone, classify_work_badge,
    condition_signal_tone, finalizer_clearable_keys, format_condition_badge_label,
    format_endpoint_label, format_herdr_pane_subtitle, format_machine_conditions_summary,
    format_plain_snapshot, format_work_secondary_meta, machine_matches_filter, matches_filter,
    merge_train_entry_matches_filter, normalize_attempt_prompt, normalize_force_clear_reason,
    parse_ansi_styled_lines, summarize_work_queue, tab_label, verify_egglog_offline,
    work_matches_filter, work_meta_key,
};
use crate::theme::{
    BRAND_RED, EDITOR_FG, EDITOR_MUTED, KilnPalette, SIDEBAR_FG, SIDEBAR_MUTED, SignalTone,
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const PANE_CAPTURE_POLL_INTERVAL: Duration = Duration::from_secs(3);
const TERMINAL_CAPTURE_VIEW_LINES: usize = 200;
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

fn ansi_rgb_to_color(rgb: AnsiRgb, dim: bool) -> Color {
    Color {
        r: f32::from(rgb.r) / 255.0,
        g: f32::from(rgb.g) / 255.0,
        b: f32::from(rgb.b) / 255.0,
        a: if dim { 0.62 } else { 1.0 },
    }
}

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
                     Shortcuts: Ctrl+1..5 tabs, Ctrl+F filter, Ctrl+R refresh, Ctrl+D theme, Esc cancel."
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
    notice: Option<String>,
    loading: bool,
    pane_capture: Option<PaneCaptureResult>,
    pane_capture_live: bool,
    pane_capture_inflight: bool,
    capture_in_flight: Option<(String, String)>,
    remediation_preview: Option<RemediationPreview>,
    live_policy: Option<LivePolicyView>,
    autoscale_decision: Option<AutoscaleDecisionView>,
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
    WatchChecked(u64, WatchStepOutcome),
    SseEventArrived(u64, Result<String, String>),
    KeyPressed(Key, Modifiers),
    SelectTab(CockpitTab),
    SwitchEndpoint(String),
    ToggleTheme,
    DismissNotice,
    FilterChanged(String),
    NudgeChanged(String),
    FinalizerReasonChanged(String),
    RequestMutation(PendingMutation),
    ConfirmMutation,
    CancelMutation,
    MutationFinished(u64, Result<MutationOutcome, String>),
    PreviewRemediation,
    RemediationPreviewed(u64, Result<RemediationPreview, String>),
    PlanComputeScale,
    ComputeScalePlanned(u64, Result<AutoscaleDecisionView, String>),
    CapturePane(String, String),
    CapturePollTick,
    TogglePaneCaptureLive,
    PaneCaptured(u64, bool, Result<PaneCaptureResult, String>),
    ClearPaneCapture,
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
            notice: None,
            loading: true,
            pane_capture: None,
            pane_capture_live: true,
            pane_capture_inflight: false,
            capture_in_flight: None,
            remediation_preview: None,
            live_policy: None,
            autoscale_decision: None,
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
        // Live Herdr ANSI capture polling: runs ONLY while View 2 has an open capture
        // and the operator hasn't paused live auto-refresh.
        if self.tab == CockpitTab::Panes && self.pane_capture.is_some() && self.pane_capture_live {
            subs.push(
                iced::time::every(PANE_CAPTURE_POLL_INTERVAL).map(|_| Message::CapturePollTick),
            );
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
                        "1" => {
                            self.tab = CockpitTab::Machines;
                            return Task::none();
                        }
                        "2" => {
                            self.tab = CockpitTab::Claims;
                            return Task::none();
                        }
                        "3" => {
                            self.tab = CockpitTab::Work;
                            return Task::none();
                        }
                        "4" => {
                            self.tab = CockpitTab::Panes;
                            return Task::none();
                        }
                        "5" => {
                            self.tab = CockpitTab::Egglog;
                            return Task::none();
                        }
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
                self.tab = tab;
                Task::none()
            }
            Message::SwitchEndpoint(next_url) => {
                self.endpoint_gen = self.endpoint_gen.saturating_add(1);
                let ep_gen = self.endpoint_gen;
                self.tick_count = 0;
                self.url = next_url;
                self.pending = None;
                self.notice = None;
                self.pane_capture = None;
                self.pane_capture_inflight = false;
                self.capture_in_flight = None;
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
                        self.notice = Some(outcome.message);
                        if let Some(policy) = outcome.live_policy {
                            self.live_policy = Some(policy);
                        }
                        if let Some(decision) = outcome.autoscale_decision {
                            self.autoscale_decision = Some(decision);
                        }
                        self.loading = true;
                        let url = self.url.clone();
                        off_thread_task(
                            move || Box::new(client::fetch_snapshot(&url)),
                            move |snap| Message::SnapshotLoaded(ep_gen, snap),
                        )
                    }
                    Err(err) => {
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
            Message::PlanComputeScale => {
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                let (queue_depth, active_workers, idle_workers, pressure_permille) =
                    live_scale_observation(&self.snapshot);
                self.notice = Some("Running read-only compute autoscale plan...".to_owned());
                let payload = build_compute_scale_payload(&ComputeScaleInput {
                    pool_id: DEFAULT_AUTOSCALE_POOL_ID,
                    provider: DEFAULT_AUTOSCALE_PROVIDER,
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
            Message::CapturePane(machine, pane_id) => {
                let url = self.url.clone();
                let ep_gen = self.endpoint_gen;
                self.pane_capture_inflight = true;
                self.capture_in_flight = Some((machine.clone(), pane_id.clone()));
                self.notice = Some(format!("Capturing {machine}:{pane_id}..."));
                off_thread_task(
                    move || client::capture_pane(&url, &machine, &pane_id),
                    move |res| Message::PaneCaptured(ep_gen, false, res),
                )
            }
            Message::CapturePollTick => {
                if self.tab != CockpitTab::Panes
                    || !self.pane_capture_live
                    || self.pane_capture_inflight
                {
                    return Task::none();
                }
                let Some(cap) = &self.pane_capture else {
                    return Task::none();
                };
                let url = self.url.clone();
                let machine = cap.machine.clone();
                let pane_id = cap.pane_id.clone();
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
                        if !is_poll {
                            self.notice = Some(format!("Captured {}", cap.label));
                            self.pane_capture = Some(cap);
                        } else if self.pane_capture.as_ref().is_some_and(|cur| {
                            cur.machine == cap.machine && cur.pane_id == cap.pane_id
                        }) {
                            self.pane_capture = Some(cap);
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
            Message::ClearPaneCapture => {
                self.pane_capture = None;
                self.pane_capture_inflight = false;
                self.capture_in_flight = None;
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
            text("CTRL+1..5 · F · R · D · ESC")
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

        let dispatch_btn = button(
            text(if is_paused { "RESUME" } else { "PAUSE" })
                .font(FONT_MONO_BOLD)
                .size(11),
        )
        .style(theme::action_button_style(p, is_paused))
        .padding([6, 12])
        .on_press(Message::RequestMutation(PendingMutation::DispatchPause {
            pause: !is_paused,
        }));

        let pending_approvals = self
            .snapshot
            .approvals
            .iter()
            .filter(|a| a.status.eq_ignore_ascii_case("pending"))
            .count();

        let mut telemetry_badges = row![conn_pill, rv_badge, fin_badge]
            .spacing(8)
            .align_y(Alignment::Center);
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
                    DEFAULT_AUTOSCALE_PROVIDER,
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
                        provider: DEFAULT_AUTOSCALE_PROVIDER.to_owned(),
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

        panel = panel.push(container(scale_row).padding([10, 16]).width(Length::Fill));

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
        let mut rows = column![
            panel_header(
                p,
                "ACTIVE FLEET CLAIMS",
                "HARDENED BOUNDS · 30M MACHINE / 60M DEFAULT / 4H REPO",
            ),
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

            let claim_row = row![
                column![
                    row![
                        text(&c.scope)
                            .font(FONT_MONO_BOLD)
                            .size(13)
                            .color(p.foreground),
                        signal_badge(p, SignalTone::Info, format!("#{}", c.fence)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(format!("{}  ·  {}", c.holder, c.purpose))
                        .size(12)
                        .color(p.muted_foreground),
                ]
                .spacing(4)
                .width(Length::Fill),
                button(text("+30M").font(FONT_MONO_BOLD).size(11))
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
        let counts = summarize_work_queue(
            &self.snapshot.work,
            &self.snapshot.work_meta,
            &self.snapshot.work_summary,
        );
        let summary_text = format!(
            "{} QUEUED · {} FLEET · {} LATTICE · {} EXHAUSTED · {} BLOCKED",
            counts.total, counts.fleet_ready, counts.lattice, counts.exhausted, counts.blocked,
        );
        let mut summary_strip = row![
            text(summary_text)
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::Word)
                .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if counts.truncated {
            summary_strip =
                summary_strip.push(signal_badge(p, SignalTone::Warning, "TRUNCATED".to_owned()));
        }

        let mut rows = column![
            panel_header(p, "QUEUED WORK ITEMS", "PRIORITY · STATE · REPOSITORY"),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(summary_strip)
                .padding([7, 16])
                .width(Length::Fill),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(
                row![
                    text("PRIO")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground)
                        .width(Length::Fixed(52.0)),
                    text("STATE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground)
                        .width(Length::Fixed(64.0)),
                    text("REPOSITORY")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground)
                        .width(Length::FillPortion(2)),
                    text("TITLE & DISPATCH")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground)
                        .width(Length::FillPortion(5)),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .padding([6, 16])
            .width(Length::Fill)
            .style(theme::table_head_style(p)),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for w in &self.snapshot.work {
            let meta = self
                .snapshot
                .work_meta
                .get(&work_meta_key(&w.repository, &w.title));
            if !work_matches_filter(w, meta, &self.filter) {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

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
            .width(Length::FillPortion(5));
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

            let item_row = row![
                text(format!("P{:<3}", w.priority))
                    .font(FONT_MONO_BOLD)
                    .size(12)
                    .color(p.foreground)
                    .width(Length::Fixed(52.0)),
                container(signal_badge(p, tone, status.to_owned())).width(Length::Fixed(64.0)),
                text(abbreviate_id(&w.repository, 48))
                    .font(FONT_MONO)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::FillPortion(2)),
                title_col,
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            rows = rows.push(container(item_row).padding([9, 16]).width(Length::Fill));
        }

        if count == 0 {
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
                    .pane_capture
                    .as_ref()
                    .is_some_and(|cap| cap.machine == pane.machine && cap.pane_id == pane.pane_id);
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
                                .on_press(Message::RequestMutation(
                                    PendingMutation::PromptAttempt {
                                        attempt_id: a.attempt_id.clone(),
                                        agent_name: a.agent_name.clone(),
                                        message: nudge,
                                    },
                                )),
                        )
                        .push(
                            button(text("INTERRUPT").font(FONT_MONO_BOLD).size(11))
                                .style(theme::danger_button_style(p))
                                .padding([5, 10])
                                .on_press(Message::RequestMutation(
                                    PendingMutation::InterruptAttempt {
                                        attempt_id: a.attempt_id.clone(),
                                        agent_name: a.agent_name.clone(),
                                    },
                                )),
                        );
                }

                let capture_label = if is_capturing {
                    "CAPTURING…"
                } else if is_viewing {
                    "VIEWING"
                } else {
                    "CAPTURE"
                };
                let capture_highlighted = is_viewing || is_capturing;

                action_row = action_row.push(
                    button(text(capture_label).font(FONT_MONO_BOLD).size(11))
                        .style(theme::action_button_style(p, capture_highlighted))
                        .padding([5, 10])
                        .on_press(Message::CapturePane(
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
                        .on_press(Message::RequestMutation(PendingMutation::PromptAttempt {
                            attempt_id: a.attempt_id.clone(),
                            agent_name: a.agent_name.clone(),
                            message: nudge,
                        })),
                    button(text("INTERRUPT").font(FONT_MONO_BOLD).size(11))
                        .style(theme::danger_button_style(p))
                        .padding([5, 10])
                        .on_press(Message::RequestMutation(
                            PendingMutation::InterruptAttempt {
                                attempt_id: a.attempt_id.clone(),
                                agent_name: a.agent_name.clone(),
                            }
                        )),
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

        if let Some(cap) = &self.pane_capture {
            let mut header_row = row![
                text(format!("TERMINAL CAPTURE · {}", cap.label))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(EDITOR_FG),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if let (Some(cols), Some(rows)) = (cap.columns, cap.rows) {
                header_row = header_row.push(
                    text(format!("{cols}×{rows}"))
                        .font(FONT_MONO)
                        .size(10)
                        .color(EDITOR_MUTED),
                );
            }

            header_row = header_row.push(
                text(cap.format.to_uppercase())
                    .font(FONT_MONO)
                    .size(10)
                    .color(EDITOR_MUTED),
            );

            if cap.truncated {
                header_row =
                    header_row.push(signal_badge(p, SignalTone::Warning, "TRUNCATED".to_owned()));
            }

            header_row = header_row.push(horizontal_space());

            if cap.osc_summary.is_some() {
                header_row =
                    header_row.push(signal_badge(p, SignalTone::Info, "OSC 7501".to_owned()));
            }

            header_row = header_row
                .push(signal_badge(
                    p,
                    if self.pane_capture_live {
                        SignalTone::Success
                    } else {
                        SignalTone::Queued
                    },
                    if self.pane_capture_live {
                        "LIVE · 3s".to_owned()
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
                )
                .push(
                    button(text("CLOSE").font(FONT_MONO_BOLD).size(10))
                        .style(theme::sidebar_control_button_style())
                        .padding([3, 8])
                        .on_press(Message::ClearPaneCapture),
                );

            let mut preview = column![
                header_row,
                horizontal_rule(1).style(theme::sidebar_rule_style()),
            ]
            .spacing(6);

            if let Some(osc) = &cap.osc_summary {
                preview = preview.push(text(osc).font(FONT_MONO_BOLD).size(11).color(BRAND_RED));
            }

            let styled_lines = parse_ansi_styled_lines(&cap.text, TERMINAL_CAPTURE_VIEW_LINES);
            let mut terminal_col = column![].spacing(1).width(Length::Fill);
            if styled_lines.is_empty() {
                terminal_col = terminal_col.push(
                    text("(empty pane capture)")
                        .font(FONT_MONO)
                        .size(11)
                        .color(EDITOR_MUTED),
                );
            } else {
                for line in styled_lines {
                    if line.is_empty() {
                        terminal_col =
                            terminal_col.push(text(" ").font(FONT_MONO).size(11).color(EDITOR_FG));
                    } else {
                        let spans: Vec<iced::widget::text::Span<'_, Message, Font>> = line
                            .into_iter()
                            .map(|seg| {
                                let fg = ansi_rgb_to_color(
                                    seg.fg.unwrap_or(CATPPUCCIN_MOCHA_TEXT),
                                    seg.dim,
                                );
                                let font = match (seg.bold, seg.italic) {
                                    (true, true) => FONT_MONO_BOLD_ITALIC,
                                    (true, false) => FONT_MONO_BOLD,
                                    (false, true) => FONT_MONO_ITALIC,
                                    (false, false) => FONT_MONO,
                                };
                                let mut sp = span(seg.text).color(fg).font(font);
                                if let Some(bg) = seg.bg {
                                    sp = sp.background(ansi_rgb_to_color(bg, false));
                                }
                                sp
                            })
                            .collect();
                        terminal_col = terminal_col.push(rich_text(spans).font(FONT_MONO).size(11));
                    }
                }
            }

            preview = preview.push(scrollable(terminal_col).height(Length::Fixed(300.0)));

            col = col.push(
                container(preview)
                    .padding(14)
                    .width(Length::Fill)
                    .style(theme::terminal_panel_style()),
            );
        }

        col.into()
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
