//! Work queue mode switcher bar and merge train summary banner.

fn active_train_row<'a>(
    p: crate::theme::KilnPalette,
    mt: &'a crate::core::MergeTrainStatusView,
) -> iced::Element<'a, crate::shell::Message> {
    let sha_label = mt.target_base_sha.as_deref().map_or_else(
        || "pending".to_owned(),
        |s| crate::core::abbreviate_id(s, 8),
    );
    let in_flight = crate::core::merge_train_in_flight_count(mt);
    let queued = mt.queue.len();
    let (status_label, status_tone) = if mt.paused {
        ("PAUSED", crate::theme::SignalTone::Warning)
    } else if mt.bisect.is_some() || mt.bisect_phase.is_some() || mt.active_batch_is_bisect {
        ("BISECT", crate::theme::SignalTone::Warning)
    } else {
        ("ACTIVE", crate::theme::SignalTone::Success)
    };
    iced::widget::row![
        iced::widget::text(format!(
            "MERGE TRAIN: {} @ {sha_label}  ·  {in_flight}+{queued}",
            mt.target_branch
        ))
        .font(crate::views::FONT_MONO_BOLD)
        .size(11)
        .color(p.foreground)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .width(iced::Length::Fill),
        crate::views::signal_badge(p, status_tone, status_label.to_owned()),
        iced::widget::button(
            iced::widget::text("OPEN MERGE QUEUE ->")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 11])
        .on_press(crate::shell::Message::SelectTab(
            crate::core::CockpitTab::MergeQueue,
        )),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn unavailable_train_row<'a>(
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text("MERGE TRAIN: unavailable (older server or endpoint 404)")
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
        iced::widget::button(
            iced::widget::text("OPEN MERGE QUEUE ->")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 11])
        .on_press(crate::shell::Message::SelectTab(
            crate::core::CockpitTab::MergeQueue,
        )),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

pub(in crate::views::work) fn merge_train_banner(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let summary_row = match &app.snapshot.merge_train {
        Some(mt) => active_train_row(p, mt),
        None => unavailable_train_row(p),
    };
    iced::widget::container(summary_row)
        .padding([8, 14])
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

fn partition_badges<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(4);
    if let Some(slurm) = app.snapshot.slurm_status.as_ref().filter(|s| s.enabled) {
        for part in slurm.partitions.iter().take(4) {
            let tone = crate::core::classify_slurm_partition_tone(&part.state);
            items.push(crate::views::signal_badge(
                p,
                tone,
                format!(
                    "{}: {}/{} idle · {}c",
                    part.name, part.nodes_idle, part.nodes_total, part.cpus_idle
                ),
            ));
        }
    } else {
        items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            "SLURM: UNCONFIGURED".to_owned(),
        ));
    }
    items
}

pub(in crate::views::work) fn mode_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    total_count: usize,
) -> iced::Element<'_, crate::shell::Message> {
    let (slurm_active, slurm_total) =
        crate::core::count_slurm_active_jobs(app.snapshot.slurm_status.as_ref());
    let slurm_label = if slurm_active > 0 {
        format!("LIVE SLURM ({slurm_active} ACTIVE / {slurm_total})")
    } else {
        format!("LIVE SLURM ({slurm_total})")
    };

    let mut left_tabs: Vec<iced::Element<'_, crate::shell::Message>> = Vec::with_capacity(6);
    left_tabs.push(
        iced::widget::button(
            iced::widget::text(format!("WORK ITEMS ({total_count})"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.work_sub_view == crate::core::WorkQueueSubView::WorkItems,
        ))
        .padding([6, 12])
        .on_press(crate::shell::Message::SetWorkSubView(
            crate::core::WorkQueueSubView::WorkItems,
        ))
        .into(),
    );
    left_tabs.push(
        iced::widget::button(
            iced::widget::text(slurm_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.work_sub_view == crate::core::WorkQueueSubView::LiveSlurm,
        ))
        .padding([6, 12])
        .on_press(crate::shell::Message::SetWorkSubView(
            crate::core::WorkQueueSubView::LiveSlurm,
        ))
        .into(),
    );
    left_tabs.extend(partition_badges(app, p));

    iced::widget::container(
        crate::views::wrap_row(left_tabs)
            .spacing(8.0)
            .line_spacing(6.0),
    )
    .padding([8, 12])
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}
