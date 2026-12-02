//! Optional Egglog formal proof runner module (disabled by default).

impl crate::shell::CockpitApp {
    pub(crate) fn view_egglog(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let is_local_fleet = crate::core::api_prefix(&self.url) == "/v1";
        let controls = self.view_egglog_controls(p, is_local_fleet);
        let editor_widget = self.view_egglog_editor(p);

        let mut runner_body = iced::widget::column![controls].spacing(10);
        if is_local_fleet {
            runner_body = runner_body.push(
                iced::widget::text("Local kiln-fleet (127.0.0.1:8095) does not serve /api/verify/egglog. Use OFFLINE CHECK locally or SWITCH -> REMOTE (kiln.blr.dev) for remote proof.")
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            );
        }
        runner_body = runner_body.push(editor_widget);

        let runner_panel = iced::widget::container(iced::widget::column![
            crate::views::panel_header(
                p,
                "EGGLOG FORMAL PROOF RUNNER",
                "OPTIONAL MODULE · WORKFLOW EQUIVALENCE & 4-VERSION MERGE",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            iced::widget::container(runner_body).padding(14),
        ])
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p));

        let mut col = iced::widget::column![runner_panel].spacing(12);
        if let Some(out) = &self.egglog_output {
            col = col.push(Self::view_egglog_receipt(out));
        }
        col.into()
    }

    fn view_egglog_controls(
        &self,
        p: crate::theme::KilnPalette,
        is_local_fleet: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
        let remote_label = if self.egglog_inflight {
            "VERIFYING…"
        } else if is_local_fleet {
            "RUN REMOTE PROOF (REMOTE ONLY)"
        } else {
            "RUN REMOTE PROOF"
        };
        let can_run_remote = self.prove_egglog_remote_action().is_ok();
        let remote_btn = iced::widget::button(
            iced::widget::text(remote_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, !is_local_fleet))
        .padding([7, 14])
        .on_press_maybe(can_run_remote.then_some(crate::shell::Message::RunEgglogRemote));

        let offline_btn = iced::widget::button(
            iced::widget::text("OFFLINE CHECK")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_local_fleet))
        .padding([7, 12])
        .on_press(crate::shell::Message::RunEgglogOffline);

        let mut control_items: Vec<iced::Element<'_, crate::shell::Message>> = vec![
            remote_btn.into(),
            offline_btn.into(),
            Self::egglog_sample_button(p, "WORKFLOW SAMPLE", crate::core::SAMPLE_EGGLOG_WORKFLOW),
            Self::egglog_sample_button(p, "MERGE SAMPLE", crate::core::SAMPLE_EGGLOG_MERGE),
        ];

        if is_local_fleet {
            control_items.extend(Self::local_fleet_controls(p));
        }

        crate::views::wrap_row(control_items)
            .spacing(8.0)
            .line_spacing(6.0)
            .into()
    }

    fn egglog_sample_button<'a>(
        p: crate::theme::KilnPalette,
        label: &'static str,
        sample: &'static str,
    ) -> iced::Element<'a, crate::shell::Message> {
        iced::widget::button(
            iced::widget::text(label)
                .font(crate::views::FONT_MONO)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::ghost_button_style(p))
        .padding([6, 10])
        .on_press(crate::shell::Message::LoadEgglogSample(sample))
        .into()
    }

    fn local_fleet_controls<'a>(
        p: crate::theme::KilnPalette,
    ) -> [iced::Element<'a, crate::shell::Message>; 2] {
        [
            iced::widget::button(
                iced::widget::text("SWITCH -> REMOTE")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, false))
            .padding([6, 10])
            .on_press(crate::shell::Message::SwitchEndpoint(
                crate::core::DEFAULT_REMOTE_URL.to_owned(),
            ))
            .into(),
            crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Warning,
                "REMOTE ONLY".to_owned(),
            ),
        ]
    }

    fn view_egglog_editor(
        &self,
        _p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        match &self.egglog_editor {
            Some(content) => iced::widget::text_editor(content)
                .on_action(crate::shell::Message::EgglogEdited)
                .style(crate::theme::editor_style())
                .font(crate::views::FONT_MONO)
                .height(iced::Length::Fixed(230.0))
                .into(),
            None => iced::widget::container(
                iced::widget::text(
                    "Egglog editor buffer is lazily allocated when this optional module is active.",
                )
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(crate::theme::EDITOR_MUTED),
            )
            .padding(14)
            .width(iced::Length::Fill)
            .style(crate::theme::terminal_panel_style())
            .into(),
        }
    }

    fn view_egglog_receipt(out: &str) -> iced::Element<'_, crate::shell::Message> {
        let (tone, badge_label) = crate::core::classify_egglog_output(out);
        let dark_p = crate::theme::KilnPalette::dark();
        iced::widget::container(
            iced::widget::column![
                iced::widget::row![
                    iced::widget::text("PROOF RECEIPT")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(crate::theme::EDITOR_MUTED),
                    crate::views::signal_badge(dark_p, tone, badge_label.to_owned()),
                    iced::widget::horizontal_space(),
                    iced::widget::button(
                        iced::widget::text("CLEAR")
                            .font(crate::views::FONT_MONO_BOLD)
                            .size(10)
                    )
                    .style(crate::theme::sidebar_control_button_style())
                    .padding([3, 8])
                    .on_press(crate::shell::Message::ClearEgglogOutput),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                iced::widget::horizontal_rule(1).style(crate::theme::sidebar_rule_style()),
                iced::widget::scrollable(
                    iced::widget::container(
                        iced::widget::text(out)
                            .font(crate::views::FONT_MONO)
                            .size(11)
                            .color(crate::theme::EDITOR_FG)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                            .width(iced::Length::Fill),
                    )
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 10.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .width(iced::Length::Fill),
                )
                .direction(iced::widget::scrollable::Direction::Vertical(
                    iced::widget::scrollable::Scrollbar::new()
                        .width(4)
                        .scroller_width(4)
                        .spacing(2),
                ))
                .style(crate::theme::sidebar_scrollable_style())
                .width(iced::Length::Fill)
                .height(iced::Length::Fixed(220.0)),
            ]
            .spacing(8),
        )
        .padding(14)
        .width(iced::Length::Fill)
        .style(crate::theme::terminal_panel_style())
        .into()
    }
}
