//! Dependency chips and add/remove controls for Cairn inspector.

fn dep_chip<'a>(
    p: crate::theme::KilnPalette,
    dep: &'a str,
    remove_action: Option<crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::row![
            iced::widget::text(dep)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::button(
                iced::widget::text("×")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::ghost_button_style(p))
            .padding([1, 5])
            .on_press_maybe(remove_action),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center),
    )
    .padding([3, 7])
    .style(crate::theme::table_head_style(p))
    .into()
}

fn dep_chips<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
    auth: &crate::core::CallerAuthContext<'_>,
    has_checkout: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> =
        Vec::with_capacity(detail.depends_on.len() + 2);
    items.push(
        iced::widget::text("DEPENDENCIES:")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    if detail.depends_on.is_empty() {
        items.push(
            iced::widget::text("none")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
    } else {
        let mut active_graph =
            crate::core::cairn_active_graph(&app.snapshot.cairn_changes, &detail.repository);
        if !detail.archived {
            active_graph.insert(detail.change_id.clone(), detail.depends_on.clone());
        }
        for dep in &detail.depends_on {
            let remove_action = crate::core::prove_cairn_depend(
                auth,
                &crate::core::CairnDependInput {
                    repository: &detail.repository,
                    change_id: &detail.change_id,
                    dependency: dep,
                    add: false,
                    project_has_checkout: has_checkout,
                    archived: detail.archived,
                    active_graph: &active_graph,
                },
            )
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(crate::core::PendingMutation::CairnDepend {
                    witness,
                })
            });
            items.push(dep_chip(p, dep, remove_action));
        }
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn add_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let can_add = app.prove_cairn_add_dependency().is_ok();
    iced::widget::row![
        iced::widget::text_input("dep change-id", &app.cairn_depend_input)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::CairnDependInputChanged)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::Fill),
        iced::widget::button(
            iced::widget::text("+ ADD DEP")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 10])
        .on_press_maybe(can_add.then_some(crate::shell::Message::AddCairnDependency)),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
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
        dep_chips(app, p, detail, auth, has_checkout),
        add_row(app, p),
    ]
    .spacing(6)
    .width(iced::Length::Fill)
    .into()
}
