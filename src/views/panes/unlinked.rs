//! Unlinked active attempts section and shared prompt/interrupt button helpers.

impl crate::shell::CockpitApp {
    pub(super) fn push_attempt_action_buttons<'a>(
        &self,
        row: iced::widget::Row<'a, crate::shell::Message>,
        p: crate::theme::KilnPalette,
        attempt: &crate::core::AttemptRow,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::widget::Row<'a, crate::shell::Message> {
        let prompt_action = crate::core::prove_attempt_prompt(
            auth,
            &attempt.attempt_id,
            crate::core::attempt_effective_state(attempt),
            &attempt.agent_name,
            &self.nudge_text,
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::PromptAttempt {
                witness,
                agent_name: attempt.agent_name.clone(),
            })
        });
        let interrupt_action = crate::core::prove_attempt_interrupt(
            auth,
            &attempt.attempt_id,
            crate::core::attempt_effective_state(attempt),
            &attempt.agent_name,
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::InterruptAttempt {
                witness,
                agent_name: attempt.agent_name.clone(),
            })
        });

        row.push(
            iced::widget::button(
                iced::widget::text("PROMPT")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(prompt_action),
        )
        .push(
            iced::widget::button(
                iced::widget::text("INTERRUPT")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([5, 10])
            .on_press_maybe(interrupt_action),
        )
    }

    pub(super) fn view_unlinked_attempts_section<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        attempts: &[&'a crate::core::AttemptRow],
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut col = iced::widget::column![
            iced::widget::container(
                iced::widget::row![
                    iced::widget::text("UNLINKED ACTIVE ATTEMPTS")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(p.foreground),
                    iced::widget::horizontal_space(),
                    iced::widget::text(format!("{} ATTEMPTS", attempts.len()))
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                ]
                .align_y(iced::Alignment::Center),
            )
            .padding([6, 16])
            .width(iced::Length::Fill)
            .style(crate::theme::table_head_style(p)),
        ];

        for attempt in attempts {
            col = col
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(self.view_unlinked_attempt_row(p, attempt, auth));
        }

        col.into()
    }

    fn view_unlinked_attempt_row<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        attempt: &'a crate::core::AttemptRow,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let unlinked_title: Vec<iced::Element<'a, crate::shell::Message>> = vec![
            iced::widget::text(&attempt.agent_name)
                .font(crate::views::FONT_MONO_BOLD)
                .size(13)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
            crate::views::signal_badge(
                p,
                crate::core::classify_attempt_phase_tone(&attempt.phase),
                attempt.phase.to_uppercase(),
            ),
            iced::widget::text(format!(
                "{}@{}  #{}",
                attempt.kind, attempt.machine, attempt.fence
            ))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
        ];
        let base_row = iced::widget::row![
            iced::widget::column![
                crate::views::wrap_row(unlinked_title)
                    .spacing(8.0)
                    .line_spacing(4.0),
                iced::widget::text(&attempt.repository)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            ]
            .spacing(4)
            .width(iced::Length::Fill),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

        let attempt_row = self.push_attempt_action_buttons(base_row, p, attempt, auth);
        iced::widget::container(attempt_row)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }
}
