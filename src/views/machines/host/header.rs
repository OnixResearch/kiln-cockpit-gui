//! Ledger column-label row and the expand-chevron host name toggle.

fn column_label<'a>(
    p: crate::theme::KilnPalette,
    text: &'static str,
    width: iced::Length,
) -> iced::widget::Text<'a> {
    iced::widget::text(text)
        .font(crate::views::FONT_MONO)
        .size(9)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::None)
        .width(width)
}

/// Label strip for one width tier, matching `ledger_cells` column for column.
fn column_strip<'a>(
    p: crate::theme::KilnPalette,
    tier: super::Tier,
) -> iced::Element<'a, crate::shell::Message> {
    let fixed = iced::Length::Fixed;
    let is_medium = tier >= super::Tier::Medium;
    let mut strip = iced::widget::row![
        column_label(p, "HOST", iced::Length::Fill),
        column_label(p, "STATUS", fixed(super::COL_STATUS)),
    ];
    if is_medium {
        strip = strip
            .push(column_label(p, "DRIFT", fixed(super::COL_DRIFT)))
            .push(column_label(p, "SLOTS", fixed(super::COL_SLOTS)));
    }
    if tier == super::Tier::Wide {
        strip = strip.push(column_label(p, "REV", fixed(super::COL_REV)));
    }
    strip = strip.push(column_label(p, "CPU 60S", fixed(super::COL_USAGE)));
    if is_medium {
        strip = strip.push(column_label(p, "RAM 60S", fixed(super::COL_USAGE)));
    }
    strip
        .push(
            iced::widget::container(column_label(p, "ACTIONS", iced::Length::Shrink))
                .width(fixed(super::ACTIONS_WIDTH))
                .align_x(iced::alignment::Horizontal::Right),
        )
        .spacing(super::CELL_GAP)
        .height(iced::Length::Fill)
        .align_y(iced::Alignment::Center)
        .into()
}

impl crate::shell::CockpitApp {
    /// Muted mono column labels aligned with the host-row columns of the same tier.
    pub(in crate::views::machines) fn view_ledger_columns<'a>(
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'a, crate::shell::Message> {
        let strip = crate::views::width_switch(
            [
                column_strip(p, super::Tier::Narrow),
                column_strip(p, super::Tier::Medium),
                column_strip(p, super::Tier::Wide),
            ],
            (super::MEDIUM_MIN_WIDTH, super::WIDE_MIN_WIDTH),
        );
        iced::widget::container(strip)
            .padding([0, 12])
            .width(iced::Length::Fill)
            .height(iced::Length::Fixed(super::HEADER_HEIGHT))
            .into()
    }

    /// `►`/`▼` chevron plus bold host name; toggles the inline detail drawer.
    pub(super) fn ledger_name_toggle<'a>(
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        is_expanded: bool,
        width: iced::Length,
    ) -> iced::Element<'a, crate::shell::Message> {
        let chevron = if is_expanded { "▼" } else { "►" };
        iced::widget::button(
            iced::widget::row![
                iced::widget::text(chevron)
                    .font(crate::views::FONT_MONO)
                    .size(9)
                    .color(p.muted_foreground),
                iced::widget::text(&machine.name)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .style(crate::theme::row_select_button_style(p, is_expanded))
        .padding([4, 6])
        .width(width)
        .clip(true)
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::ToggleExpandHost(machine.name.clone()),
        ))
        .into()
    }
}
