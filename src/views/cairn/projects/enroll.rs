//! Dynamic project enrollment form widget.

fn input_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.project_enroll_form;
    iced::widget::row![
        iced::widget::text_input("Repository owner/repo", &form.repository)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::ProjectEnrollRepoChanged)
            .padding([6, 9])
            .size(12)
            .width(iced::Length::FillPortion(2)),
        iced::widget::text_input("Project slug", &form.project)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::ProjectEnrollSlugChanged)
            .padding([6, 9])
            .size(12)
            .width(iced::Length::FillPortion(1)),
        iced::widget::text_input("Checkout path (optional /abs/path)", &form.checkout)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::ProjectEnrollCheckoutChanged)
            .padding([6, 9])
            .size(12)
            .width(iced::Length::FillPortion(3)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn action_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.project_enroll_form;
    let mode_label = if form.dispatchable {
        "DISPATCHABLE"
    } else {
        "OBSERVED"
    };
    let can_submit = app.prove_project_enroll_form().is_ok();
    iced::widget::row![
        iced::widget::button(
            iced::widget::text(mode_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, form.dispatchable))
        .padding([6, 10])
        .on_press(crate::shell::Message::ToggleProjectEnrollMode),
        iced::widget::horizontal_space(),
        iced::widget::button(
            iced::widget::text("ENROLL")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 14])
        .on_press_maybe(can_submit.then_some(crate::shell::Message::SubmitProjectEnroll)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

pub(super) fn render_form(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    iced::widget::container(
        iced::widget::column![
            iced::widget::row![
                iced::widget::text("ENROLL DYNAMIC PROJECT")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground),
                iced::widget::horizontal_space(),
                iced::widget::text("POST /v1/projects/enroll")
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            ]
            .align_y(iced::Alignment::Center),
            input_row(app, p),
            action_row(app, p),
        ]
        .spacing(8),
    )
    .padding([10, 16])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}
