//! Cairn lifecycle panel orchestration.

mod actions;
mod card;
mod classify;
mod controls;
mod create;

fn build_subtitle(
    app: &crate::shell::CockpitApp,
    counts: &crate::core::CairnStageCounts,
    total_matching: usize,
    visible_len: usize,
) -> String {
    let archived_subtitle = if app.cairn_archived_loading {
        "LOADING ARCHIVED…".to_owned()
    } else if app.cairn_archived_loaded || counts.archived > 0 {
        format!("{} ARCHIVED", counts.archived)
    } else {
        "ARCHIVED ON DEMAND".to_owned()
    };
    if total_matching > visible_len {
        format!(
            "SHOWING {visible_len} OF {total_matching} · {} ACTIVE · {} COMPLETED · {archived_subtitle}",
            counts.total_active, counts.completed,
        )
    } else {
        format!(
            "{total_matching} MATCHING · {} ACTIVE · {} COMPLETED · {archived_subtitle}",
            counts.total_active, counts.completed,
        )
    }
}

fn empty_notice<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    is_showing_archived: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let empty_msg = if is_showing_archived && app.cairn_archived_loading {
        "Loading archived Cairn changes…"
    } else {
        "No matching Cairn lifecycle changes."
    };
    iced::widget::container(
        iced::widget::text(empty_msg)
            .font(crate::views::FONT_MONO)
            .size(12)
            .color(p.muted_foreground),
    )
    .padding(16)
    .into()
}

fn pagination_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    visible_len: usize,
    total_matching: usize,
) -> iced::Element<'_, crate::shell::Message> {
    let page_size = crate::core::CAIRN_PAGE_SIZE;
    let toggle_label = if app.cairn_show_all {
        format!("SHOW TOP {page_size}")
    } else {
        format!("SHOW ALL ({total_matching})")
    };
    iced::widget::container(
        iced::widget::row![
            iced::widget::text(format!(
                "Showing {visible_len} of {total_matching} matching Cairn changes"
            ))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .width(iced::Length::Fill),
            iced::widget::button(
                iced::widget::text(toggle_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(crate::shell::Message::ToggleCairnShowAll),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill),
    )
    .padding([8, 16])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

fn scope_changes(
    app: &crate::shell::CockpitApp,
    stage_filter: crate::core::CairnStageFilter,
) -> Vec<crate::core::CairnChangeSummaryView> {
    app.snapshot
        .cairn_changes
        .iter()
        .filter(|change| {
            let is_arch = change.archived || change.stage.eq_ignore_ascii_case("archived");
            let is_done = !is_arch && crate::core::cairn_change_tasks_complete(change);
            match stage_filter {
                crate::core::CairnStageFilter::Archived => is_arch,
                crate::core::CairnStageFilter::Completed => is_done,
                crate::core::CairnStageFilter::All
                | crate::core::CairnStageFilter::Proposal
                | crate::core::CairnStageFilter::Design
                | crate::core::CairnStageFilter::Tasks
                | crate::core::CairnStageFilter::Ready => !is_arch && !is_done,
            }
        })
        .cloned()
        .collect()
}

fn append_entries<'a>(
    mut rows: iced::widget::Column<'a, crate::shell::Message>,
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    visible: &[&'a crate::core::CairnChangeSummaryView],
    auth: &crate::core::CallerAuthContext<'_>,
) -> iced::widget::Column<'a, crate::shell::Message> {
    let is_inspected_in_visible = app.cairn_inspected.as_ref().is_some_and(|(r, c, _)| {
        visible
            .iter()
            .any(|ch| ch.repository == *r && ch.change_id == *c)
    });
    if !is_inspected_in_visible && let Some((repo, change_id, _)) = &app.cairn_inspected {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(super::detail::render_inspector(app, p, repo, change_id));
    }
    if visible.is_empty() {
        let is_showing_archived = app.cairn_stage_filter == crate::core::CairnStageFilter::Archived;
        return rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(empty_notice(app, p, is_showing_archived));
    }
    for change in visible {
        let is_inspected = app
            .cairn_inspected
            .as_ref()
            .is_some_and(|(r, c, _)| r == &change.repository && c == &change.change_id);
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(card::render_entry(app, p, change, auth, is_inspected));
        if is_inspected {
            rows = rows
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(super::detail::render_inspector(
                    app,
                    p,
                    &change.repository,
                    &change.change_id,
                ));
        }
    }
    rows
}

pub(super) fn render_panel(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let auth = app.caller_auth_context();
    let counts = classify::summarize_effective_cairn_stages(&app.snapshot.cairn_changes);
    let scoped = scope_changes(app, app.cairn_stage_filter);
    let top_repos = crate::core::summarize_cairn_repos(&scoped);
    let filtered_all = classify::filter_effective_cairn_changes(
        &app.snapshot.cairn_changes,
        app.cairn_stage_filter,
        app.cairn_repo_filter.as_deref(),
        &app.filter,
    );
    let total_matching = filtered_all.len();
    let display_limit = if app.cairn_show_all {
        total_matching
    } else {
        crate::core::CAIRN_PAGE_SIZE
    };
    let visible: Vec<_> = filtered_all.into_iter().take(display_limit).collect();

    let subtitle = build_subtitle(app, &counts, total_matching, visible.len());
    let mut rows = iced::widget::column![
        crate::views::panel_header(p, "CAIRN LIFECYCLE", subtitle),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(
            iced::widget::column![
                controls::action_row(app, p, &counts, &auth),
                controls::repo_bar(app, p, scoped.len(), top_repos),
            ]
            .spacing(8),
        )
        .padding([9, 16])
        .width(iced::Length::Fill),
    ];

    if app.slurm_cairn_dag_open {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(super::launch::render_panel(app, p));
    }
    if app.cairn_show_create_form {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(create::render_form(app, p));
    }

    rows = append_entries(rows, app, p, &visible, &auth);

    if total_matching > crate::core::CAIRN_PAGE_SIZE {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(pagination_bar(app, p, visible.len(), total_matching));
    }

    iced::widget::container(rows)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
