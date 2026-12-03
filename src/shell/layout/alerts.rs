//! Pinned multi-banner notification tray for confirmations, conflicts, errors, and notices.

impl crate::shell::CockpitApp {
    pub(crate) fn render_banner_tray(
        &self,
        p: crate::theme::KilnPalette,
    ) -> Option<iced::Element<'_, crate::shell::Message>> {
        let mut banner_items: Vec<iced::Element<'_, crate::shell::Message>> = Vec::with_capacity(4);
        if let Some(pending) = &self.pending {
            banner_items.push(Self::render_confirm_banner(p, pending));
        }
        if let Some(conflict) = &self.conflict_banner {
            banner_items.push(Self::render_conflict_banner(p, conflict));
        }
        if let Some(err) = &self.snapshot.error {
            banner_items.push(
                iced::widget::container(
                    iced::widget::text(format!("ERR  {err}"))
                        .font(crate::views::FONT_MONO)
                        .size(12)
                        .color(p.danger)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                )
                .padding([8, 12])
                .width(iced::Length::Fill)
                .style(crate::theme::error_banner_style(p))
                .into(),
            );
        }
        if let Some(notice) = &self.notice {
            banner_items.push(Self::render_notice_banner(p, notice));
        }
        if banner_items.is_empty() {
            return None;
        }
        let banners_col = iced::widget::column(banner_items)
            .spacing(8)
            .width(iced::Length::Fill);
        Some(
            iced::widget::container(
                iced::widget::scrollable(banners_col)
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::new()
                            .width(4)
                            .scroller_width(4)
                            .spacing(2),
                    ))
                    .style(crate::theme::scrollable_style(p))
                    .width(iced::Length::Fill)
                    .height(iced::Length::Shrink),
            )
            .max_height(260.0)
            .width(iced::Length::Fill)
            .into(),
        )
    }

    fn render_confirm_banner<'a>(
        p: crate::theme::KilnPalette,
        pending: &'a crate::core::PendingMutation,
    ) -> iced::Element<'a, crate::shell::Message> {
        iced::widget::container(
            iced::widget::column![
                crate::views::wrap_row(vec![
                    iced::widget::text("CONFIRM ACTION")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(p.warning)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                    iced::widget::row![
                        iced::widget::button(
                            iced::widget::text("[ENTER] CONFIRM")
                                .font(crate::views::FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(iced::widget::text::Wrapping::None),
                        )
                        .style(crate::theme::danger_button_style(p))
                        .padding([5, 11])
                        .on_press(crate::shell::Message::ConfirmMutation),
                        iced::widget::button(
                            iced::widget::text("[ESC] ABORT")
                                .font(crate::views::FONT_MONO)
                                .size(11)
                                .wrapping(iced::widget::text::Wrapping::None),
                        )
                        .style(crate::theme::secondary_button_style(p))
                        .padding([5, 10])
                        .on_press(crate::shell::Message::CancelMutation),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center)
                    .into(),
                ])
                .spacing(8.0)
                .line_spacing(4.0)
                .justify_between(true),
                iced::widget::text(pending.summary())
                    .size(12)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            ]
            .spacing(6)
            .width(iced::Length::Fill),
        )
        .padding([8, 14])
        .width(iced::Length::Fill)
        .style(crate::theme::confirm_banner_style(p))
        .into()
    }

    fn render_conflict_banner<'a>(
        p: crate::theme::KilnPalette,
        conflict: &'a crate::core::ConflictBanner,
    ) -> iced::Element<'a, crate::shell::Message> {
        iced::widget::container(
            iced::widget::column![
                crate::views::wrap_row(vec![
                    iced::widget::text(&conflict.title)
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(p.warning)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                    iced::widget::row![
                        iced::widget::button(
                            iced::widget::text("RELOAD LATEST")
                                .font(crate::views::FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(iced::widget::text::Wrapping::None),
                        )
                        .style(crate::theme::primary_button_style(p))
                        .padding([5, 11])
                        .on_press(crate::shell::Message::ReloadAfterConflict),
                        iced::widget::button(
                            iced::widget::text("×")
                                .font(crate::views::FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(iced::widget::text::Wrapping::None),
                        )
                        .style(crate::theme::ghost_button_style(p))
                        .padding([3, 8])
                        .on_press(crate::shell::Message::DismissConflict),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center)
                    .into(),
                ])
                .spacing(8.0)
                .line_spacing(4.0)
                .justify_between(true),
                iced::widget::text(&conflict.detail)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            ]
            .spacing(6)
            .width(iced::Length::Fill),
        )
        .padding([8, 14])
        .width(iced::Length::Fill)
        .style(crate::theme::confirm_banner_style(p))
        .into()
    }

    fn render_notice_banner<'a>(
        p: crate::theme::KilnPalette,
        notice: &'a str,
    ) -> iced::Element<'a, crate::shell::Message> {
        iced::widget::container(
            iced::widget::row![
                iced::widget::text(notice)
                    .font(crate::views::FONT_MONO)
                    .size(12)
                    .color(p.info)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
                iced::widget::button(
                    iced::widget::text("×")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::ghost_button_style(p))
                .padding([2, 7])
                .on_press(crate::shell::Message::DismissNotice),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .width(iced::Length::Fill),
        )
        .padding([8, 12])
        .width(iced::Length::Fill)
        .style(crate::theme::notice_banner_style(p))
        .into()
    }
}
