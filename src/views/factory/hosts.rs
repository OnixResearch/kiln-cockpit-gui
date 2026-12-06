//! Compact horizontal live Host & Slurm Telemetry Strip with 60s CPU/RAM sparklines.

const DESKTOP_HOST_STRIP_COLS: usize = 3;
const HOST_STRIP_BREAKPOINTS: (f32, f32) = (960.0, 1220.0);
const TELEMETRY_WARN_PCT: u64 = 65;
const TELEMETRY_ERR_PCT: u64 = 85;
const MINI_BAR_WIDTH: f32 = 34.0;
const MINI_BAR_HEIGHT: f32 = 6.0;
const GPU_BAR_WIDTH: f32 = 40.0;
const GPU_BAR_HEIGHT: f32 = 7.0;

impl crate::shell::CockpitApp {
    pub(super) fn render_host_strip(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let now_ms = crate::client::unix_now_ms();
        let auth = self.caller_auth_context();

        let narrow = self.build_host_strip_grid(p, &auth, now_ms, 1);
        let medium = self.build_host_strip_grid(p, &auth, now_ms, DESKTOP_HOST_STRIP_COLS);
        let wide = self.build_host_strip_grid(p, &auth, now_ms, DESKTOP_HOST_STRIP_COLS);

        iced::widget::container(crate::views::width_switch(
            [narrow, medium, wide],
            HOST_STRIP_BREAKPOINTS,
        ))
        .padding([5, 8])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
    }

    fn build_host_strip_grid<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        auth: &crate::core::CallerAuthContext<'_>,
        now_ms: u64,
        cols: usize,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut cards: Vec<iced::Element<'a, crate::shell::Message>> =
            Vec::with_capacity(self.snapshot.machines.len() + 1);

        for machine in &self.snapshot.machines {
            cards.push(self.render_host_tile(p, machine, auth, now_ms));
        }
        if let Some(slurm) = &self.snapshot.slurm_status {
            cards.push(render_slurm_tile(p, slurm));
        }
        if cards.is_empty() {
            return iced::widget::text("No enrolled hosts yet.")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .into();
        }
        if cols <= 1 {
            return iced::widget::Column::with_children(cards)
                .spacing(4)
                .width(iced::Length::Fill)
                .into();
        }

        let mut rows: Vec<iced::Element<'a, crate::shell::Message>> = Vec::new();
        let mut current_row: Vec<iced::Element<'a, crate::shell::Message>> =
            Vec::with_capacity(cols);
        for card in cards {
            current_row.push(
                iced::widget::container(card)
                    .width(iced::Length::FillPortion(1))
                    .into(),
            );
            if current_row.len() == cols {
                rows.push(
                    iced::widget::Row::with_children(std::mem::take(&mut current_row))
                        .spacing(6)
                        .width(iced::Length::Fill)
                        .into(),
                );
            }
        }
        if !current_row.is_empty() {
            rows.push(
                iced::widget::Row::with_children(current_row)
                    .spacing(6)
                    .width(iced::Length::Fill)
                    .into(),
            );
        }

        iced::widget::Column::with_children(rows)
            .spacing(6)
            .width(iced::Length::Fill)
            .into()
    }

    fn render_host_tile<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
        now_ms: u64,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_selected = matches!(
            &self.hud.deck_focus,
            Some(crate::core::factory::DeckFocus::Machine(name)) if name == &machine.name
        );
        let panes_on_host = self
            .snapshot
            .panes
            .iter()
            .filter(|pane| pane.machine.eq_ignore_ascii_case(&machine.name))
            .count();
        let pulse_host = self.snapshot.host_pulse(&machine.name);
        let dot_color = host_status_color(p, machine);
        let is_pulse_synced = pulse_host.is_some_and(crate::core::HostPulseSummary::is_synced);
        let (drift_label, is_drifted) = if is_pulse_synced {
            ("SYNCED".to_owned(), false)
        } else {
            (
                format_drift_badge(machine, &self.hud.telemetry, now_ms),
                machine
                    .drift_state
                    .as_deref()
                    .is_some_and(|d| d.eq_ignore_ascii_case("drifted")),
            )
        };
        let cpu_pts = self.hud.telemetry.cpu_series(&machine.name);
        let mem_pts = self.hud.telemetry.mem_series(&machine.name);
        let cpu_val = machine.cpu_pct.map_or_else(|| "—".to_owned(), |v| format!("{v}%"));
        let mem_val = machine.mem_pct.map_or_else(|| "—".to_owned(), |v| format!("{v}%"));
        let cpu_pct = machine.cpu_pct.unwrap_or(0).min(100);
        let mem_pct = machine.mem_pct.unwrap_or(0).min(100);
        let cpu_f = u16::try_from(cpu_pct).map_or(0.0, f32::from);
        let mem_f = u16::try_from(mem_pct).map_or(0.0, f32::from);
        let cpu_color = telemetry_threshold_color(p, machine.cpu_pct);
        let mem_color = telemetry_threshold_color(p, machine.mem_pct);
        let is_paused = machine.pause_reason.is_some();
        let unavail: std::collections::BTreeSet<String> = self
            .snapshot
            .machines
            .iter()
            .filter(|m| !m.health.eq_ignore_ascii_case("available"))
            .map(|m| m.name.clone())
            .collect();

        let pause_msg = if is_paused {
            let is_deg = crate::core::machine_is_degraded(machine);
            crate::core::prove_machine_resume(auth, &machine.name, is_deg)
                .ok()
                .map(|witness| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::ResumeMachine { witness },
                    )
                })
        } else {
            crate::core::prove_machine_pause(auth, &machine.name, &[], &unavail)
                .ok()
                .map(|witness| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::PauseMachine {
                            witness,
                            reason: "command deck pause".to_owned(),
                        },
                    )
                })
        };

        let mut header_items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(8);
        header_items.push(
            iced::widget::row![
                crate::theme::status_dot(dot_color, 7.0),
                iced::widget::button(
                    iced::widget::text(&machine.name)
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(if is_selected { crate::theme::BRAND_RED } else { p.foreground })
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .padding([0, 2])
                .style(crate::theme::ghost_button_style(p))
                .on_press(crate::shell::Message::Ui(
                    crate::shell::UiMsg::DeckSelect(crate::core::factory::DeckFocus::Machine(
                        machine.name.clone(),
                    )),
                )),
            ]
            .spacing(5)
            .align_y(iced::Alignment::Center)
            .into(),
        );
        if let Some(hp) = pulse_host {
            header_items.push(crate::views::signal_badge(
                p,
                hp.agents_tone(),
                hp.format_agents_badge(),
            ));
            if let Some(sessions_badge) = hp.format_sessions_badge() {
                header_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    sessions_badge,
                ));
            }
            header_items.push(
                iced::widget::text(format!("{} · {panes_on_host}P", hp.format_vms_badge()))
                    .font(crate::views::FONT_MONO)
                    .size(9)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
            let (cas_label, cas_tone) = hp.cas_badge();
            header_items.push(crate::views::signal_badge(p, cas_tone, cas_label.to_owned()));
        } else {
            header_items.push(
                iced::widget::text(format!(
                    "{}/{} SLOTS · {}P",
                    machine.free_slots, machine.cap_slots, panes_on_host
                ))
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
            );
        }
        let drift_tone = if is_drifted {
            crate::theme::SignalTone::Warning
        } else {
            crate::theme::SignalTone::Success
        };
        header_items.push(crate::views::signal_badge(p, drift_tone, drift_label));
        header_items.push(
            iced::widget::button(
                iced::widget::text(if is_paused { "RES" } else { "PAUSE" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(move |t: &iced::Theme, s: iced::widget::button::Status| {
                if is_paused {
                    crate::theme::primary_button_style(p)(t, s)
                } else {
                    crate::theme::danger_button_style(p)(t, s)
                }
            })
            .padding([4, 7])
            .on_press_maybe(pause_msg)
            .into(),
        );
        let header = crate::views::wrap_row(header_items)
            .spacing(6.0)
            .line_spacing(4.0);

        let cpu_group = iced::widget::row![
            iced::widget::text("CPU")
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            crate::views::chrome::render_sparkline(p, cpu_pts, cpu_f, 38.0, 12.0),
            iced::widget::progress_bar(0.0..=100.0, cpu_f)
                .style(telemetry_bar_style(p, cpu_pct))
                .width(iced::Length::Fixed(MINI_BAR_WIDTH))
                .height(iced::Length::Fixed(MINI_BAR_HEIGHT)),
            iced::widget::text(cpu_val)
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .color(cpu_color)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);

        let ram_group = iced::widget::row![
            iced::widget::text("RAM")
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            crate::views::chrome::render_sparkline(p, mem_pts, mem_f, 38.0, 12.0),
            iced::widget::progress_bar(0.0..=100.0, mem_f)
                .style(telemetry_bar_style(p, mem_pct))
                .width(iced::Length::Fixed(MINI_BAR_WIDTH))
                .height(iced::Length::Fixed(MINI_BAR_HEIGHT)),
            iced::widget::text(mem_val)
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .color(mem_color)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);

        let mut spark_groups: Vec<iced::Element<'a, crate::shell::Message>> =
            vec![cpu_group.into(), ram_group.into()];
        if let Some(hp) = pulse_host
            && let Some(gpu_readout) = hp.format_gpu_vram_readout()
        {
            let gpu_pct_opt = hp.gpu_util_pct.or_else(|| hp.vram_util_pct()).map(u64::from);
            let gpu_pct = gpu_pct_opt.unwrap_or(0).min(100);
            let bar_pct = u16::try_from(gpu_pct).map_or(0.0, f32::from);
            let gpu_color = telemetry_threshold_color(p, gpu_pct_opt);
            spark_groups.push(
                iced::widget::row![
                    iced::widget::text(gpu_readout)
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(9)
                        .color(gpu_color)
                        .wrapping(iced::widget::text::Wrapping::None),
                    iced::widget::progress_bar(0.0..=100.0, bar_pct)
                        .style(telemetry_bar_style(p, gpu_pct))
                        .width(iced::Length::Fixed(GPU_BAR_WIDTH))
                        .height(iced::Length::Fixed(GPU_BAR_HEIGHT)),
                ]
                .spacing(5)
                .align_y(iced::Alignment::Center)
                .into(),
            );
        }
        let sparks = crate::views::wrap_row(spark_groups)
            .spacing(8.0)
            .line_spacing(4.0);

        iced::widget::container(iced::widget::column![header, sparks].spacing(3))
            .padding([4, 8])
            .width(iced::Length::Fill)
            .style(move |_t: &iced::Theme| iced::widget::container::Style {
                text_color: Some(p.foreground),
                background: Some(iced::Background::Color(p.secondary)),
                border: crate::theme::square_border(
                    if is_selected { crate::theme::BRAND_RED } else { p.frame },
                    if is_selected { 1.5 } else { 1.0 },
                ),
                shadow: crate::theme::no_shadow(),
            })
            .into()
    }
}

fn render_slurm_tile<'a>(
    p: crate::theme::KilnPalette,
    slurm: &'a kiln_fleet_core::wire_types::SlurmClusterStatusDto,
) -> iced::Element<'a, crate::shell::Message> {
    let total_nodes: u32 = slurm.partitions.iter().map(|pt| pt.nodes_total).sum();
    let idle_nodes: u32 = slurm.partitions.iter().map(|pt| pt.nodes_idle).sum();
    let total_cpus: u32 = slurm.partitions.iter().map(|pt| pt.cpus_total).sum();
    let idle_cpus: u32 = slurm.partitions.iter().map(|pt| pt.cpus_idle).sum();

    iced::widget::container(
        iced::widget::column![
            iced::widget::row![
                crate::theme::status_dot(p.info, 7.0),
                iced::widget::text("SLURM")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::text(format!("{} JOBS", slurm.jobs.len()))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .color(p.info)
                    .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::button(
                    iced::widget::text("OPEN")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(9)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::secondary_button_style(p))
                .padding([4, 7])
                .on_press(crate::shell::Message::SelectTab(
                    crate::core::CockpitTab::Machines,
                )),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
            iced::widget::text(format!(
                "NODES {idle_nodes}/{total_nodes} · CPUS {idle_cpus}/{total_cpus}"
            ))
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(4),
    )
    .padding([4, 8])
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}

/// Semantic utilization threshold color:
/// `< 65%` -> `p.success`, `65..=85%` -> `p.warning`, `> 85%` -> `p.danger`.
#[must_use]
pub(super) fn telemetry_threshold_color(
    p: crate::theme::KilnPalette,
    pct: Option<u64>,
) -> iced::Color {
    match pct {
        None => p.muted_foreground,
        Some(v) if v > TELEMETRY_ERR_PCT => p.danger,
        Some(v) if v >= TELEMETRY_WARN_PCT => p.warning,
        Some(_) => p.success,
    }
}

fn telemetry_bar_style(
    p: crate::theme::KilnPalette,
    pct: u64,
) -> impl Fn(&iced::Theme) -> iced::widget::progress_bar::Style {
    let fill = telemetry_threshold_color(p, Some(pct));
    move |_theme| iced::widget::progress_bar::Style {
        background: iced::Background::Color(p.muted),
        bar: iced::Background::Color(fill),
        border: crate::theme::square_border(p.border_emphasis, 1.0),
    }
}

pub(super) fn host_status_color(
    p: crate::theme::KilnPalette,
    m: &crate::core::MachineRow,
) -> iced::Color {
    if m.pause_reason.is_some() || m.draining {
        p.warning
    } else if m.overloaded || !m.health.eq_ignore_ascii_case("available") {
        p.danger
    } else {
        p.success
    }
}

fn format_drift_badge(
    m: &crate::core::MachineRow,
    telemetry: &crate::core::upgrade::TelemetryHistory,
    now_ms: u64,
) -> String {
    if m.drift_state
        .as_deref()
        .is_some_and(|d| d.eq_ignore_ascii_case("drifted"))
    {
        return match telemetry.drift_age_label(&m.name, now_ms) {
            Some(age) => format!("DRIFT {age}"),
            None => "DRIFT".to_owned(),
        };
    }
    "SYNCED".to_owned()
}
