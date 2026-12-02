//! Sidebar control link section, endpoint switch, sync/theme buttons, and FPS cadence.

impl crate::shell::CockpitApp {
    pub(crate) fn render_sidebar_controls(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let other_url = if self.url == crate::core::DEFAULT_LOCAL_URL {
            crate::core::DEFAULT_REMOTE_URL
        } else {
            crate::core::DEFAULT_LOCAL_URL
        };
        let endpoint_label = crate::core::format_endpoint_label(&self.url);
        let switch_label = if self.url == crate::core::DEFAULT_LOCAL_URL {
            "SWITCH -> REMOTE"
        } else {
            "SWITCH -> LOCAL"
        };
        let has_bearer_token = crate::client::has_bearer_token();

        iced::widget::column![
            iced::widget::text("CONTROL LINK")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(crate::theme::SIDEBAR_MUTED),
            iced::widget::row![
                iced::widget::text(endpoint_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(crate::theme::SIDEBAR_FG),
                iced::widget::horizontal_space(),
                iced::widget::text(if has_bearer_token { "BEARER" } else { "PEER" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(if has_bearer_token {
                        p.success
                    } else {
                        crate::theme::SIDEBAR_MUTED
                    }),
            ]
            .align_y(iced::Alignment::Center),
            iced::widget::button(
                iced::widget::text(switch_label)
                    .font(crate::views::FONT_MONO)
                    .size(10),
            )
            .style(crate::theme::sidebar_control_button_style())
            .padding([6, 8])
            .width(iced::Length::Fill)
            .on_press(crate::shell::Message::SwitchEndpoint(other_url.to_owned())),
            self.render_sidebar_action_row(),
            iced::widget::Space::with_height(4),
            self.render_sidebar_cadence(p),
        ]
        .spacing(6)
        .into()
    }

    fn render_sidebar_action_row(&self) -> iced::Element<'_, crate::shell::Message> {
        iced::widget::row![
            iced::widget::button(
                iced::widget::text(if self.loading { "SYNC…" } else { "SYNC" })
                    .font(crate::views::FONT_MONO)
                    .size(10),
            )
            .style(crate::theme::sidebar_control_button_style())
            .padding([6, 8])
            .width(iced::Length::FillPortion(1))
            .on_press(crate::shell::Message::RefreshNow),
            iced::widget::button(
                iced::widget::text(if self.dark_mode { "PAPER" } else { "DARK" })
                    .font(crate::views::FONT_MONO)
                    .size(10),
            )
            .style(crate::theme::sidebar_control_button_style())
            .padding([6, 8])
            .width(iced::Length::FillPortion(1))
            .on_press(crate::shell::Message::ToggleTheme),
        ]
        .spacing(6)
        .into()
    }

    fn render_sidebar_cadence(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let cadence = if self.gauges.is_animating() {
            format!("{:.0} FPS", self.fps_estimate.round())
        } else {
            "IDLE 0%".to_owned()
        };
        iced::widget::column![
            iced::widget::row![
                iced::widget::text("RENDER")
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(crate::theme::SIDEBAR_MUTED),
                iced::widget::horizontal_space(),
                iced::widget::text(cadence)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(if self.gauges.is_animating() {
                        p.success
                    } else {
                        crate::theme::SIDEBAR_MUTED
                    }),
            ],
            iced::widget::text(format!(
                "CTRL+1..{} · TAB · M · F · R · D",
                self.modules.enabled_tabs().len()
            ))
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(crate::theme::SIDEBAR_MUTED),
        ]
        .spacing(6)
        .into()
    }
}
