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

use std::time::{Duration, Instant};

use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{
    Space, button, column, container, horizontal_rule, horizontal_space, progress_bar, row,
    scrollable, text, text_editor, text_input,
};
use iced::{Alignment, Color, Element, Length, Subscription, Task, Theme, window};

use crate::client::PaneCaptureResult;
use crate::core::{
    CockpitSnapshot, CockpitTab, DEFAULT_LOCAL_URL, DEFAULT_NUDGE_TEMPLATE, DEFAULT_REMOTE_URL,
    GaugeAnimator, PendingMutation, SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW, TARGET_FRAME_SECS,
    check_freshness, format_plain_snapshot, matches_filter, verify_egglog_offline,
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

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
        .subscription(CockpitApp::subscription)
        .theme(CockpitApp::theme)
        .window_size((1080.0, 680.0))
        .run_with(move || CockpitApp::new(initial_url))
}

struct CockpitApp {
    url: String,
    tab: CockpitTab,
    dark_mode: bool,
    filter: String,
    nudge_text: String,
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
    egglog_editor: text_editor::Content,
    egglog_output: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Noop,
    Frame(Instant),
    Tick,
    RefreshNow,
    SnapshotLoaded(CockpitSnapshot),
    SseEventArrived(Result<String, String>),
    KeyPressed(Key, Modifiers),
    SelectTab(CockpitTab),
    SwitchEndpoint(String),
    ToggleTheme,
    FilterChanged(String),
    NudgeChanged(String),
    RequestMutation(PendingMutation),
    ConfirmMutation,
    CancelMutation,
    MutationFinished(Result<String, String>),
    CapturePane(String, String),
    PaneCaptured(Result<PaneCaptureResult, String>),
    EgglogEdited(text_editor::Action),
    LoadEgglogSample(&'static str),
    RunEgglogRemote,
    RunEgglogOffline,
    EgglogFinished(Result<String, String>),
}

impl CockpitApp {
    fn new(url: String) -> (Self, Task<Message>) {
        let initial_url = url.clone();
        let start_sse = url.starts_with("https://");
        let app = Self {
            url: url.clone(),
            tab: CockpitTab::Machines,
            dark_mode: true,
            filter: String::new(),
            nudge_text: DEFAULT_NUDGE_TEMPLATE.to_owned(),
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
            egglog_editor: text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW),
            egglog_output: None,
        };
        let fetch_task = off_thread_task(
            move || client::fetch_snapshot(&initial_url),
            Message::SnapshotLoaded,
        );
        let initial_task = if start_sse {
            let sse_url = url;
            Task::batch([
                fetch_task,
                off_thread_task(
                    move || client::wait_next_sse_event(&sse_url),
                    Message::SseEventArrived,
                ),
            ])
        } else {
            fetch_task
        };
        (app, initial_task)
    }

    fn title(&self) -> String {
        format!("Kiln — {} ({})", self.tab.label(), self.url)
    }

    fn theme(&self) -> Theme {
        if self.dark_mode {
            Theme::custom(
                "Kiln Minimal Dark".to_owned(),
                iced::theme::Palette {
                    background: Color::from_rgb(0.067, 0.071, 0.078),
                    text: Color::from_rgb(0.92, 0.92, 0.90),
                    primary: Color::from_rgb(0.28, 0.58, 0.96),
                    success: Color::from_rgb(0.20, 0.74, 0.46),
                    danger: Color::from_rgb(0.88, 0.30, 0.26),
                },
            )
        } else {
            Theme::custom(
                "Kiln Minimal Paper".to_owned(),
                iced::theme::Palette {
                    background: Color::from_rgb(0.961, 0.957, 0.941),
                    text: Color::from_rgb(0.08, 0.08, 0.075),
                    primary: Color::from_rgb(0.043, 0.341, 0.816),
                    success: Color::from_rgb(0.106, 0.498, 0.294),
                    danger: Color::from_rgb(0.769, 0.169, 0.110),
                },
            )
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::time::every(POLL_INTERVAL).map(|_| Message::Tick),
            keyboard::on_key_press(|key, modifiers| Some(Message::KeyPressed(key, modifiers))),
        ];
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
            Message::Tick | Message::RefreshNow => {
                let mut tasks = Vec::new();
                if !self.loading {
                    self.loading = true;
                    let url = self.url.clone();
                    tasks.push(off_thread_task(
                        move || client::fetch_snapshot(&url),
                        Message::SnapshotLoaded,
                    ));
                }
                if self.url.starts_with("https://") && !self.sse_listening {
                    self.sse_listening = true;
                    let sse_url = self.url.clone();
                    tasks.push(off_thread_task(
                        move || client::wait_next_sse_event(&sse_url),
                        Message::SseEventArrived,
                    ));
                }
                Task::batch(tasks)
            }
            Message::SnapshotLoaded(snap) => {
                self.loading = false;
                self.gauges.set_targets(&snap.machines);
                self.snapshot = snap;
                Task::none()
            }
            Message::SseEventArrived(res) => {
                self.sse_listening = false;
                match res {
                    Ok(_) => {
                        self.sse_live = true;
                        let mut tasks = Vec::new();
                        if !self.loading {
                            self.loading = true;
                            let url = self.url.clone();
                            tasks.push(off_thread_task(
                                move || client::fetch_snapshot(&url),
                                Message::SnapshotLoaded,
                            ));
                        }
                        if self.url.starts_with("https://") {
                            self.sse_listening = true;
                            let sse_url = self.url.clone();
                            tasks.push(off_thread_task(
                                move || client::wait_next_sse_event(&sse_url),
                                Message::SseEventArrived,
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
                        "f" | "F" => return text_input::focus(filter_input_id()),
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
                self.url = next_url;
                self.pending = None;
                self.sse_live = false;
                self.sse_listening = false;
                self.loading = true;
                let url = self.url.clone();
                let mut tasks = vec![off_thread_task(
                    move || client::fetch_snapshot(&url),
                    Message::SnapshotLoaded,
                )];
                if self.url.starts_with("https://") {
                    self.sse_listening = true;
                    let sse_url = self.url.clone();
                    tasks.push(off_thread_task(
                        move || client::wait_next_sse_event(&sse_url),
                        Message::SseEventArrived,
                    ));
                }
                Task::batch(tasks)
            }
            Message::ToggleTheme => {
                self.dark_mode = !self.dark_mode;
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
            Message::RequestMutation(mutation) => {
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
                off_thread_task(
                    move || client::execute_mutation(&url, &mutation),
                    Message::MutationFinished,
                )
            }
            Message::MutationFinished(res) => match res {
                Ok(msg) => {
                    self.notice = Some(msg);
                    self.loading = true;
                    let url = self.url.clone();
                    off_thread_task(
                        move || client::fetch_snapshot(&url),
                        Message::SnapshotLoaded,
                    )
                }
                Err(err) => {
                    self.notice = Some(format!("Action failed: {err}"));
                    Task::none()
                }
            },
            Message::CapturePane(machine, pane_id) => {
                let url = self.url.clone();
                self.notice = Some(format!("Capturing {machine}:{pane_id}..."));
                off_thread_task(
                    move || client::capture_pane(&url, &machine, &pane_id),
                    Message::PaneCaptured,
                )
            }
            Message::PaneCaptured(res) => {
                match res {
                    Ok(cap) => {
                        self.notice = Some(format!("Captured {}", cap.label));
                        self.pane_capture = Some(cap);
                    }
                    Err(err) => {
                        self.notice = Some(format!("Capture failed: {err}"));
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
                let payload = self.egglog_editor.text();
                self.notice = Some("Verifying via /api/verify/egglog...".to_owned());
                off_thread_task(
                    move || client::verify_egglog(&payload),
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
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let mut root = column![
            self.view_topbar(),
            horizontal_rule(1),
            self.view_tabs(),
            horizontal_rule(1),
        ]
        .spacing(8)
        .padding([10, 14]);

        if let Some(pending) = &self.pending {
            root = root.push(
                container(
                    row![
                        text(pending.summary()).size(13),
                        horizontal_space(),
                        button(text("Confirm").size(12))
                            .style(button::danger)
                            .padding([4, 10])
                            .on_press(Message::ConfirmMutation),
                        button(text("Esc").size(12))
                            .style(button::secondary)
                            .padding([4, 8])
                            .on_press(Message::CancelMutation),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .width(Length::Fill)
                .style(container::bordered_box),
            );
        }

        if let Some(err) = &self.snapshot.error {
            root = root.push(text(format!("ERR  {err}")).size(12));
        } else if let Some(notice) = &self.notice {
            root = root.push(text(notice).size(12));
        }

        let body: Element<'_, Message> = match self.tab {
            CockpitTab::Machines => self.view_machines(),
            CockpitTab::Claims => self.view_claims(),
            CockpitTab::Work => self.view_work(),
            CockpitTab::Panes => self.view_panes(),
            CockpitTab::Egglog => self.view_egglog(),
        };

        let cadence = if self.gauges.is_animating() {
            format!("{:.0} fps", self.fps_estimate.round())
        } else {
            "idle 0%".to_owned()
        };
        let footer = row![
            text("Ctrl+1..5 views · Ctrl+F filter · Ctrl+R refresh · Ctrl+D theme · Esc cancel")
                .size(11),
            horizontal_space(),
            text(cadence).font(iced::Font::MONOSPACE).size(11),
        ]
        .align_y(Alignment::Center);

        root.push(scrollable(body).height(Length::Fill))
            .push(horizontal_rule(1))
            .push(footer)
            .into()
    }

    fn view_topbar(&self) -> Element<'_, Message> {
        let now_ms = client::unix_now_ms();
        let fresh = match check_freshness(self.snapshot.observed_at_ms, now_ms) {
            Ok(age_ms) => format!("{}s", age_ms / 1_000),
            Err(_) => "STALE".to_owned(),
        };
        let stream = if self.sse_live { "SSE" } else { "2s" };
        let is_paused = self.snapshot.dispatch_state == "paused";
        let other_url = if self.url == DEFAULT_LOCAL_URL {
            DEFAULT_REMOTE_URL
        } else {
            DEFAULT_LOCAL_URL
        };
        let endpoint_short = if self.url == DEFAULT_LOCAL_URL {
            "local"
        } else {
            "kiln.blr.dev"
        };

        row![
            text("KILN").font(iced::Font::MONOSPACE).size(15),
            Space::with_width(8),
            text(format!(
                "{endpoint_short} · {} · {stream} · {fresh}",
                self.snapshot.dispatch_state.to_uppercase()
            ))
            .font(iced::Font::MONOSPACE)
            .size(12),
            horizontal_space(),
            button(text(if is_paused { "Resume" } else { "Pause" }).size(12))
                .style(if is_paused {
                    button::primary
                } else {
                    button::secondary
                })
                .padding([4, 10])
                .on_press(Message::RequestMutation(PendingMutation::DispatchPause {
                    pause: !is_paused,
                })),
            button(
                text(if self.url == DEFAULT_LOCAL_URL {
                    "Remote"
                } else {
                    "Local"
                })
                .size(12)
            )
            .style(button::secondary)
            .padding([4, 8])
            .on_press(Message::SwitchEndpoint(other_url.to_owned())),
            button(text(if self.loading { "…" } else { "Sync" }).size(12))
                .style(button::secondary)
                .padding([4, 8])
                .on_press(Message::RefreshNow),
            button(text(if self.dark_mode { "Light" } else { "Dark" }).size(12))
                .style(button::secondary)
                .padding([4, 8])
                .on_press(Message::ToggleTheme),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    }

    fn view_tabs(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(4);
        for (idx, tab) in CockpitTab::ALL.iter().enumerate() {
            let count = match tab {
                CockpitTab::Machines => format!(" {}", self.snapshot.machines.len()),
                CockpitTab::Claims => format!(" {}", self.snapshot.claims.len()),
                CockpitTab::Work => format!(" {}", self.snapshot.work.len()),
                CockpitTab::Panes => format!(
                    " {}/{}",
                    self.snapshot.attempts.len(),
                    self.snapshot.panes.len()
                ),
                CockpitTab::Egglog => String::new(),
            };
            tabs = tabs.push(
                button(text(format!("{} {}{count}", idx + 1, tab.label())).size(12))
                    .style(if self.tab == *tab {
                        button::primary
                    } else {
                        button::text
                    })
                    .padding([4, 8])
                    .on_press(Message::SelectTab(*tab)),
            );
        }

        row![
            tabs,
            horizontal_space(),
            text_input("Filter…", &self.filter)
                .id(filter_input_id())
                .on_input(Message::FilterChanged)
                .width(Length::Fixed(200.0))
                .padding([4, 8])
                .size(12),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    fn view_machines(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(10);
        let mut count = 0usize;
        for m in &self.snapshot.machines {
            if !matches_filter(&self.filter, &m.name) && !matches_filter(&self.filter, &m.health) {
                continue;
            }
            count += 1;
            let state = if m.draining {
                "DRAINING"
            } else if m.overloaded {
                "OVERLOADED"
            } else {
                m.health.as_str()
            };

            let mut item = column![
                row![
                    text(&m.name).font(iced::Font::MONOSPACE).size(14),
                    Space::with_width(10),
                    text(state.to_uppercase())
                        .font(iced::Font::MONOSPACE)
                        .size(11),
                    Space::with_width(10),
                    text(format!("slots {}/{}", m.free_slots, m.cap_slots))
                        .font(iced::Font::MONOSPACE)
                        .size(11),
                    horizontal_space(),
                    button(text(if m.draining { "Undrain" } else { "Drain" }).size(11))
                        .style(if m.draining {
                            button::primary
                        } else {
                            button::secondary
                        })
                        .padding([3, 8])
                        .on_press(Message::RequestMutation(PendingMutation::DrainMachine {
                            machine: m.name.clone(),
                            draining: !m.draining,
                        })),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(6);

            if let (Some(cpu), Some(mem)) = (m.cpu_pct, m.mem_pct) {
                let smooth_cpu = self.gauges.display(&m.name, "cpu", cpu);
                let smooth_mem = self.gauges.display(&m.name, "mem", mem);
                let mut meters = row![
                    column![
                        text(format!("CPU {:>3.0}%", smooth_cpu))
                            .font(iced::Font::MONOSPACE)
                            .size(11),
                        progress_bar(0.0..=100.0, smooth_cpu).height(6),
                    ]
                    .spacing(3)
                    .width(Length::FillPortion(1)),
                    column![
                        text(format!("RAM {:>3.0}%", smooth_mem))
                            .font(iced::Font::MONOSPACE)
                            .size(11),
                        progress_bar(0.0..=100.0, smooth_mem).height(6),
                    ]
                    .spacing(3)
                    .width(Length::FillPortion(1)),
                ]
                .spacing(16);
                if let Some(gpu) = m.gpu_pct {
                    let smooth_gpu = self.gauges.display(&m.name, "gpu", gpu);
                    meters = meters.push(
                        column![
                            text(format!("GPU {:>3.0}%", smooth_gpu))
                                .font(iced::Font::MONOSPACE)
                                .size(11),
                            progress_bar(0.0..=100.0, smooth_gpu).height(6),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    );
                }
                item = item.push(meters);
            } else {
                item = item.push(text("no pressure sample").size(11));
            }

            list = list.push(item).push(horizontal_rule(1));
        }
        if count == 0 {
            list = list.push(text("No matching hosts.").size(13));
        }
        list.into()
    }

    fn view_claims(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(6);
        let mut count = 0usize;
        for c in &self.snapshot.claims {
            if !matches_filter(&self.filter, &c.scope)
                && !matches_filter(&self.filter, &c.holder)
                && !matches_filter(&self.filter, &c.purpose)
            {
                continue;
            }
            count += 1;
            list = list
                .push(
                    row![
                        column![
                            text(format!("{}  #{}", c.scope, c.fence))
                                .font(iced::Font::MONOSPACE)
                                .size(13),
                            text(format!("{} — {}", c.holder, c.purpose)).size(11),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text("+30m").size(11))
                            .style(button::secondary)
                            .padding([3, 8])
                            .on_press(Message::RequestMutation(PendingMutation::RenewClaim {
                                identity: c.identity.clone(),
                                fence: c.fence,
                                scope: c.scope.clone(),
                            })),
                        button(text("Release").size(11))
                            .style(button::danger)
                            .padding([3, 8])
                            .on_press(Message::RequestMutation(PendingMutation::ReleaseClaim {
                                identity: c.identity.clone(),
                                fence: c.fence,
                                scope: c.scope.clone(),
                            })),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .push(horizontal_rule(1));
        }
        if count == 0 {
            list = list.push(text("No matching claims.").size(13));
        }
        list.into()
    }

    fn view_work(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(5);
        let mut count = 0usize;
        for w in &self.snapshot.work {
            if !matches_filter(&self.filter, &w.repository)
                && !matches_filter(&self.filter, &w.title)
            {
                continue;
            }
            count += 1;
            let status = if w.blocked {
                "BLK"
            } else if w.interactive {
                "INT"
            } else {
                "RDY"
            };
            list = list
                .push(
                    row![
                        text(format!("p{:<2} {status}", w.priority))
                            .font(iced::Font::MONOSPACE)
                            .size(12),
                        Space::with_width(10),
                        text(&w.repository).font(iced::Font::MONOSPACE).size(12),
                        Space::with_width(10),
                        text(&w.title).size(12),
                    ]
                    .align_y(Alignment::Center),
                )
                .push(horizontal_rule(1));
        }
        if count == 0 {
            list = list.push(text("No matching queued work.").size(13));
        }
        list.into()
    }

    fn view_panes(&self) -> Element<'_, Message> {
        let mut col = column![
            row![
                text("Nudge").size(12),
                text_input("Prompt message…", &self.nudge_text)
                    .on_input(Message::NudgeChanged)
                    .width(Length::Fill)
                    .padding([4, 8])
                    .size(12),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        for a in &self.snapshot.attempts {
            if !matches_filter(&self.filter, &a.repository)
                && !matches_filter(&self.filter, &a.machine)
                && !matches_filter(&self.filter, &a.agent_name)
            {
                continue;
            }
            let nudge = self.nudge_text.clone();
            col = col
                .push(
                    row![
                        column![
                            text(format!(
                                "{}  {}@{}  {}  #{}",
                                a.agent_name, a.kind, a.machine, a.phase, a.fence
                            ))
                            .font(iced::Font::MONOSPACE)
                            .size(12),
                            text(&a.repository).size(11),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text("Prompt").size(11))
                            .style(button::primary)
                            .padding([3, 8])
                            .on_press(Message::RequestMutation(PendingMutation::PromptAttempt {
                                attempt_id: a.attempt_id.clone(),
                                agent_name: a.agent_name.clone(),
                                message: nudge,
                            })),
                        button(text("Interrupt").size(11))
                            .style(button::danger)
                            .padding([3, 8])
                            .on_press(Message::RequestMutation(
                                PendingMutation::InterruptAttempt {
                                    attempt_id: a.attempt_id.clone(),
                                    agent_name: a.agent_name.clone(),
                                }
                            )),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .push(horizontal_rule(1));
        }

        for p in &self.snapshot.panes {
            if !matches_filter(&self.filter, &p.machine)
                && !matches_filter(&self.filter, &p.pane_id)
                && !matches_filter(&self.filter, &p.title)
            {
                continue;
            }
            col = col
                .push(
                    row![
                        column![
                            text(format!("{}:{}", p.machine, p.pane_id))
                                .font(iced::Font::MONOSPACE)
                                .size(12),
                            text(format!("{} — {}", p.command, p.title)).size(11),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text("Capture").size(11))
                            .style(button::secondary)
                            .padding([3, 8])
                            .on_press(Message::CapturePane(p.machine.clone(), p.pane_id.clone())),
                    ]
                    .align_y(Alignment::Center),
                )
                .push(horizontal_rule(1));
        }

        if let Some(cap) = &self.pane_capture {
            let mut preview =
                column![text(&cap.label).font(iced::Font::MONOSPACE).size(12)].spacing(4);
            if let Some(osc) = &cap.osc_summary {
                preview = preview.push(text(osc).font(iced::Font::MONOSPACE).size(11));
            }
            let tail: String = cap
                .text
                .lines()
                .rev()
                .take(16)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|line| line.chars().filter(|c| !c.is_control()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            preview = preview.push(text(tail).font(iced::Font::MONOSPACE).size(11));
            col = col.push(
                container(preview)
                    .padding(10)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }
        col.into()
    }

    fn view_egglog(&self) -> Element<'_, Message> {
        let controls = row![
            button(text("Remote Proof").size(12))
                .style(button::primary)
                .padding([4, 10])
                .on_press(Message::RunEgglogRemote),
            button(text("Offline Check").size(12))
                .style(button::secondary)
                .padding([4, 10])
                .on_press(Message::RunEgglogOffline),
            button(text("Workflow").size(12))
                .style(button::text)
                .padding([4, 8])
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_WORKFLOW)),
            button(text("Merge").size(12))
                .style(button::text)
                .padding([4, 8])
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_MERGE)),
        ]
        .spacing(6);

        let editor = text_editor(&self.egglog_editor)
            .on_action(Message::EgglogEdited)
            .font(iced::Font::MONOSPACE)
            .height(Length::Fixed(210.0));

        let mut col = column![controls, editor].spacing(8);

        if let Some(out) = &self.egglog_output {
            col = col.push(
                container(text(out).font(iced::Font::MONOSPACE).size(11))
                    .padding(10)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }
        col.into()
    }
}
