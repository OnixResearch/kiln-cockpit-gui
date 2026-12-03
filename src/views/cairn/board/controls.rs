//! Stage filter pills, lifecycle toolbar buttons, and repository filter bar.

fn stage_bar<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    counts: &crate::core::CairnStageCounts,
) -> iced::Element<'a, crate::shell::Message> {
    let archived_label = if app.cairn_archived_loading {
        "ARCHIVED (…)".to_owned()
    } else if app.cairn_archived_loaded || counts.archived > 0 {
        format!("ARCHIVED ({})", counts.archived)
    } else {
        "ARCHIVED (LOAD)".to_owned()
    };
    let stage_pills = [
        (
            crate::core::CairnStageFilter::All,
            format!("ACTIVE ({})", counts.total_active),
        ),
        (
            crate::core::CairnStageFilter::Proposal,
            format!("PROPOSAL ({})", counts.proposal),
        ),
        (
            crate::core::CairnStageFilter::Design,
            format!("DESIGN ({})", counts.design),
        ),
        (
            crate::core::CairnStageFilter::Tasks,
            format!("TASKS ({})", counts.tasks),
        ),
        (
            crate::core::CairnStageFilter::Ready,
            format!("READY ({})", counts.ready),
        ),
        (
            crate::core::CairnStageFilter::Completed,
            format!("COMPLETED ({})", counts.completed),
        ),
        (crate::core::CairnStageFilter::Archived, archived_label),
    ];

    let mut stage_items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(stage_pills.len());
    for (stage_kind, label) in stage_pills {
        let is_active = app.cairn_stage_filter == stage_kind;
        stage_items.push(
            iced::widget::button(
                iced::widget::text(label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([5, 9])
            .on_press(crate::shell::Message::SetCairnStageFilter(stage_kind))
            .into(),
        );
    }
    crate::views::wrap_row(stage_items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}

fn primary_buttons<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    auth: &crate::core::CallerAuthContext<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let can_write =
        auth.is_connected() && auth.permits_action(crate::core::ApiTokenAction::CairnWrite);
    let can_sync = !app.cairn_sync_inflight && app.prove_sync_all_cairns().is_ok();
    let sync_label = if app.cairn_sync_inflight {
        "SYNCING…"
    } else {
        "SYNC ALL CAIRNS"
    };
    let dag_label = if app.slurm_cairn_dag_open {
        "CLOSE SLURM DAG"
    } else {
        "SLURM AGENT DAG"
    };
    let create_label = if app.cairn_show_create_form {
        "CLOSE NEW CHANGE"
    } else {
        "+ NEW CAIRN CHANGE"
    };
    let can_toggle_create = app.cairn_show_create_form || can_write;
    let items: Vec<iced::Element<'_, crate::shell::Message>> = vec![
        iced::widget::button(
            iced::widget::text(sync_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 10])
        .on_press_maybe(can_sync.then_some(crate::shell::Message::SyncAllCairns))
        .into(),
        iced::widget::button(
            iced::widget::text(dag_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.slurm_cairn_dag_open,
        ))
        .padding([5, 10])
        .on_press(crate::shell::Message::ToggleSlurmCairnDagPanel)
        .into(),
        iced::widget::button(
            iced::widget::text(create_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            !app.cairn_show_create_form,
        ))
        .padding([5, 11])
        .on_press_maybe(can_toggle_create.then_some(crate::shell::Message::ToggleCairnCreateForm))
        .into(),
    ];
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}

pub(super) fn action_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    counts: &crate::core::CairnStageCounts,
    auth: &crate::core::CallerAuthContext<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![stage_bar(app, p, counts), primary_buttons(app, p, auth)]
        .spacing(6)
        .width(iced::Length::Fill)
        .into()
}

pub(super) fn repo_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    scope_len: usize,
    top_repos: Vec<(String, usize)>,
) -> iced::Element<'_, crate::shell::Message> {
    let mut repo_items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(crate::core::MAX_TOP_CAIRN_REPOS + 1);
    repo_items.push(
        iced::widget::button(
            iced::widget::text(format!("ALL REPOS ({scope_len})"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.cairn_repo_filter.is_none(),
        ))
        .padding([4, 8])
        .on_press(crate::shell::Message::ToggleCairnRepoFilter(None))
        .into(),
    );
    for (repo, count) in top_repos.into_iter().take(crate::core::MAX_TOP_CAIRN_REPOS) {
        let is_active = app.cairn_repo_filter.as_deref() == Some(repo.as_str());
        let short_repo = repo.rsplit('/').next().unwrap_or(&repo);
        repo_items.push(
            iced::widget::button(
                iced::widget::text(format!("{short_repo} ({count})"))
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([4, 8])
            .on_press(crate::shell::Message::ToggleCairnRepoFilter(Some(repo)))
            .into(),
        );
    }
    crate::views::wrap_row(repo_items).into()
}
