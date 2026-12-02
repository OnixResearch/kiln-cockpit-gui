//! Status filter pills, toolbar buttons, repository chips, and fairness strip.

fn status_bar<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    counts: &crate::core::WorkQueueCounts,
) -> iced::Element<'a, crate::shell::Message> {
    let status_pills = [
        (
            crate::core::WorkStatusFilter::All,
            format!("ALL ({})", counts.total),
        ),
        (
            crate::core::WorkStatusFilter::FleetReady,
            format!("FLEET ({})", counts.fleet_ready),
        ),
        (
            crate::core::WorkStatusFilter::Exhausted,
            format!("EXHAUSTED ({})", counts.exhausted),
        ),
        (
            crate::core::WorkStatusFilter::Blocked,
            format!("BLOCKED ({})", counts.blocked),
        ),
        (
            crate::core::WorkStatusFilter::Lattice,
            format!("LATTICE ({})", counts.lattice),
        ),
    ];
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(status_pills.len() + 1);
    for (filter_kind, label) in status_pills {
        let is_active = app.work_status_filter == filter_kind;
        items.push(
            iced::widget::button(
                iced::widget::text(label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([5, 9])
            .on_press(crate::shell::Message::SetWorkStatusFilter(filter_kind))
            .into(),
        );
    }
    if counts.truncated {
        items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Warning,
            "TRUNCATED".to_owned(),
        ));
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}

fn right_buttons(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    can_mutate: bool,
) -> iced::Element<'_, crate::shell::Message> {
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> = Vec::with_capacity(3);
    if app.modules.is_enabled(crate::core::CockpitTab::Cairn) {
        items.push(
            iced::widget::button(
                iced::widget::text("MANAGE PROJECTS")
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
    items.push(
        iced::widget::button(
            iced::widget::text(app.work_sort_mode.label())
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 10])
        .on_press(crate::shell::Message::CycleWorkSortMode)
        .into(),
    );
    let admit_label = if app.work_show_admit_form {
        "CLOSE ADMIT"
    } else {
        "+ ADMIT WORK"
    };
    items.push(
        iced::widget::button(
            iced::widget::text(admit_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            !app.work_show_admit_form,
        ))
        .padding([5, 11])
        .on_press_maybe(can_mutate.then_some(crate::shell::Message::ToggleWorkAdmitForm))
        .into(),
    );
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}

pub(super) fn action_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    counts: &crate::core::WorkQueueCounts,
    can_mutate: bool,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![
        status_bar(app, p, counts),
        right_buttons(app, p, can_mutate),
    ]
    .spacing(6)
    .width(iced::Length::Fill)
    .into()
}

pub(super) fn repo_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    scope_total: usize,
    top_repos: Vec<(String, usize)>,
) -> iced::Element<'_, crate::shell::Message> {
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(crate::core::MAX_TOP_WORK_REPOS + 1);
    items.push(
        iced::widget::button(
            iced::widget::text(format!("ALL REPOS ({scope_total})"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.work_repo_filter.is_none(),
        ))
        .padding([4, 8])
        .on_press(crate::shell::Message::ToggleWorkRepoFilter(None))
        .into(),
    );
    for (repo, count) in top_repos.into_iter().take(crate::core::MAX_TOP_WORK_REPOS) {
        let is_active = app.work_repo_filter.as_deref() == Some(repo.as_str());
        let short_repo = repo.rsplit('/').next().unwrap_or(&repo);
        items.push(
            iced::widget::button(
                iced::widget::text(format!("{short_repo} ({count})"))
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([4, 8])
            .on_press(crate::shell::Message::ToggleWorkRepoFilter(Some(repo)))
            .into(),
        );
    }
    crate::views::wrap_row(items).into()
}

pub(super) fn fairness_strip<'a>(
    p: crate::theme::KilnPalette,
    fairness: &kiln_fleet_core::wire_types::FairnessStatusDto,
) -> iced::Element<'a, crate::shell::Message> {
    let strip = crate::core::summarize_fairness_strip(fairness);
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> =
        Vec::with_capacity(strip.tenant_pills.len() + 3);
    items.push(
        iced::widget::text("FAIR-SHARE")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    items.push(crate::views::signal_badge(
        p,
        crate::theme::SignalTone::Info,
        strip.total_label,
    ));
    if strip.tenant_pills.is_empty() {
        items.push(
            iced::widget::text("No active tenant allocations")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
    } else {
        for pill in strip.tenant_pills {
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
            items.push(crate::views::signal_badge(p, pill.tone, label));
        }
    }
    let body: iced::Element<'a, crate::shell::Message> = crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into();
    iced::widget::container(body)
        .padding([7, 16])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}
