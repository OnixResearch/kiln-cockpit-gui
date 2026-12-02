//! PR contributor approvals queue panel.

mod entry;

fn matches_query(filter: &str, appr: &crate::core::PrApprovalView) -> bool {
    crate::core::matches_filter(filter, &appr.approval_id)
        || crate::core::matches_filter(filter, &appr.repository)
        || crate::core::matches_filter(filter, &appr.candidate_id)
        || crate::core::matches_filter(filter, &appr.revision)
        || crate::core::matches_filter(filter, &appr.author)
        || crate::core::matches_filter(filter, &appr.status)
}

fn empty_panel<'a>(p: crate::theme::KilnPalette) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(crate::views::panel_header(
        p,
        "PR CONTRIBUTOR APPROVALS QUEUE",
        "0 PENDING · CANDIDATE-BOUND",
    ))
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}

pub(super) fn render_panel(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    if app.snapshot.approvals.is_empty() {
        return empty_panel(p);
    }

    let mut rows = iced::widget::column![
        crate::views::panel_header(
            p,
            "PR CONTRIBUTOR APPROVALS QUEUE",
            "CANDIDATE-BOUND · APPROVE / REJECT",
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ];

    let mut count = 0usize;
    for appr in &app.snapshot.approvals {
        if !matches_query(&app.filter, appr) {
            continue;
        }
        if count > 0 {
            rows = rows
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
        }
        count += 1;
        rows = rows.push(entry::render_row(app, p, appr));
    }

    if count == 0 {
        rows = rows.push(
            iced::widget::container(
                iced::widget::text("No matching PR contributor approvals.")
                    .font(crate::views::FONT_MONO)
                    .size(12)
                    .color(p.muted_foreground),
            )
            .padding(16),
        );
    }

    iced::widget::container(rows)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
