//! Dynamic projects enrollment panel.

mod enroll;
mod row;

fn summary_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    visible_len: usize,
    matching_len: usize,
    can_manage: bool,
) -> iced::Element<'_, crate::shell::Message> {
    let total = app.snapshot.projects.len();
    let toggle_label = if app.project_show_enroll_form {
        "CLOSE ENROLL"
    } else {
        "+ ENROLL PROJECT"
    };
    let can_press = app.project_show_enroll_form || can_manage;
    iced::widget::container(
        iced::widget::row![
            iced::widget::text(format!(
                "SHOWING {visible_len} OF {matching_len} MATCHING ({total} TOTAL)"
            ))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
            iced::widget::button(
                iced::widget::text(toggle_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(
                p,
                !app.project_show_enroll_form,
            ))
            .padding([5, 11])
            .on_press_maybe(can_press.then_some(crate::shell::Message::ToggleProjectEnrollForm)),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill),
    )
    .padding([9, 16])
    .width(iced::Length::Fill)
    .into()
}

fn pagination_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    visible_len: usize,
    matching_len: usize,
) -> iced::Element<'_, crate::shell::Message> {
    let limit = crate::core::PROJECTS_PREVIEW_LIMIT;
    let toggle_label = if app.projects_show_all {
        format!("SHOW TOP {limit}")
    } else {
        format!("SHOW ALL ({matching_len})")
    };
    iced::widget::container(
        iced::widget::row![
            iced::widget::text(format!(
                "Showing {visible_len} of {matching_len} matching projects"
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
            .on_press(crate::shell::Message::ToggleProjectsShowAll),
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

fn append_entries<'a>(
    mut rows: iced::widget::Column<'a, crate::shell::Message>,
    p: crate::theme::KilnPalette,
    visible: &[&'a crate::core::ProjectRecordView],
    auth: &crate::core::CallerAuthContext<'_>,
    expected_rv: Option<u64>,
) -> iced::widget::Column<'a, crate::shell::Message> {
    if visible.is_empty() {
        return rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(
                iced::widget::container(
                    iced::widget::text("No matching enrolled projects.")
                        .font(crate::views::FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(14),
            );
    }
    for proj in visible {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(row::render_entry(p, proj, auth, expected_rv));
    }
    rows
}

pub(super) fn render_panel(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let auth = app.caller_auth_context();
    let can_manage =
        auth.is_connected() && auth.permits_action(crate::core::ApiTokenAction::ProjectManage);
    let expected_rv = app.current_expected_rv();
    let total = app.snapshot.projects.len();
    let dispatchable_count = app
        .snapshot
        .projects
        .iter()
        .filter(|proj| proj.mode.eq_ignore_ascii_case("dispatchable"))
        .count();
    let observed_count = total.saturating_sub(dispatchable_count);
    let filtered: Vec<_> = app
        .snapshot
        .projects
        .iter()
        .filter(|proj| crate::core::project_matches_filter(proj, &app.filter))
        .collect();
    let matching_len = filtered.len();
    let visible: Vec<_> = if app.projects_show_all {
        filtered
    } else {
        filtered
            .into_iter()
            .take(crate::core::PROJECTS_PREVIEW_LIMIT)
            .collect()
    };

    let subtitle =
        format!("{total} ENROLLED · {dispatchable_count} DISPATCHABLE · {observed_count} OBSERVED");
    let mut rows = iced::widget::column![
        crate::views::panel_header(p, "DYNAMIC PROJECTS", subtitle),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        summary_bar(app, p, visible.len(), matching_len, can_manage),
    ];

    if app.project_show_enroll_form {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(enroll::render_form(app, p));
    }

    rows = append_entries(rows, p, &visible, &auth, expected_rv);

    if matching_len > crate::core::PROJECTS_PREVIEW_LIMIT {
        rows = rows
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(pagination_bar(app, p, visible.len(), matching_len));
    }

    iced::widget::container(rows)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
