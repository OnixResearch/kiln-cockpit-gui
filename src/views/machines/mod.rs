//! Machines, live SDLC policy, Slurm cluster, OIDC identity, reconcile plan, and finalizers view.

mod cleanup;
mod cluster;
mod host;
mod oidc;
mod plan;
mod policy;
mod submit;

impl crate::shell::CockpitApp {
    pub(crate) fn view_machines(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut rows = iced::widget::column![
            crate::views::panel_header(
                p,
                "ENROLLED MACHINES & LIVE RESOURCE PRESSURE",
                "60 FPS DEMAND-DRIVEN TELEMETRY",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        let auth = self.caller_auth_context();
        let unavailable_hosts = crate::core::unavailable_machine_names(&self.snapshot.machines);
        let mut count = 0usize;
        for machine in &self.snapshot.machines {
            if !crate::core::machine_matches_filter(machine, &self.filter) {
                continue;
            }
            if count > 0 {
                rows = rows.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            count += 1;
            rows = rows.push(self.view_machine_card(p, machine, &auth, &unavailable_hosts));
        }

        if count == 0 {
            rows = rows.push(
                iced::widget::container(
                    iced::widget::text("No matching hosts.")
                        .font(crate::views::FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let machines_panel = iced::widget::container(rows)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p));

        iced::widget::column![
            machines_panel,
            self.view_live_sdlc_panel(p),
            self.view_slurm_cluster_panel(p),
            self.view_workload_identity_panel(p),
            self.view_reconcile_plan_panel(p),
            self.view_finalizers_panel(p),
        ]
        .spacing(12)
        .into()
    }
}
