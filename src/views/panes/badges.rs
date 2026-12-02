//! Rio control ownership buttons, status badges, and quick-send input bar.

impl crate::shell::CockpitApp {
    pub(super) fn build_rio_control_buttons<'a>(
        &self,
        dark_p: crate::theme::KilnPalette,
        ctrl_ui: &crate::core::PaneControlUiState,
        perms: &super::toolbar::TerminalPerms,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(3);
        if ctrl_ui.show_acquire {
            items.push(
                iced::widget::button(
                    iced::widget::text("ACQUIRE CTRL")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::primary_button_style(dark_p))
                .padding([3, 8])
                .on_press_maybe(
                    perms
                        .can_acquire_ctrl
                        .then_some(crate::shell::Message::AcquirePaneControl(false)),
                )
                .into(),
            );
        }
        if ctrl_ui.show_release {
            items.push(
                iced::widget::button(
                    iced::widget::text("RELEASE CTRL")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::sidebar_control_button_style())
                .padding([3, 8])
                .on_press_maybe(
                    perms
                        .can_release_ctrl
                        .then_some(crate::shell::Message::ReleasePaneControl(false)),
                )
                .into(),
            );
        }
        if ctrl_ui.show_takeover {
            items.push(
                iced::widget::button(
                    iced::widget::text("TAKE CTRL")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::danger_button_style(dark_p))
                .padding([3, 8])
                .on_press_maybe(
                    perms
                        .can_takeover_ctrl
                        .then_some(crate::shell::Message::AcquirePaneControl(true)),
                )
                .into(),
            );
        }
        items
    }

    pub(super) fn build_rio_status_badges<'a>(
        &self,
        session: &crate::tty::HcRioSession,
        dark_p: crate::theme::KilnPalette,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(6);
        if session.osc_summary.is_some() {
            items.push(crate::views::signal_badge(
                dark_p,
                crate::theme::SignalTone::Info,
                "OSC 7501".to_owned(),
            ));
        }
        if session.http_truncated {
            items.push(crate::views::signal_badge(
                dark_p,
                crate::theme::SignalTone::Warning,
                "TRUNCATED".to_owned(),
            ));
        }
        if let Some(fmt) = &session.http_format
            && session.transport == crate::tty::HcTransportKind::HttpSnapshot
        {
            items.push(
                iced::widget::text(fmt.to_uppercase())
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(crate::theme::EDITOR_MUTED)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }
        if self.rio_focused {
            items.push(crate::views::signal_badge(
                dark_p,
                if self.rio_interactive {
                    crate::theme::SignalTone::Success
                } else {
                    crate::theme::SignalTone::Info
                },
                "FOCUSED".to_owned(),
            ));
        }
        if session.display_offset > 0 {
            items.push(crate::views::signal_badge(
                dark_p,
                crate::theme::SignalTone::Warning,
                format!("SCROLL +{}", session.display_offset),
            ));
            items.push(
                iced::widget::button(
                    iced::widget::text("BOTTOM")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::sidebar_control_button_style())
                .padding([3, 8])
                .on_press(crate::shell::Message::RioAction(
                    crate::tty::RioTerminalAction::ScrollToBottom,
                ))
                .into(),
            );
        }
        items
    }

    pub(super) fn build_rio_quick_send_bar(
        &self,
        dark_p: crate::theme::KilnPalette,
        can_quick_send: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
        let quick_send_input =
            iced::widget::text_input("Send text to terminal…", &self.rio_quick_send)
                .style(crate::theme::input_style(dark_p))
                .on_input(crate::shell::Message::RioQuickSendChanged)
                .padding([6, 10])
                .size(12)
                .width(iced::Length::Fill);
        let quick_send_input = if can_quick_send {
            quick_send_input.on_submit(crate::shell::Message::RioQuickSendSubmit)
        } else {
            quick_send_input
        };
        iced::widget::row![
            quick_send_input,
            iced::widget::button(
                iced::widget::text("SEND")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(dark_p))
            .padding([6, 12])
            .on_press_maybe(can_quick_send.then_some(crate::shell::Message::RioQuickSendSubmit)),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
    }
}
