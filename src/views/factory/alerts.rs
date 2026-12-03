//! Factorio-style top-right clickable alert tiles snapping the viewport camera to entities.

pub(super) fn render_alert_stack<'a>(
    p: crate::theme::KilnPalette,
    tiles: &[crate::core::factory::AlertTile],
) -> iced::Element<'a, crate::shell::Message> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(tiles.len());
    for tile in tiles {
        let (border_color, bg_color, fg_color) = match tile.severity {
            crate::core::factory::AlertSeverity::Critical => {
                (crate::theme::BRAND_RED, p.danger_bg, crate::theme::BRAND_RED)
            }
            crate::core::factory::AlertSeverity::Danger => (p.danger, p.danger_bg, p.danger),
            crate::core::factory::AlertSeverity::Warning => (p.warning, p.warning_bg, p.warning),
        };
        let label = iced::widget::row![
            iced::widget::text(tile.badge.clone())
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(fg_color)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text(tile.detail.clone())
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let btn = iced::widget::button(label)
            .padding([3, 8])
            .style(move |_theme, status| {
                let bg = match status {
                    iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                        p.secondary
                    }
                    iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                        bg_color
                    }
                };
                crate::theme::button_style(
                    Some(iced::Background::Color(bg)),
                    fg_color,
                    crate::theme::square_border(border_color, 1.0),
                )
            })
            .on_press(crate::shell::Message::Ui(
                crate::shell::UiMsg::FactorySnap(tile.target.clone()),
            ));
        items.push(btn.into());
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}
