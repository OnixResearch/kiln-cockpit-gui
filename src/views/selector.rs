//! Inline cockpit module configuration drawer opened by the header `MODULES` button.

fn drawer_header<'a>(
    p: crate::theme::KilnPalette,
    enabled_count: usize,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        crate::views::wrap_row(vec![
            iced::widget::row![
                iced::widget::text("COCKPIT MODULES")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
                crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    format!(
                        "{enabled_count}/{} ENABLED",
                        crate::core::COCKPIT_MODULES.len()
                    ),
                ),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into(),
            iced::widget::row![
                iced::widget::button(
                    iced::widget::text("RESET DEFAULTS")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::secondary_button_style(p))
                .padding([4, 10])
                .on_press(crate::shell::Message::ResetModulesDefault),
                iced::widget::button(
                    iced::widget::text("×")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::ghost_button_style(p))
                .padding([3, 8])
                .on_press(crate::shell::Message::ToggleModulesDrawer),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into(),
        ])
        .spacing(8.0)
        .line_spacing(6.0)
        .justify_between(true),
    )
    .padding([8, 14])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

fn module_chip<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: crate::core::CockpitModuleSpec,
    enabled_tabs: &[crate::core::CockpitTab],
) -> iced::Element<'a, crate::shell::Message> {
    let is_enabled = app.modules.is_enabled(spec.tab);
    let is_last_enabled = is_enabled && enabled_tabs.len() <= 1;
    let hotkey_label = enabled_tabs
        .iter()
        .position(|candidate| *candidate == spec.tab)
        .map_or_else(|| "OFF".to_owned(), |idx| format!("{:02}", idx + 1));
    let display_name = if spec.default_enabled {
        spec.label.to_owned()
    } else {
        format!("{} (opt)", spec.label)
    };
    let state_text = if is_last_enabled {
        "ON · MIN 1"
    } else if is_enabled {
        "ON"
    } else {
        "OFF"
    };
    let chip_fg = if is_enabled {
        p.primary_foreground
    } else {
        p.muted_foreground
    };
    iced::widget::button(
        iced::widget::row![
            iced::widget::text(hotkey_label)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(chip_fg)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text(display_name)
                .font(if is_enabled {
                    crate::views::FONT_MONO_BOLD
                } else {
                    crate::views::FONT_MONO
                })
                .size(11)
                .color(chip_fg)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text(state_text)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(chip_fg)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center),
    )
    .style(crate::theme::action_button_style(p, is_enabled))
    .padding([6, 10])
    .on_press_maybe((!is_last_enabled).then_some(crate::shell::Message::ToggleModule(spec.tab)))
    .into()
}

/// Render the inline cockpit module configuration drawer opened by the header `MODULES` button.
pub(crate) fn render_modules_drawer(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let enabled_tabs = app.modules.enabled_tabs();
    let header = drawer_header(p, enabled_tabs.len());
    let mut chip_items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(crate::core::COCKPIT_MODULES.len());
    for spec in crate::core::COCKPIT_MODULES {
        chip_items.push(module_chip(app, p, spec, enabled_tabs));
    }
    let rows = crate::views::wrap_row(chip_items)
        .spacing(8.0)
        .line_spacing(6.0);
    let hint = iced::widget::text(
        "Click a module to toggle visibility in the navigation rail and shortcuts. Saved to modules.json.",
    )
    .font(crate::views::FONT_MONO)
    .size(10)
    .color(p.muted_foreground);

    iced::widget::container(iced::widget::column![
        header,
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(iced::widget::column![rows, hint].spacing(8)).padding([10, 14]),
    ])
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}
