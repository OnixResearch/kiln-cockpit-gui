//! Embedded Rio terminal viewport panel and left header bar.

impl crate::shell::CockpitApp {
    pub(super) fn view_rio_session_panel<'a>(
        &'a self,
        session: &'a crate::tty::HcRioSession,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let dark_p = crate::theme::KilnPalette::dark();
        let now_ms = crate::client::unix_now_ms();
        let perms = self.compute_terminal_perms(session, auth, now_ms);
        let rio_left = self.build_rio_left_items(session, dark_p, now_ms, &perms);
        let rio_right = self.build_rio_right_items(session, dark_p, &perms);

        let header_col = iced::widget::column![
            crate::views::wrap_row(rio_left)
                .spacing(6.0)
                .line_spacing(4.0),
            crate::views::wrap_row(rio_right)
                .spacing(6.0)
                .line_spacing(4.0),
        ]
        .spacing(6)
        .width(iced::Length::Fill);

        let mut preview = iced::widget::column![
            header_col,
            iced::widget::horizontal_rule(1).style(crate::theme::sidebar_rule_style()),
        ]
        .spacing(8);

        if let Some(osc) = &session.osc_summary {
            preview = preview.push(
                iced::widget::text(osc)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(crate::theme::BRAND_RED),
            );
        }
        if let Some(err) = &session.last_error {
            preview = preview.push(
                iced::widget::text(err)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(crate::theme::EDITOR_MUTED),
            );
        }

        let quick_send_bar = self.build_rio_quick_send_bar(dark_p, perms.can_quick_send);
        preview = preview
            .push(self.view_rio_body(session, dark_p))
            .push(quick_send_bar);

        iced::widget::container(preview)
            .padding(14)
            .width(iced::Length::Fill)
            .style(crate::theme::terminal_panel_style())
            .into()
    }

    /// Rio terminal canvas, or the pane-capture diff when the `DIFF` segment is active.
    fn view_rio_body<'a>(
        &'a self,
        session: &'a crate::tty::HcRioSession,
        dark_p: crate::theme::KilnPalette,
    ) -> iced::Element<'a, crate::shell::Message> {
        if self.hud.pane_show_diff {
            return super::diff::render_capture(dark_p, session);
        }
        iced::widget::canvas(crate::tty::RioTerminalCanvas {
            grid: &session.grid,
            history_size: session.history_size,
            display_offset: session.display_offset,
            interactive: self.rio_interactive,
            focused: self.rio_focused,
            cursor_blink_on: self.rio_cursor_blink_on(),
            font_normal: crate::views::FONT_MONO,
            font_bold: crate::views::FONT_MONO_BOLD,
            font_italic: crate::views::FONT_MONO_ITALIC,
            font_bold_italic: crate::views::FONT_MONO_BOLD_ITALIC,
            on_action: crate::shell::Message::RioAction,
        })
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(crate::views::RIO_VIEWPORT_HEIGHT))
        .into()
    }

    /// Segmented `[TERMINAL | DIFF]` switch; the active segment is inverted ink.
    fn view_pane_diff_toggle<'a>(
        &self,
        dark_p: crate::theme::KilnPalette,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_diff = self.hud.pane_show_diff;
        iced::widget::row![
            Self::pane_view_segment(dark_p, "TERMINAL", !is_diff),
            Self::pane_view_segment(dark_p, "DIFF", is_diff),
        ]
        .spacing(0)
        .into()
    }

    fn pane_view_segment<'a>(
        dark_p: crate::theme::KilnPalette,
        label: &'static str,
        is_active: bool,
    ) -> iced::Element<'a, crate::shell::Message> {
        let caption = iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None);
        if is_active {
            return iced::widget::container(caption.color(dark_p.primary_foreground))
                .padding([3, 8])
                .style(move |_theme: &iced::Theme| {
                    crate::theme::container_style(
                        Some(iced::Background::Color(dark_p.primary)),
                        None,
                        crate::theme::square_border(dark_p.primary, 1.0),
                        crate::theme::no_shadow(),
                    )
                })
                .into();
        }
        iced::widget::button(caption)
            .style(crate::theme::action_button_style(dark_p, false))
            .padding([3, 8])
            .on_press(crate::shell::Message::Ui(
                crate::shell::UiMsg::TogglePaneDiff,
            ))
            .into()
    }

    fn build_rio_left_items<'a>(
        &'a self,
        session: &'a crate::tty::HcRioSession,
        dark_p: crate::theme::KilnPalette,
        now_ms: u64,
        perms: &super::toolbar::TerminalPerms,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let transport_tone = match session.transport {
            crate::tty::HcTransportKind::LivePty => crate::theme::SignalTone::Success,
            crate::tty::HcTransportKind::CoordinatorStream => crate::theme::SignalTone::Info,
            crate::tty::HcTransportKind::HttpSnapshot => crate::theme::SignalTone::Queued,
        };
        let hc_badge = crate::core::format_hc_connection_header_badge(
            &session.connection_id,
            &self.snapshot.hc_connections,
        );
        let hc_tone = if session
            .connection_id
            .eq_ignore_ascii_case(crate::core::HC_ALL_CONNECTION_ID)
        {
            crate::theme::SignalTone::Queued
        } else {
            crate::theme::SignalTone::Info
        };
        let ctrl_ui = crate::core::derive_pane_control_ui_at(
            self.pane_control.as_ref(),
            self.snapshot.whoami.as_ref(),
            Some(now_ms),
        );

        let mut items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
            iced::widget::text(format!(
                "RIO · {}:{}  {}×{}",
                session.machine, session.pane_id, session.grid.columns, session.grid.rows
            ))
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(crate::theme::EDITOR_FG)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
            crate::views::signal_badge(dark_p, hc_tone, hc_badge),
            crate::views::signal_badge(
                dark_p,
                transport_tone,
                session.transport.badge_label().to_owned(),
            ),
            crate::views::signal_badge(dark_p, ctrl_ui.tone, ctrl_ui.pill_label.clone()),
            self.view_rio_mode_toggle(dark_p, perms.can_toggle_interactive),
            self.view_pane_diff_toggle(dark_p),
        ];

        items.extend(self.build_rio_control_buttons(dark_p, &ctrl_ui, perms));
        items.extend(self.build_rio_status_badges(session, dark_p));
        items
    }

    fn view_rio_mode_toggle<'a>(
        &self,
        dark_p: crate::theme::KilnPalette,
        can_toggle_interactive: bool,
    ) -> iced::Element<'a, crate::shell::Message> {
        iced::widget::button(
            iced::widget::text(if self.rio_interactive {
                "INTERACTIVE"
            } else {
                "OBSERVE"
            })
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            dark_p,
            self.rio_interactive,
        ))
        .padding([3, 8])
        .on_press_maybe(can_toggle_interactive.then_some(crate::shell::Message::ToggleRioMode))
        .into()
    }
}
