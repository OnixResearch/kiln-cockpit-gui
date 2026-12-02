//! Scaffold new Cairn change form.

fn identity_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.cairn_create_form;
    iced::widget::row![
        iced::widget::text_input("Repository owner/repo", &form.repository)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::CairnCreateRepoChanged)
            .padding([6, 9])
            .size(12)
            .width(iced::Length::FillPortion(2)),
        iced::widget::text_input("Change ID (kebab-case)", &form.change_id)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::CairnCreateIdChanged)
            .padding([6, 9])
            .size(12)
            .width(iced::Length::FillPortion(2)),
        iced::widget::text_input("Domain (optional)", &form.domain)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::CairnCreateDomainChanged)
            .padding([6, 9])
            .size(12)
            .width(iced::Length::FillPortion(1)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

fn request_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.cairn_create_form;
    let can_submit = app.prove_cairn_create_form().is_ok();
    iced::widget::row![
        iced::widget::text_input("Problem / Request description…", &form.request)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::CairnCreateRequestChanged)
            .padding([6, 9])
            .size(12)
            .width(iced::Length::Fill),
        iced::widget::button(
            iced::widget::text("SCAFFOLD CHANGE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 14])
        .on_press_maybe(can_submit.then_some(crate::shell::Message::SubmitCairnCreate)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

fn quick_repo_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(app.snapshot.projects.len() + 1);
    items.push(
        iced::widget::text("REPOS:")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    for proj in &app.snapshot.projects {
        items.push(
            iced::widget::button(
                iced::widget::text(proj.project.as_str())
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::ghost_button_style(p))
            .padding([3, 7])
            .on_press(crate::shell::Message::CairnCreateRepoChanged(
                proj.repository.clone(),
            ))
            .into(),
        );
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

pub(super) fn render_form(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let mut form_col = iced::widget::column![
        iced::widget::row![
            iced::widget::text("SCAFFOLD NEW CAIRN CHANGE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground),
            iced::widget::horizontal_space(),
            iced::widget::text("POST /v1/cairn/create")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
        ]
        .align_y(iced::Alignment::Center),
        identity_row(app, p),
        request_row(app, p),
    ]
    .spacing(8);

    if !app.snapshot.projects.is_empty() {
        form_col = form_col.push(quick_repo_bar(app, p));
    }

    iced::widget::container(form_col)
        .padding([10, 16])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}
