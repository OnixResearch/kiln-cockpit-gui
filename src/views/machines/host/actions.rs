//! Proof-gated PAUSE/RESUME and DRAIN/UNDRAIN controls for one ledger row.

impl crate::shell::CockpitApp {
    /// Witness-backed `(pause/resume, drain/undrain)` requests; `None` when the caller
    /// cannot produce the matching action witness.
    pub(super) fn ledger_action_msgs(
        machine: &crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
        unavailable_hosts: &std::collections::BTreeSet<String>,
    ) -> super::ActionMsgs {
        let drain_msg = crate::core::prove_machine_drain(auth, &machine.name, !machine.draining)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(crate::core::PendingMutation::DrainMachine {
                    witness,
                })
            });
        (
            Self::ledger_pause_msg(machine, auth, unavailable_hosts),
            drain_msg,
        )
    }

    /// Pause/resume (secondary) and drain/undrain (crimson outline) buttons.
    pub(super) fn ledger_pause_drain<'a>(
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
        (pause_resume_msg, drain_msg): super::ActionMsgs,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_paused = machine.pause_reason.is_some();
        iced::widget::row![
            iced::widget::button(
                iced::widget::text(if is_paused { "RESUME" } else { "PAUSE" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([3, 9])
            .on_press_maybe(pause_resume_msg),
            iced::widget::button(
                iced::widget::text(if machine.draining { "UNDRAIN" } else { "DRAIN" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([3, 9])
            .on_press_maybe(drain_msg),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// Witness-backed resume request when paused, otherwise a pause request.
    fn ledger_pause_msg(
        machine: &crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
        unavailable_hosts: &std::collections::BTreeSet<String>,
    ) -> Option<crate::shell::Message> {
        if machine.pause_reason.is_some() {
            let is_degraded = crate::core::machine_is_degraded(machine);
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
        }
    }
}
