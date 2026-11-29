//! Native Rust `iced` desktop GUI Steering Cockpit for Kiln Factory.
//!
//! Thin Elm-style shell over `core` and `client`. Supports Wayland & X11 via
//! `tiny-skia` software rendering, plus `--once` headless smoke mode.

mod client;
mod core;

use std::time::Duration;

use iced::widget::{
    Space, button, column, container, horizontal_space, progress_bar, row, scrollable, text,
    text_editor, text_input,
};
use iced::{Alignment, Color, Element, Length, Subscription, Task, Theme};

use crate::client::PaneCaptureResult;
use crate::core::{
    CockpitSnapshot, CockpitTab, DEFAULT_LOCAL_URL, DEFAULT_REMOTE_URL, PendingMutation,
    SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW, check_freshness, format_plain_snapshot,
    matches_filter,
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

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
                     Native iced desktop GUI Steering Cockpit for Kiln Factory."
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
        .window_size((1180.0, 760.0))
        .run_with(move || CockpitApp::new(initial_url))
}

struct CockpitApp {
    url: String,
    tab: CockpitTab,
    dark_mode: bool,
    filter: String,
    snapshot: CockpitSnapshot,
    pending: Option<PendingMutation>,
    notice: Option<String>,
    loading: bool,
    pane_capture: Option<PaneCaptureResult>,
    egglog_editor: text_editor::Content,
    egglog_output: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    RefreshNow,
    SnapshotLoaded(CockpitSnapshot),
    SelectTab(CockpitTab),
    SwitchEndpoint(String),
    ToggleTheme,
    FilterChanged(String),
    RequestMutation(PendingMutation),
    ConfirmMutation,
    CancelMutation,
    MutationFinished(Result<String, String>),
    CapturePane(String, String),
    PaneCaptured(Result<PaneCaptureResult, String>),
    EgglogEdited(text_editor::Action),
    LoadEgglogSample(&'static str),
    RunEgglogVerify,
    EgglogFinished(Result<String, String>),
}

impl CockpitApp {
    fn new(url: String) -> (Self, Task<Message>) {
        let initial_url = url.clone();
        let app = Self {
            url,
            tab: CockpitTab::Machines,
            dark_mode: false,
            filter: String::new(),
            snapshot: CockpitSnapshot {
                dispatch_state: "connecting".to_owned(),
                ..CockpitSnapshot::default()
            },
            pending: None,
            notice: None,
            loading: true,
            pane_capture: None,
            egglog_editor: text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW),
            egglog_output: None,
        };
        let task = Task::perform(
            async move { client::fetch_snapshot(&initial_url) },
            Message::SnapshotLoaded,
        );
        (app, task)
    }

    fn title(&self) -> String {
        format!(
            "Kiln Factory Steering Cockpit — {} ({})",
            self.tab.label(),
            self.url
        )
    }

    fn theme(&self) -> Theme {
        if self.dark_mode {
            Theme::custom(
                "Kiln Mission Dark".to_owned(),
                iced::theme::Palette {
                    background: Color::from_rgb(0.07, 0.08, 0.09),
                    text: Color::from_rgb(0.93, 0.93, 0.91),
                    primary: Color::from_rgb(0.24, 0.56, 0.95),
                    success: Color::from_rgb(0.18, 0.72, 0.44),
                    danger: Color::from_rgb(0.86, 0.28, 0.24),
                },
            )
        } else {
            // NASA-1975 Kiln Instrument Paper Palette (matches identity.css)
            Theme::custom(
                "Kiln NASA-1975".to_owned(),
                iced::theme::Palette {
                    background: Color::from_rgb(0.957, 0.953, 0.933),
                    text: Color::from_rgb(0.078, 0.078, 0.075),
                    primary: Color::from_rgb(0.043, 0.341, 0.816),
                    success: Color::from_rgb(0.106, 0.498, 0.294),
                    danger: Color::from_rgb(0.769, 0.169, 0.110),
                },
            )
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::time::every(POLL_INTERVAL).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick | Message::RefreshNow => {
                if self.loading {
                    return Task::none();
                }
                self.loading = true;
                let url = self.url.clone();
                Task::perform(
                    async move { client::fetch_snapshot(&url) },
                    Message::SnapshotLoaded,
                )
            }
            Message::SnapshotLoaded(snap) => {
                self.loading = false;
                self.snapshot = snap;
                Task::none()
            }
            Message::SelectTab(tab) => {
                self.tab = tab;
                Task::none()
            }
            Message::SwitchEndpoint(next_url) => {
                self.url = next_url;
                self.pending = None;
                self.notice = Some(format!("Switched endpoint to {}", self.url));
                self.loading = true;
                let url = self.url.clone();
                Task::perform(
                    async move { client::fetch_snapshot(&url) },
                    Message::SnapshotLoaded,
                )
            }
            Message::ToggleTheme => {
                self.dark_mode = !self.dark_mode;
                Task::none()
            }
            Message::FilterChanged(value) => {
                self.filter = value;
                Task::none()
            }
            Message::RequestMutation(mutation) => {
                self.pending = Some(mutation);
                Task::none()
            }
            Message::CancelMutation => {
                self.pending = None;
                self.notice = Some("Operator action cancelled.".to_owned());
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
                Task::perform(
                    async move { client::execute_mutation(&url, &mutation) },
                    Message::MutationFinished,
                )
            }
            Message::MutationFinished(res) => match res {
                Ok(msg) => {
                    self.notice = Some(msg);
                    self.loading = true;
                    let url = self.url.clone();
                    Task::perform(
                        async move { client::fetch_snapshot(&url) },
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
                Task::perform(
                    async move { client::capture_pane(&url, &machine, &pane_id) },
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
            Message::RunEgglogVerify => {
                let payload = self.egglog_editor.text();
                self.notice = Some("Running Egglog formal verification...".to_owned());
                Task::perform(
                    async move { client::verify_egglog(&payload) },
                    Message::EgglogFinished,
                )
            }
            Message::EgglogFinished(res) => {
                match res {
                    Ok(receipt) => {
                        self.notice = Some("Egglog proof receipt received.".to_owned());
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
        let header = self.view_header();
        let nav = self.view_nav_and_filter();

        let mut content = column![header, nav].spacing(10).padding(16);

        if let Some(pending) = &self.pending {
            let banner = container(
                row![
                    text(format!("CONFIRM: {}", pending.summary())).size(14),
                    horizontal_space(),
                    button(text("Confirm").size(13))
                        .style(button::danger)
                        .on_press(Message::ConfirmMutation),
                    button(text("Cancel").size(13))
                        .style(button::secondary)
                        .on_press(Message::CancelMutation),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(10)
            .width(Length::Fill)
            .style(container::bordered_box);
            content = content.push(banner);
        }

        if let Some(err) = &self.snapshot.error {
            content = content.push(
                container(text(format!("COORDINATOR ERROR: {err}")).size(13))
                    .padding(10)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        } else if let Some(notice) = &self.notice {
            content = content.push(
                container(text(notice).size(13))
                    .padding(8)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }

        let body: Element<'_, Message> = match self.tab {
            CockpitTab::Machines => self.view_machines(),
            CockpitTab::Claims => self.view_claims(),
            CockpitTab::Work => self.view_work(),
            CockpitTab::Panes => self.view_panes(),
            CockpitTab::Egglog => self.view_egglog(),
        };

        content.push(scrollable(body).height(Length::Fill)).into()
    }

    fn view_header(&self) -> Element<'_, Message> {
        let now_ms = client::unix_now_ms();
        let fresh_label = match check_freshness(self.snapshot.observed_at_ms, now_ms) {
            Ok(age_ms) => format!("FRESH {}s", age_ms / 1_000),
            Err(_) => "STALE".to_owned(),
        };
        let is_paused = self.snapshot.dispatch_state == "paused";
        let dispatch_btn_label = if is_paused {
            "Resume Dispatch"
        } else {
            "Pause Dispatch"
        };
        let other_url = if self.url == DEFAULT_LOCAL_URL {
            DEFAULT_REMOTE_URL
        } else {
            DEFAULT_LOCAL_URL
        };
        let switch_label = if self.url == DEFAULT_LOCAL_URL {
            "Use kiln.blr.dev"
        } else {
            "Use 127.0.0.1:8095"
        };

        container(
            row![
                column![
                    text("KILN FACTORY STEERING COCKPIT").size(18),
                    text(format!(
                        "{}  ·  DISPATCH: {}  ·  {}  ·  {} hosts · {} claims · {} work",
                        self.url,
                        self.snapshot.dispatch_state.to_uppercase(),
                        fresh_label,
                        self.snapshot.machines.len(),
                        self.snapshot.claims.len(),
                        self.snapshot.work.len(),
                    ))
                    .size(12),
                ]
                .spacing(2),
                horizontal_space(),
                button(text(dispatch_btn_label).size(12))
                    .style(if is_paused {
                        button::primary
                    } else {
                        button::secondary
                    })
                    .on_press(Message::RequestMutation(PendingMutation::DispatchPause {
                        pause: !is_paused,
                    })),
                button(text(switch_label).size(12))
                    .style(button::secondary)
                    .on_press(Message::SwitchEndpoint(other_url.to_owned())),
                button(text(if self.loading { "..." } else { "Refresh" }).size(12))
                    .style(button::secondary)
                    .on_press(Message::RefreshNow),
                button(text(if self.dark_mode { "Light" } else { "Dark" }).size(12))
                    .style(button::secondary)
                    .on_press(Message::ToggleTheme),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(12)
        .width(Length::Fill)
        .style(container::bordered_box)
        .into()
    }

    fn view_nav_and_filter(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(6);
        for tab in CockpitTab::ALL {
            let count = match tab {
                CockpitTab::Machines => format!(" ({})", self.snapshot.machines.len()),
                CockpitTab::Claims => format!(" ({})", self.snapshot.claims.len()),
                CockpitTab::Work => format!(" ({})", self.snapshot.work.len()),
                CockpitTab::Panes => format!(" ({})", self.snapshot.panes.len()),
                CockpitTab::Egglog => String::new(),
            };
            let btn = button(text(format!("{}{count}", tab.label())).size(13))
                .style(if self.tab == tab {
                    button::primary
                } else {
                    button::secondary
                })
                .on_press(Message::SelectTab(tab));
            tabs = tabs.push(btn);
        }

        row![
            tabs,
            horizontal_space(),
            text_input("Filter hosts, claims, repos...", &self.filter)
                .on_input(Message::FilterChanged)
                .width(Length::Fixed(260.0))
                .size(13),
        ]
        .spacing(12)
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
            let state_text = if m.draining {
                "DRAINING".to_owned()
            } else if m.overloaded {
                format!("{} · OVERLOADED", m.health.to_uppercase())
            } else {
                m.health.to_uppercase()
            };
            let drain_label = if m.draining { "Undrain" } else { "Drain" };

            let mut card_col = column![
                row![
                    text(&m.name).size(16),
                    Space::with_width(10),
                    text(state_text).size(12),
                    Space::with_width(10),
                    text(format!("Slots: {}/{} free", m.free_slots, m.cap_slots)).size(12),
                    horizontal_space(),
                    button(text(drain_label).size(12))
                        .style(if m.draining {
                            button::primary
                        } else {
                            button::secondary
                        })
                        .on_press(Message::RequestMutation(PendingMutation::DrainMachine {
                            machine: m.name.clone(),
                            draining: !m.draining,
                        })),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(8);

            if let (Some(cpu), Some(mem)) = (m.cpu_pct, m.mem_pct) {
                let mut meters = row![
                    column![
                        text(format!("CPU {cpu}%")).size(12),
                        progress_bar(0.0..=100.0, cpu as f32).height(10),
                    ]
                    .spacing(3)
                    .width(Length::FillPortion(1)),
                    column![
                        text(format!("RAM {mem}%")).size(12),
                        progress_bar(0.0..=100.0, mem as f32).height(10),
                    ]
                    .spacing(3)
                    .width(Length::FillPortion(1)),
                ]
                .spacing(16);
                if let Some(gpu) = m.gpu_pct {
                    meters = meters.push(
                        column![
                            text(format!("GPU {gpu}%")).size(12),
                            progress_bar(0.0..=100.0, gpu as f32).height(10),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    );
                }
                card_col = card_col.push(meters);
            } else {
                card_col = card_col.push(text("No live pressure sample reported.").size(12));
            }

            list = list.push(
                container(card_col)
                    .padding(12)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }
        if count == 0 {
            list = list.push(text("No matching enrolled machines.").size(14));
        }
        list.into()
    }

    fn view_claims(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(8);
        let mut count = 0usize;
        for c in &self.snapshot.claims {
            if !matches_filter(&self.filter, &c.scope)
                && !matches_filter(&self.filter, &c.holder)
                && !matches_filter(&self.filter, &c.purpose)
            {
                continue;
            }
            count += 1;
            let card = container(
                row![
                    column![
                        text(format!("{}  ·  fence {}", c.scope, c.fence)).size(14),
                        text(format!("{} — {}", c.holder, c.purpose)).size(12),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button(text("Renew +30m").size(12))
                        .style(button::secondary)
                        .on_press(Message::RequestMutation(PendingMutation::RenewClaim {
                            identity: c.identity.clone(),
                            fence: c.fence,
                            scope: c.scope.clone(),
                        })),
                    button(text("Release").size(12))
                        .style(button::danger)
                        .on_press(Message::RequestMutation(PendingMutation::ReleaseClaim {
                            identity: c.identity.clone(),
                            fence: c.fence,
                            scope: c.scope.clone(),
                        })),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(10)
            .width(Length::Fill)
            .style(container::bordered_box);
            list = list.push(card);
        }
        if count == 0 {
            list = list.push(text("No matching fleet claims.").size(14));
        }
        list.into()
    }

    fn view_work(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(6);
        let mut count = 0usize;
        for w in &self.snapshot.work {
            if !matches_filter(&self.filter, &w.repository)
                && !matches_filter(&self.filter, &w.title)
            {
                continue;
            }
            count += 1;
            let status = if w.blocked {
                "BLOCKED"
            } else if w.interactive {
                "INTERACTIVE"
            } else {
                "READY"
            };
            list = list.push(
                container(
                    row![
                        text(format!("p{:<2}", w.priority)).size(13),
                        Space::with_width(8),
                        text(status).size(12),
                        Space::with_width(12),
                        text(&w.repository).size(13),
                        Space::with_width(12),
                        text(&w.title).size(13),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(8)
                .width(Length::Fill)
                .style(container::bordered_box),
            );
        }
        if count == 0 {
            list = list.push(text("No matching work items in queue.").size(14));
        }
        list.into()
    }

    fn view_panes(&self) -> Element<'_, Message> {
        let mut col = column![].spacing(10);
        let mut count = 0usize;
        for p in &self.snapshot.panes {
            if !matches_filter(&self.filter, &p.machine)
                && !matches_filter(&self.filter, &p.pane_id)
                && !matches_filter(&self.filter, &p.title)
                && !matches_filter(&self.filter, &p.command)
            {
                continue;
            }
            count += 1;
            col = col.push(
                container(
                    row![
                        column![
                            text(format!("{}  ·  {}", p.machine, p.pane_id)).size(14),
                            text(format!("{} — {}", p.command, p.title)).size(12),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text("Capture & Parse OSC 7501").size(12))
                            .style(button::primary)
                            .on_press(Message::CapturePane(p.machine.clone(), p.pane_id.clone())),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(10)
                .width(Length::Fill)
                .style(container::bordered_box),
            );
        }
        if count == 0 {
            col = col.push(text("No active Herdr panes reported in kiln session.").size(14));
        }

        if let Some(cap) = &self.pane_capture {
            let mut preview =
                column![text(format!("CAPTURED PANE: {}", cap.label)).size(14)].spacing(6);
            if let Some(osc) = &cap.osc_summary {
                preview = preview.push(text(osc).size(13));
            }
            let tail: String = cap
                .text
                .lines()
                .rev()
                .take(18)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|line| line.chars().filter(|c| !c.is_control()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            preview = preview.push(text(tail).font(iced::Font::MONOSPACE).size(12));
            col = col.push(
                container(preview)
                    .padding(12)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }
        col.into()
    }

    fn view_egglog(&self) -> Element<'_, Message> {
        let controls = row![
            button(text("Run Formal Proof (POST /api/verify/egglog)").size(13))
                .style(button::primary)
                .on_press(Message::RunEgglogVerify),
            button(text("Load Workflow Equivalence Sample").size(12))
                .style(button::secondary)
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_WORKFLOW)),
            button(text("Load 4-Version Merge Sample").size(12))
                .style(button::secondary)
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_MERGE)),
        ]
        .spacing(8);

        let editor = text_editor(&self.egglog_editor)
            .on_action(Message::EgglogEdited)
            .font(iced::Font::MONOSPACE)
            .height(Length::Fixed(220.0));

        let mut col = column![
            text("EGGLOG FORMAL PROOF RUNNER (WORKFLOW EQUIVALENCE & 4-VERSION MERGE)").size(14),
            controls,
            editor,
        ]
        .spacing(10);

        if let Some(out) = &self.egglog_output {
            col = col.push(
                container(text(out).font(iced::Font::MONOSPACE).size(12))
                    .padding(12)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }
        col.into()
    }
}
