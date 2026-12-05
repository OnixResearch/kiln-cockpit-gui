//! Main workspace shell, filter bar, scrollable body container, and HUD overlay layer.

impl crate::shell::CockpitApp {
    pub(crate) fn render_workspace(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut scroll_body = iced::widget::column![]
            .spacing(12)
            .width(iced::Length::Fill);

        if self.hud.rail_compact {
            // On compact/mobile viewports, scroll the masthead with the page so
            // wrapped controls never starve the content viewport vertically.
            scroll_body = scroll_body
                .push(self.render_page_header(p))
                .push(crate::theme::title_rule(p));
            if let Some(tray) = self.render_banner_tray(p) {
                scroll_body = scroll_body.push(tray);
            }
        }

        if self.modules_drawer_open {
            scroll_body = scroll_body.push(crate::views::render_modules_drawer(self, p));
        }
        scroll_body = scroll_body.push(self.render_metrics_bar(p));

        if !matches!(
            self.tab,
            crate::core::CockpitTab::Egglog | crate::core::CockpitTab::Editor
        ) {
            scroll_body = scroll_body.push(self.render_filter_bar(p));
        }

        scroll_body = scroll_body.push(crate::views::render_active_view(self, p));

        let scrollable = iced::widget::scrollable(scroll_body)
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::new()
                    .width(6)
                    .scroller_width(6)
                    .spacing(4),
            ))
            .style(crate::theme::scrollable_style(p))
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);

        let content: iced::Element<'_, crate::shell::Message> = if self.hud.rail_compact {
            iced::widget::container(scrollable)
                .padding([12, 12])
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into()
        } else {
            let mut col =
                iced::widget::column![self.render_page_header(p), crate::theme::title_rule(p)]
                    .spacing(12)
                    .width(iced::Length::Fill);
            if let Some(tray) = self.render_banner_tray(p) {
                col = col.push(tray);
            }
            col = col.push(scrollable);
            iced::widget::container(col.padding([18, 20]))
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into()
        };

        iced::widget::container(content)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(crate::theme::canvas_style(p))
            .into()
    }

    /// Dimmed full-size backdrop with the centered command palette or help card.
    /// Only composed while one of them is open (see `layout::view`).
    pub(super) fn render_overlay(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let (card, close, align) = if self.hud.palette_open {
            (
                crate::views::palette::command_modal(self, p),
                crate::shell::UiMsg::ClosePalette,
                iced::alignment::Vertical::Top,
            )
        } else {
            (
                crate::views::palette::help::reference_card(self, p),
                crate::shell::UiMsg::ToggleHelp,
                iced::alignment::Vertical::Center,
            )
        };
        let backdrop = iced::widget::container(iced::widget::opaque(card))
            .center_x(iced::Length::Fill)
            .height(iced::Length::Fill)
            .align_y(align)
            .padding([72, 24])
            .style(|_theme: &iced::Theme| {
                crate::theme::container_style(
                    Some(iced::Background::Color(iced::Color {
                        a: 0.55,
                        ..iced::Color::BLACK
                    })),
                    None,
                    crate::theme::square_border(iced::Color::TRANSPARENT, 0.0),
                    crate::theme::no_shadow(),
                )
            });
        iced::widget::opaque(
            iced::widget::mouse_area(backdrop).on_press(crate::shell::Message::Ui(close)),
        )
    }

    fn render_filter_bar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut filter_row = iced::widget::row![
            iced::widget::text("FILTER")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text_input("Filter hosts, claims, repos, panes… (/)", &self.filter)
                .id(crate::shell::entry::filter_input_id())
                .font(crate::views::FONT_MONO)
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::FilterChanged)
                .width(iced::Length::Fill)
                .padding([7, 10])
                .size(12),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

        if self.tab == crate::core::CockpitTab::Work {
            filter_row = filter_row.push(
                iced::widget::button(
                    iced::widget::text(if self.work_mine_only {
                        "MINE ONLY [ON]"
                    } else {
                        "MINE ONLY"
                    })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::action_button_style(p, self.work_mine_only))
                .padding([7, 10])
                .on_press(crate::shell::Message::ToggleWorkMineOnly),
            );
        }

        if !self.filter.is_empty() {
            filter_row = filter_row.push(
                iced::widget::button(
                    iced::widget::text("CLEAR")
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::secondary_button_style(p))
                .padding([7, 10])
                .on_press(crate::shell::Message::FilterChanged(String::new())),
            );
        }
        filter_row.into()
    }
}
