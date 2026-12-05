//! Machines, live SDLC policy, Slurm cluster, OIDC identity, reconcile plan, and finalizers view.

mod cleanup;
mod cluster;
mod host;
mod mantle;
pub(crate) mod mission;
mod oidc;
mod plan;
mod policy;
mod submit;

impl crate::shell::CockpitApp {
    pub(crate) fn view_machines(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        iced::widget::column![
            self.view_active_agents_mission_panel(p),
            self.view_machine_ledger_panel(p),
            self.view_fleet_pulse_feeds_row(p),
            self.view_mantle_executor_panel(p),
            self.view_live_sdlc_panel(p),
            self.view_slurm_cluster_panel(p),
            self.view_workload_identity_panel(p),
            self.view_reconcile_plan_panel(p),
            self.view_finalizers_panel(p),
        ]
        .spacing(12)
        .into()
    }

    /// Dense single-row-per-host ledger with inline expandable detail drawers.
    fn view_machine_ledger_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let unavailable_hosts = crate::core::unavailable_machine_names(&self.snapshot.machines);
        let now_ms = crate::client::unix_now_ms();
        let visible: Vec<&crate::core::MachineRow> = self
            .snapshot
            .machines
            .iter()
            .filter(|machine| crate::core::machine_matches_filter(machine, &self.filter))
            .collect();

        let mut rows = iced::widget::column![
            crate::views::panel_header(
                p,
                "ENROLLED MACHINES · LEDGER",
                format!("{} HOSTS · 60S TELEMETRY", visible.len()),
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        rows = if visible.is_empty() {
            rows.push(ledger_empty_notice(p))
        } else if self.hud.rail_compact {
            rows
        } else {
            rows.push(Self::view_ledger_columns(p)).push(
                iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            )
        };

        for (index, machine) in visible.into_iter().enumerate() {
            if index > 0 {
                rows = rows.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            rows = rows.push(self.view_ledger_entry(
                p,
                machine,
                &auth,
                &unavailable_hosts,
                now_ms,
            ));
        }

        iced::widget::container(rows)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }
}

/// Muted placeholder shown when the filter hides every enrolled host.
fn ledger_empty_notice<'a>(
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text("NO MATCHING HOSTS")
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground),
    )
    .padding(16)
    .into()
}
