//! Lifecycle finalizers panel with force-clear reason bar and per-key controls.

impl crate::shell::CockpitApp {
    pub(super) fn view_finalizers_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut panel = iced::widget::column![
            crate::views::panel_header(
                p,
                "LIFECYCLE FINALIZERS",
                "TERMINATING & STUCK CLEANUP OBLIGATIONS · POST /V1/FINALIZERS/{ID}/FORCE-CLEAR",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        if self.snapshot.finalizers.is_empty() {
            panel = panel.push(
                iced::widget::container(
                    iced::widget::text("No active or stuck lifecycle finalizers.")
                        .font(crate::views::FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(iced::Length::Fill),
            );
        } else {
            let reason_bar = iced::widget::container(
                iced::widget::row![
                    iced::widget::text("FORCE-CLEAR REASON")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground),
                    iced::widget::text_input(
                        "Single-line operator reason for force-clear…",
                        &self.finalizer_reason,
                    )
                    .style(crate::theme::input_style(p))
                    .on_input(crate::shell::Message::FinalizerReasonChanged)
                    .width(iced::Length::Fill)
                    .padding([6, 10])
                    .size(11),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center),
            )
            .padding([8, 16])
            .width(iced::Length::Fill);

            panel = panel
                .push(reason_bar)
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));

            for (idx, fin) in self.snapshot.finalizers.iter().enumerate() {
                if idx > 0 {
                    panel = panel.push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    );
                }
                panel = panel.push(self.view_finalizer_row(p, fin));
            }
        }

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_finalizer_row<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        fin: &'a crate::core::FinalizerRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_stuck = fin.phase.eq_ignore_ascii_case("finalizer_stuck");
        let is_terminal = fin.phase.eq_ignore_ascii_case("terminal");
        let tone = if is_stuck {
            crate::theme::SignalTone::Danger
        } else if is_terminal {
            crate::theme::SignalTone::Success
        } else {
            crate::theme::SignalTone::Warning
        };

        let fin_header = iced::widget::row![
            iced::widget::text(crate::core::abbreviate_id(&fin.attempt, 20))
                .font(crate::views::FONT_MONO_BOLD)
                .size(12)
                .color(p.foreground),
            crate::views::signal_badge(p, tone, fin.phase.to_uppercase()),
            iced::widget::text(format!("PENDING: {}", fin.pending_count))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        let mut row_col = iced::widget::column![fin_header].spacing(6);
        if fin.stuck_key.is_some() || fin.last_error.is_some() {
            let detail = format!(
                "{}{}",
                fin.stuck_key
                    .as_deref()
                    .map_or_else(String::new, |k| format!("stuck_key={k}  ")),
                fin.last_error.as_deref().unwrap_or(""),
            );
            row_col = row_col.push(
                iced::widget::text(detail)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(if is_stuck {
                        p.danger
                    } else {
                        p.muted_foreground
                    }),
            );
        }

        let clearable =
            crate::core::finalizer_clearable_keys(fin, &self.snapshot.finalizer_pending_keys);
        if !clearable.is_empty() {
            row_col = row_col.push(self.view_finalizer_clear_actions(p, fin, &clearable));
        }

        iced::widget::container(row_col)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_finalizer_clear_actions<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        fin: &'a crate::core::FinalizerRow,
        clearable: &[String],
    ) -> iced::Element<'a, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let pending_refs: Vec<&str> = clearable.iter().map(String::as_str).collect();
        let mut action_items: Vec<iced::Element<'a, crate::shell::Message>> =
            Vec::with_capacity(clearable.len());
        for key in clearable {
            let clear_msg = crate::core::prove_finalizer_force_clear(
                &auth,
                &kiln_fleet_core::action_witnesses::FinalizerForceClearInput {
                    attempt_id: &fin.attempt,
                    phase: &fin.phase,
                    pending: &pending_refs,
                    key,
                    reason: &self.finalizer_reason,
                },
            )
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(
                    crate::core::PendingMutation::ForceClearFinalizer { witness },
                )
            });
            action_items.push(
                iced::widget::button(
                    iced::widget::text(format!("FORCE CLEAR {key}"))
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::danger_button_style(p))
                .padding([4, 9])
                .on_press_maybe(clear_msg)
                .into(),
            );
        }
        crate::views::wrap_row(action_items)
            .spacing(8.0)
            .line_spacing(6.0)
            .into()
    }
}
