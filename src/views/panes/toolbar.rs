//! Rio terminal control permission snapshot and header action bar builders.

pub(super) struct TerminalPerms {
    pub can_toggle_interactive: bool,
    pub can_acquire_ctrl: bool,
    pub can_release_ctrl: bool,
    pub can_takeover_ctrl: bool,
    pub can_paste: bool,
    pub can_ctrl_c: bool,
    pub can_esc: bool,
    pub can_interrupt_pane: bool,
    pub can_quick_send: bool,
}

impl crate::shell::CockpitApp {
    pub(super) fn compute_terminal_perms(
        &self,
        session: &crate::tty::HcRioSession,
        auth: &crate::core::CallerAuthContext<'_>,
        now_ms: u64,
    ) -> TerminalPerms {
        let holder = self.current_pane_control_holder();
        let can_input = |kind: crate::core::PaneInputKind, payload: Option<&str>| {
            crate::core::prove_pane_window_input(
                auth,
                &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                    machine: &session.machine,
                    pane_id: &session.pane_id,
                    current_holder: holder.as_ref(),
                    now_ms,
                    kind,
                    text: payload,
                },
            )
            .is_ok()
        };
        TerminalPerms {
            can_toggle_interactive: self.rio_interactive
                || (auth.is_connected()
                    && auth.permits_action(crate::core::ApiTokenAction::PaneControl)),
            can_acquire_ctrl: crate::core::prove_pane_control_acquire(
                auth,
                &kiln_fleet_core::action_witnesses::PaneControlAcquireInput {
                    machine: &session.machine,
                    pane_id: &session.pane_id,
                    current_holder: holder.as_ref(),
                    now_ms,
                    force: false,
                },
            )
            .is_ok(),
            can_release_ctrl: crate::core::prove_pane_control_release(
                auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
            )
            .is_ok(),
            can_takeover_ctrl: crate::core::prove_pane_control_acquire(
                auth,
                &kiln_fleet_core::action_witnesses::PaneControlAcquireInput {
                    machine: &session.machine,
                    pane_id: &session.pane_id,
                    current_holder: holder.as_ref(),
                    now_ms,
                    force: true,
                },
            )
            .is_ok(),
            can_paste: self.rio_interactive
                && can_input(crate::core::PaneInputKind::Paste, Some("x")),
            can_ctrl_c: can_input(crate::core::PaneInputKind::SendKeys, Some("C-c")),
            can_esc: can_input(crate::core::PaneInputKind::SendKeys, Some("Escape")),
            can_interrupt_pane: can_input(crate::core::PaneInputKind::Interrupt, None),
            can_quick_send: can_input(
                crate::core::PaneInputKind::SendText,
                Some(&self.rio_quick_send),
            ),
        }
    }

    pub(super) fn build_rio_right_items(
        &self,
        session: &crate::tty::HcRioSession,
        dark_p: crate::theme::KilnPalette,
        perms: &TerminalPerms,
    ) -> Vec<iced::Element<'_, crate::shell::Message>> {
        let mut items: Vec<iced::Element<'_, crate::shell::Message>> = Vec::with_capacity(8);
        if session.transport == crate::tty::HcTransportKind::HttpSnapshot {
            items.extend(self.build_rio_http_poll_controls(dark_p));
        }

        let dark_btn = |label: &'static str, msg: Option<crate::shell::Message>| {
            iced::widget::button(
                iced::widget::text(label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::sidebar_control_button_style())
            .padding([3, 8])
            .on_press_maybe(msg)
            .into()
        };

        items.extend([
            dark_btn("COPY", Some(crate::shell::Message::RioCopy)),
            dark_btn(
                "PASTE",
                perms.can_paste.then_some(crate::shell::Message::RioAction(
                    crate::tty::RioTerminalAction::PasteRequested,
                )),
            ),
            dark_btn(
                "CTRL+C",
                perms
                    .can_ctrl_c
                    .then_some(crate::shell::Message::RioSendCtrlC),
            ),
            dark_btn(
                "ESC",
                perms.can_esc.then_some(crate::shell::Message::RioSendEsc),
            ),
            iced::widget::button(
                iced::widget::text("INTERRUPT")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::danger_button_style(dark_p))
            .padding([3, 8])
            .on_press_maybe(
                perms
                    .can_interrupt_pane
                    .then_some(crate::shell::Message::RioInterruptPane),
            )
            .into(),
            dark_btn("DETACH", Some(crate::shell::Message::DetachRio)),
        ]);
        items
    }

    fn build_rio_http_poll_controls<'a>(
        &self,
        dark_p: crate::theme::KilnPalette,
    ) -> [iced::Element<'a, crate::shell::Message>; 2] {
        [
            crate::views::signal_badge(
                dark_p,
                if self.pane_capture_live {
                    crate::theme::SignalTone::Success
                } else {
                    crate::theme::SignalTone::Queued
                },
                if self.pane_capture_live {
                    "POLL 3S".to_owned()
                } else {
                    "PAUSED".to_owned()
                },
            ),
            iced::widget::button(
                iced::widget::text(if self.pane_capture_live {
                    "PAUSE"
                } else {
                    "RESUME"
                })
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::sidebar_control_button_style())
            .padding([3, 8])
            .on_press(crate::shell::Message::TogglePaneCaptureLive)
            .into(),
        ]
    }
}
