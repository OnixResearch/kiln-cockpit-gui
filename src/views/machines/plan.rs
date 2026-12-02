//! Dry-run reconcile plan and remediation policy probe/apply panel.

impl crate::shell::CockpitApp {
    pub(super) fn view_reconcile_plan_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let plan_body = match &self.snapshot.reconcile_plan {
            Some(plan) => Self::view_reconcile_plan_body(p, plan),
            None => iced::widget::container(
                iced::widget::text("Reconcile plan unavailable (endpoint 404 or disconnected).")
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            )
            .padding([12, 16])
            .width(iced::Length::Fill)
            .into(),
        };

        let panel = iced::widget::column![
            crate::views::panel_header(
                p,
                "DRY-RUN RECONCILE & REMEDIATION PLAN",
                "GET /V1/RECONCILE/PLAN · POST /V1/REMEDIATE/{PLAN,APPLY}",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            plan_body,
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            self.view_remediation_section(p),
        ];

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_reconcile_plan_body<'a>(
        p: crate::theme::KilnPalette,
        plan: &'a crate::core::ReconcilePlanSummary,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mode_badge = crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            if plan.dry_run {
                "DRY_RUN".to_owned()
            } else {
                "LIVE_PLAN".to_owned()
            },
        );
        let status_badge = if plan.halted {
            crate::views::signal_badge(p, crate::theme::SignalTone::Danger, "HALTED".to_owned())
        } else {
            crate::views::signal_badge(p, crate::theme::SignalTone::Success, "READY".to_owned())
        };
        let summary_row = crate::views::wrap_row(vec![
            mode_badge,
            status_badge,
            iced::widget::text(format!(
                "DRIFT ACTIONS: {}  ·  FINALIZER ACTIONS: {}",
                plan.drift_action_count, plan.finalizer_action_count
            ))
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
        ])
        .spacing(10.0)
        .line_spacing(4.0);

        let breakdown_row = iced::widget::text(format!(
            "HOSTS: IN_SYNC {} · DRIFTED {} · DEGRADED {}  |  ATTEMPTS: TERM {} · STUCK {}",
            plan.in_sync_count,
            plan.drifted_count,
            plan.degraded_count,
            plan.terminating_attempts,
            plan.stuck_attempts,
        ))
        .font(crate::views::FONT_MONO)
        .size(11)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph);

        let mut body = iced::widget::column![summary_row, breakdown_row].spacing(6);
        if let Some(reason) = &plan.halt_reason {
            body = body.push(
                iced::widget::text(format!("HALT REASON: {reason}"))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.danger),
            );
        }
        iced::widget::container(body)
            .padding([12, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_remediation_section(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let remediation_info = self.view_remediation_info_row(p);
        let remediation_error_summary = self.remediation_preview.as_ref().map_or_else(
            || "cockpit operator remediation trigger".to_owned(),
            |preview| preview.reason.clone(),
        );
        let auth = self.caller_auth_context();
        let apply_remediation_msg =
            crate::core::prove_remediation_apply(&auth, "onixresearch/kiln")
                .ok()
                .map(|witness| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::ApplyRemediation {
                            witness,
                            repository: "onixresearch/kiln".to_owned(),
                            branch: "main".to_owned(),
                            revision: "HEAD".to_owned(),
                            candidate_id: "cockpit-live-remediate".to_owned(),
                            gate_name: "cargo-test".to_owned(),
                            error_summary: remediation_error_summary,
                        },
                    )
                });
        let remediation_actions = crate::views::wrap_row(vec![
            iced::widget::button(
                iced::widget::text("PREVIEW")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(crate::shell::Message::PreviewRemediation)
            .into(),
            iced::widget::button(
                iced::widget::text("APPLY REMEDIATION")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(apply_remediation_msg)
            .into(),
        ])
        .spacing(8.0)
        .line_spacing(6.0);

        iced::widget::container(
            iced::widget::column![remediation_info, remediation_actions].spacing(8),
        )
        .padding([10, 16])
        .width(iced::Length::Fill)
        .into()
    }

    fn view_remediation_info_row(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut info = iced::widget::row![
            iced::widget::text("REMEDIATION")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

        if let Some(preview) = &self.remediation_preview {
            let tone = match preview.action.as_str() {
                "enqueue_repair_work" => crate::theme::SignalTone::Success,
                "escalate_operator" => crate::theme::SignalTone::Danger,
                "defer_cooldown" | "skip_active_duplicate" => crate::theme::SignalTone::Warning,
                _ => crate::theme::SignalTone::Queued,
            };
            info = info
                .push(crate::views::signal_badge(
                    p,
                    tone,
                    preview.action.to_uppercase(),
                ))
                .push(
                    iced::widget::text(format!(
                        "{}  ·  {}",
                        crate::core::abbreviate_id(&preview.fingerprint, 12),
                        preview.reason
                    ))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.foreground)
                    .width(iced::Length::Fill),
                );
        } else {
            info = info.push(
                iced::widget::text("Zero side-effects policy probe.")
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .width(iced::Length::Fill),
            );
        }
        info.into()
    }
}
