//! Work queue promotion form and archive action row inside Cairn inspector.

fn inputs_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let pform = &app.cairn_promote_form;
    iced::widget::row![
        iced::widget::text("PRIORITY")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::text_input("1..255", &pform.priority)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::CairnPromotePriorityChanged)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::Fixed(64.0)),
        iced::widget::text("BUDGET")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::text_input("1..10", &pform.budget_attempts)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::CairnPromoteBudgetChanged)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::Fixed(56.0)),
        iced::widget::text_input(
            "Permitted paths (comma-sep, optional)",
            &pform.permitted_paths,
        )
        .style(crate::theme::input_style(p))
        .on_input(crate::shell::Message::CairnPromotePathsChanged)
        .padding([5, 8])
        .size(11)
        .width(iced::Length::Fill),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn buttons_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
    auth: &crate::core::CallerAuthContext<'_>,
    has_checkout: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let pform = &app.cairn_promote_form;
    let can_submit = app.prove_cairn_promote_inspector().is_ok();
    let archive_action = crate::core::prove_cairn_archive(
        auth,
        &detail.repository,
        &detail.change_id,
        has_checkout,
        detail.archived,
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::CairnArchive {
            witness,
            reason: Some(crate::core::DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
        })
    });
    let mode_label = if pform.interactive {
        "FLEET"
    } else {
        "LATTICE"
    };
    crate::views::wrap_row(vec![
        iced::widget::button(
            iced::widget::text(mode_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, pform.interactive))
        .padding([5, 10])
        .on_press(crate::shell::Message::ToggleCairnPromoteInteractive)
        .into(),
        iced::widget::button(
            iced::widget::text("PROMOTE TO WORK QUEUE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 12])
        .on_press_maybe(can_submit.then_some(crate::shell::Message::SubmitCairnPromote))
        .into(),
        iced::widget::button(
            iced::widget::text("ARCHIVE CHANGE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::danger_button_style(p))
        .padding([5, 11])
        .on_press_maybe(archive_action)
        .into(),
    ])
    .spacing(8.0)
    .line_spacing(6.0)
    .into()
}

pub(super) fn render_section<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
    auth: &crate::core::CallerAuthContext<'_>,
    has_checkout: bool,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![
        inputs_row(app, p),
        buttons_row(app, p, detail, auth, has_checkout),
    ]
    .spacing(8)
    .width(iced::Length::Fill)
    .into()
}
