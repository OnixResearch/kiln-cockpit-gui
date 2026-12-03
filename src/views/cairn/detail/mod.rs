//! Cairn change inspector and artifact editor panel.

mod gates;
mod links;
mod promote;
mod runner;
mod topbar;

fn loading_panel<'a>(
    p: crate::theme::KilnPalette,
    body: iced::widget::Column<'a, crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    let content = body.push(
        iced::widget::container(
            iced::widget::text("Loading Cairn artifacts and task checklist…")
                .font(crate::views::FONT_MONO)
                .size(12)
                .color(p.muted_foreground),
        )
        .padding(16),
    );
    iced::widget::container(content)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

fn missing_panel<'a>(
    p: crate::theme::KilnPalette,
    body: iced::widget::Column<'a, crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    let content = body.push(
        iced::widget::container(
            iced::widget::row![
                iced::widget::text("Cairn change detail unavailable.")
                    .font(crate::views::FONT_MONO)
                    .size(12)
                    .color(p.muted_foreground)
                    .width(iced::Length::Fill),
                iced::widget::button(
                    iced::widget::text("CLOSE")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10),
                )
                .style(crate::theme::secondary_button_style(p))
                .padding([4, 9])
                .on_press(crate::shell::Message::CloseCairnInspector),
            ]
            .align_y(iced::Alignment::Center),
        )
        .padding(16),
    );
    iced::widget::container(content)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

pub(super) fn render_inspector<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    repository: &'a str,
    change_id: &'a str,
) -> iced::Element<'a, crate::shell::Message> {
    let mut body = iced::widget::column![
        crate::views::panel_header(
            p,
            "CAIRN INSPECTOR & ARTIFACT EDITOR",
            format!("{repository} · {change_id}"),
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ];

    if app.cairn_detail_loading && app.cairn_detail.is_none() {
        return loading_panel(p, body);
    }
    let Some(detail) = &app.cairn_detail else {
        return missing_panel(p, body);
    };

    let auth = app.caller_auth_context();
    let has_checkout =
        crate::core::project_has_checkout(&app.snapshot.projects, &detail.repository);
    let mut inner = iced::widget::column![topbar::render_header(app, p, detail)].spacing(10);

    if !detail.archived {
        inner = inner
            .push(runner::render_section(app, p, detail))
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
    }

    inner = inner
        .push(topbar::artifact_editor(app))
        .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
        .push(gates::task_checklist(p, detail))
        .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
        .push(links::render_section(app, p, detail, &auth, has_checkout))
        .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
        .push(gates::validation_box(app, p, detail))
        .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
        .push(promote::render_section(app, p, detail, &auth, has_checkout));

    body = body.push(
        iced::widget::container(inner)
            .padding(14)
            .width(iced::Length::Fill),
    );

    iced::widget::container(body)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
