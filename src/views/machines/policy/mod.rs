//! Live SDLC policy reload and compute autoscaling control panel.

mod scale;

impl crate::shell::CockpitApp {
    pub(in crate::views::machines) fn view_live_sdlc_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let subtitle = if self.hud.debug_hud {
            "POST /V1/CONFIG/RELOAD · /V1/COMPUTE/SCALE/{PLAN,APPLY}"
        } else {
            "LIVE POLICY · AUTOSCALE"
        };
        let panel = iced::widget::column![
            crate::views::panel_header(p, "LIVE SDLC CONTROL & COMPUTE AUTOSCALING", subtitle),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            self.view_live_policy_section(p),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            self.view_compute_scale_section(p),
        ];

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_live_policy_section(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let is_auto_reconcile = self
            .live_policy
            .as_ref()
            .is_some_and(|lp| lp.autonomous_reconcile);
        let is_auto_remediate = self
            .live_policy
            .as_ref()
            .is_some_and(|lp| lp.auto_remediate);
        let policy_status = self.view_live_policy_badges(p);
        let policy_actions =
            self.build_live_policy_actions(p, is_auto_reconcile, is_auto_remediate);

        iced::widget::container(iced::widget::column![policy_status, policy_actions].spacing(8))
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_live_policy_badges(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut items: Vec<iced::Element<'_, crate::shell::Message>> = vec![
            iced::widget::text("LIVE POLICY")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        ];

        if let Some(lp) = &self.live_policy {
            let bool_badge = |is_on: bool, on_lbl: &str, off_lbl: &str| {
                let (tone, lbl) = if is_on {
                    (crate::theme::SignalTone::Success, on_lbl)
                } else {
                    (crate::theme::SignalTone::Queued, off_lbl)
                };
                crate::views::signal_badge(p, tone, lbl.to_owned())
            };
            items.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                format!("GEN:{}", lp.generation),
            ));
            items.push(bool_badge(
                lp.autonomous_reconcile,
                "RECONCILE:ON",
                "RECONCILE:OFF",
            ));
            items.push(bool_badge(
                lp.auto_remediate,
                "AUTO_REMEDIATE:ON",
                "AUTO_REMEDIATE:OFF",
            ));
            if !lp.machine_slot_overrides.is_empty() {
                items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Warning,
                    format!("OVERRIDES:{}", lp.machine_slot_overrides.len()),
                ));
            }
        } else {
            items.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Queued,
                "UNSYNCED (CLICK RELOAD DISK)".to_owned(),
            ));
        }

        crate::views::wrap_row(items)
            .spacing(8.0)
            .line_spacing(4.0)
            .into()
    }

    fn build_live_policy_actions(
        &self,
        p: crate::theme::KilnPalette,
        is_auto_reconcile: bool,
        is_auto_remediate: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let reconcile_msg = Self::prove_reload_mutation(
            &auth,
            crate::core::LivePolicyReloadMode::Reconcile,
            Some(!is_auto_reconcile),
            None,
            false,
        );
        let remediate_msg = Self::prove_reload_mutation(
            &auth,
            crate::core::LivePolicyReloadMode::Remediate,
            None,
            Some(!is_auto_remediate),
            false,
        );
        let reload_msg = Self::prove_reload_mutation(
            &auth,
            crate::core::LivePolicyReloadMode::ReloadDisk,
            None,
            None,
            true,
        );
        crate::views::wrap_row(vec![
            Self::policy_toggle_btn(
                p,
                if is_auto_reconcile {
                    "RECONCILE: ON"
                } else {
                    "RECONCILE: OFF"
                },
                is_auto_reconcile,
                reconcile_msg,
            ),
            Self::policy_toggle_btn(
                p,
                if is_auto_remediate {
                    "REMEDIATE: ON"
                } else {
                    "REMEDIATE: OFF"
                },
                is_auto_remediate,
                remediate_msg,
            ),
            iced::widget::button(
                iced::widget::text("RELOAD DISK")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([5, 10])
            .on_press_maybe(reload_msg)
            .into(),
        ])
        .spacing(8.0)
        .line_spacing(6.0)
        .into()
    }

    fn prove_reload_mutation(
        auth: &crate::core::CallerAuthContext<'_>,
        mode: crate::core::LivePolicyReloadMode,
        autonomous_reconcile: Option<bool>,
        auto_remediate: Option<bool>,
        reload_from_disk: bool,
    ) -> Option<crate::shell::Message> {
        crate::core::prove_live_policy_reload(auth, mode)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(crate::core::PendingMutation::ReloadConfig {
                    witness,
                    machine_slot: None,
                    autonomous_reconcile,
                    auto_remediate,
                    reload_from_disk,
                })
            })
    }

    fn policy_toggle_btn<'a>(
        p: crate::theme::KilnPalette,
        label: &'static str,
        is_primary: bool,
        msg: Option<crate::shell::Message>,
    ) -> iced::Element<'a, crate::shell::Message> {
        iced::widget::button(
            iced::widget::text(label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_primary))
        .padding([5, 10])
        .on_press_maybe(msg)
        .into()
    }
}
