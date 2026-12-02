//! Slurm cluster toolbar controls and partition telemetry cards.

fn poll_controls<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> [iced::Element<'a, crate::shell::Message>; 3] {
    let poll_tone = if app.slurm_live_tail {
        crate::theme::SignalTone::Success
    } else {
        crate::theme::SignalTone::Queued
    };
    let poll_label = if app.slurm_live_tail {
        "LIVE POLL 2S"
    } else {
        "POLL PAUSED"
    };
    let tail_toggle = if app.slurm_live_tail {
        "PAUSE TAIL"
    } else {
        "RESUME TAIL"
    };
    [
        crate::views::signal_badge(p, poll_tone, poll_label.to_owned()),
        iced::widget::button(
            iced::widget::text(tail_toggle)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 10])
        .on_press(crate::shell::Message::ToggleSlurmLiveTail)
        .into(),
        iced::widget::button(
            iced::widget::text("REFRESH")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 10])
        .on_press(crate::shell::Message::RefreshSlurmLive)
        .into(),
    ]
}

pub(super) fn controls_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    can_trigger_build: bool,
) -> iced::Element<'_, crate::shell::Message> {
    let submit_toggle = if app.slurm_work_submit_open {
        "HIDE SUBMIT"
    } else {
        "+ SUBMIT BATCH JOB"
    };
    let mut controls: Vec<iced::Element<'_, crate::shell::Message>> = Vec::with_capacity(5);
    controls.extend(poll_controls(app, p));
    controls.push(
        iced::widget::button(
            iced::widget::text(submit_toggle)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.slurm_work_submit_open,
        ))
        .padding([5, 10])
        .on_press_maybe(
            can_trigger_build.then_some(crate::shell::Message::ToggleSlurmWorkSubmitForm),
        )
        .into(),
    );
    if app.modules.is_enabled(crate::core::CockpitTab::Cairn) {
        controls.push(
            iced::widget::button(
                iced::widget::text("LAUNCH CAIRN DAG ->")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(crate::shell::Message::SelectTab(
                crate::core::CockpitTab::Cairn,
            ))
            .into(),
        );
    }
    iced::widget::container(
        crate::views::wrap_row(controls)
            .spacing(8.0)
            .line_spacing(6.0),
    )
    .padding([8, 12])
    .width(iced::Length::Fill)
    .into()
}

fn partition_card<'a>(
    p: crate::theme::KilnPalette,
    part: &'a kiln_fleet_core::wire_types::SlurmPartitionDto,
) -> iced::Element<'a, crate::shell::Message> {
    let tone = crate::core::classify_slurm_partition_tone(&part.state);
    let used_cpus = part.cpus_total.saturating_sub(part.cpus_idle);
    let cpu_pct = if part.cpus_total > 0 {
        (used_cpus as f32 / part.cpus_total as f32) * 100.0
    } else {
        0.0
    };
    let gpu_suffix = if part.gpus_total > 0 {
        format!(" · GPUs {}/{} idle", part.gpus_idle, part.gpus_total)
    } else {
        String::new()
    };
    let time_str = crate::core::format_slurm_max_time(part.max_time_minutes);
    iced::widget::container(
        iced::widget::column![
            iced::widget::row![
                iced::widget::text(part.name.to_uppercase())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground),
                iced::widget::horizontal_space(),
                crate::views::signal_badge(p, tone, part.state.to_uppercase()),
            ]
            .align_y(iced::Alignment::Center)
            .width(iced::Length::Fill),
            iced::widget::text(format!(
                "NODES: {} idle / {} alloc / {} total · MAX {}",
                part.nodes_idle, part.nodes_allocated, part.nodes_total, time_str
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
            iced::widget::text(format!(
                "CPUS: {} idle / {} total{}",
                part.cpus_idle, part.cpus_total, gpu_suffix
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
            crate::views::meter_block(p, "CPU ALLOC", cpu_pct),
        ]
        .spacing(5)
        .width(iced::Length::Fill),
    )
    .padding([10, 12])
    .width(iced::Length::Fixed(270.0))
    .style(crate::theme::table_head_style(p))
    .into()
}

pub(super) fn partition_cards<'a>(
    p: crate::theme::KilnPalette,
    partitions: &'a [kiln_fleet_core::wire_types::SlurmPartitionDto],
) -> Option<iced::Element<'a, crate::shell::Message>> {
    if partitions.is_empty() {
        return None;
    }
    let mut cards: Vec<iced::Element<'a, crate::shell::Message>> =
        Vec::with_capacity(partitions.len());
    for part in partitions {
        cards.push(partition_card(p, part));
    }
    Some(
        iced::widget::container(
            crate::views::wrap_row(cards)
                .spacing(10.0)
                .line_spacing(8.0),
        )
        .padding([10, 12])
        .width(iced::Length::Fill)
        .into(),
    )
}
