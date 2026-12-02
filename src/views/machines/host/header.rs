//! Host card header with health/drift badges and pause/drain actions.

impl crate::shell::CockpitApp {
    pub(super) fn view_machine_card_header<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
        unavailable_hosts: &std::collections::BTreeSet<String>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_paused = machine.pause_reason.is_some();
        let is_degraded = crate::core::machine_is_degraded(machine);
        let identity_items = Self::build_machine_identity_items(p, machine, is_paused);
        let pause_resume_msg = if is_paused {
            crate::core::prove_machine_resume(auth, &machine.name, is_degraded)
                .ok()
                .map(|witness| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::ResumeMachine { witness },
                    )
                })
        } else {
            crate::core::prove_machine_pause(auth, &machine.name, &[], unavailable_hosts)
                .ok()
                .map(|witness| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::PauseMachine {
                            witness,
                            reason: "kiln-cockpit-gui operator pause".to_owned(),
                        },
                    )
                })
        };
        let drain_msg = crate::core::prove_machine_drain(auth, &machine.name, !machine.draining)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(crate::core::PendingMutation::DrainMachine {
                    witness,
                })
            });

        iced::widget::row![
            crate::views::wrap_row(identity_items)
                .spacing(8.0)
                .line_spacing(4.0),
            iced::widget::button(
                iced::widget::text(if is_paused { "RESUME" } else { "PAUSE" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_paused))
            .padding([5, 11])
            .on_press_maybe(pause_resume_msg),
            iced::widget::button(
                iced::widget::text(if machine.draining { "UNDRAIN" } else { "DRAIN" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, machine.draining))
            .padding([5, 11])
            .on_press_maybe(drain_msg),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill)
        .into()
    }

    fn build_machine_identity_items<'a>(
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        is_paused: bool,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let (state_label, tone) = if is_paused {
            ("PAUSED", crate::theme::SignalTone::Warning)
        } else if machine.draining {
            ("DRAINING", crate::theme::SignalTone::Warning)
        } else if machine.overloaded {
            ("OVERLOADED", crate::theme::SignalTone::Danger)
        } else if machine.health.eq_ignore_ascii_case("available") {
            ("AVAILABLE", crate::theme::SignalTone::Success)
        } else {
            ("UNAVAILABLE", crate::theme::SignalTone::Danger)
        };

        let mut items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
            iced::widget::text(&machine.name)
                .font(crate::views::FONT_MONO_BOLD)
                .size(15)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
            crate::views::signal_badge(p, tone, state_label.to_owned()),
        ];

        if let Some(drift) = &machine.drift_state {
            let (drift_label, drift_tone) = match drift.as_str() {
                "in_sync" => ("IN_SYNC".to_owned(), crate::theme::SignalTone::Success),
                "drifted" => ("DRIFTED".to_owned(), crate::theme::SignalTone::Warning),
                "degraded" => ("DEGRADED".to_owned(), crate::theme::SignalTone::Danger),
                "unknown" => (
                    "DRIFT: UNKNOWN".to_owned(),
                    crate::theme::SignalTone::Queued,
                ),
                other => (
                    format!("DRIFT: {}", other.to_uppercase()),
                    crate::theme::SignalTone::Queued,
                ),
            };
            items.push(crate::views::signal_badge(p, drift_tone, drift_label));
        }
        if is_paused && machine.draining {
            items.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Warning,
                "[PAUSED]".to_owned(),
            ));
        }
        items
    }
}
