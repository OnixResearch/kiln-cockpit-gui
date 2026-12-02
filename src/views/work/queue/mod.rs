//! Queued work items panel orchestration.

mod admit;
mod filters;
mod item;
mod quick;
pub(super) mod subview;

fn compute_scope(
    app: &crate::shell::CockpitApp,
    mine_whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
) -> (crate::core::WorkQueueCounts, Vec<(String, usize)>, usize) {
    if let Some(whoami) = mine_whoami {
        let scoped: Vec<_> = app
            .snapshot
            .work
            .iter()
            .filter(|w| {
                let item_meta = app
                    .snapshot
                    .work_meta
                    .get(&crate::core::work_meta_key(&w.repository, &w.title));
                crate::core::work_matches_mine(w, item_meta, Some(whoami))
            })
            .cloned()
            .collect();
        let empty_summary = crate::core::WorkQueueSummary {
            ready_unclaimed: 0,
            total_ranked: 0,
            total_blocked: 0,
            truncated: false,
        };
        let counts =
            crate::core::summarize_work_queue(&scoped, &app.snapshot.work_meta, &empty_summary);
        let repos = crate::core::summarize_work_repos(&scoped);
        (counts, repos, scoped.len())
    } else {
        (
            crate::core::summarize_work_queue(
                &app.snapshot.work,
                &app.snapshot.work_meta,
                &app.snapshot.work_summary,
            ),
            crate::core::summarize_work_repos(&app.snapshot.work),
            app.snapshot.work.len(),
        )
    }
}

fn build_subtitle(
    counts: &crate::core::WorkQueueCounts,
    total_matching: usize,
    visible_len: usize,
) -> String {
    if total_matching > visible_len {
        format!(
            "SHOWING {visible_len} OF {total_matching} MATCHING ({} TOTAL)",
            counts.total
        )
    } else {
        format!("{total_matching} MATCHING · PRIORITY · STATE · ACTIONS")
    }
}

fn pagination_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    visible_len: usize,
    total_matching: usize,
) -> iced::Element<'_, crate::shell::Message> {
    let page_size = crate::core::WORK_PAGE_SIZE;
    let toggle_label = if app.work_show_all {
        format!("SHOW TOP {page_size}")
    } else {
        format!("SHOW ALL ({total_matching})")
    };
    iced::widget::container(
        iced::widget::row![
            iced::widget::text(format!(
                "Showing {visible_len} of {total_matching} matching items"
            ))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground),
            iced::widget::horizontal_space(),
            iced::widget::button(
                iced::widget::text(toggle_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(crate::shell::Message::ToggleWorkShowAll),
        ]
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill),
    )
    .padding([8, 16])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

fn append_rows<'a>(
    mut rows: iced::widget::Column<'a, crate::shell::Message>,
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    visible: &[&'a crate::core::WorkRow],
    auth: &crate::core::CallerAuthContext<'_>,
) -> iced::widget::Column<'a, crate::shell::Message> {
    let expected_rv = app.current_expected_rv();
    for (idx, w) in visible.iter().enumerate() {
        if idx > 0 {
            rows = rows
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
        }
        let item_key = crate::core::work_meta_key(&w.repository, &w.title);
        let meta = app.snapshot.work_meta.get(&item_key);
        let item_id = item::resolve_id(meta);
        let is_inspected = app.work_inspected_key.as_deref() == Some(item_key.as_str());
        rows = rows.push(item::render_row(
            p,
            &item::EntryInput {
                row: w,
                meta,
                auth,
                item_key: &item_key,
                item_id: &item_id,
                expected_rv,
                is_inspected,
            },
        ));
        if is_inspected {
            rows = rows
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(super::inspector::render_drawer(app, p, w, meta, &item_id));
        }
    }
    if visible.is_empty() {
        rows = rows.push(
            iced::widget::container(
                iced::widget::text("No matching queued work.")
                    .font(crate::views::FONT_MONO)
                    .size(12)
                    .color(p.muted_foreground),
            )
            .padding(16),
        );
    }
    rows
}

fn append_optional_sections<'a>(
    mut rows: iced::widget::Column<'a, crate::shell::Message>,
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::widget::Column<'a, crate::shell::Message> {
    if let Some(fairness) = &app.snapshot.fairness {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(filters::fairness_strip(p, fairness));
    }
    if app.work_show_admit_form {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(admit::render_form(app, p));
    }
    rows.push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
        .push(item::table_header(p))
        .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
}

pub(super) fn render_panel(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let auth = app.caller_auth_context();
    let can_mutate =
        auth.is_connected() && auth.permits_action(crate::core::ApiTokenAction::WorkMutate);
    let mine_whoami = app
        .work_mine_only
        .then_some(app.snapshot.whoami.as_ref())
        .flatten();
    let (counts, top_repos, scope_total) = compute_scope(app, mine_whoami);
    let filtered_all = crate::core::filter_and_sort_work_scoped(
        &app.snapshot.work,
        &app.snapshot.work_meta,
        &crate::core::WorkFilterQuery {
            status_filter: app.work_status_filter,
            repo_filter: app.work_repo_filter.as_deref(),
            text_filter: &app.filter,
            sort_mode: app.work_sort_mode,
            mine_for: mine_whoami,
        },
    );
    let total_matching = filtered_all.len();
    let display_limit = if app.work_show_all {
        total_matching
    } else {
        crate::core::WORK_PAGE_SIZE
    };
    let visible: Vec<_> = filtered_all.into_iter().take(display_limit).collect();

    let subtitle = build_subtitle(&counts, total_matching, visible.len());
    let mut rows = iced::widget::column![
        crate::views::panel_header(p, "QUEUED WORK ITEMS", subtitle),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(
            iced::widget::column![
                filters::action_row(app, p, &counts, can_mutate),
                filters::repo_bar(app, p, scope_total, top_repos),
            ]
            .spacing(8),
        )
        .padding([9, 16])
        .width(iced::Length::Fill),
    ];

    rows = append_optional_sections(rows, app, p);
    rows = append_rows(rows, app, p, &visible, &auth);

    if total_matching > crate::core::WORK_PAGE_SIZE {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(pagination_bar(app, p, visible.len(), total_matching));
    }

    iced::widget::container(rows)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
