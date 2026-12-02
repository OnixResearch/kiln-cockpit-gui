//! Five-column KPI summary bar rendered at the top of the active workspace view.

impl crate::shell::CockpitApp {
    pub(crate) fn render_metrics_bar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let avail_hosts = self
            .snapshot
            .machines
            .iter()
            .filter(|m| m.health.eq_ignore_ascii_case("available") && !m.draining)
            .count();
        let blocked_work = self.snapshot.work.iter().filter(|w| w.blocked).count();
        let active_attempts = crate::core::active_attempt_count(&self.snapshot.attempts);
        let (rv_fin_val, rv_fin_color) = self.rv_finalizer_metric(p);
        let work_val = if blocked_work > 0 {
            format!("{} ({blocked_work}B)", self.snapshot.work.len())
        } else {
            format!("{}", self.snapshot.work.len())
        };
        let hosts_color = if avail_hosts > 0 { p.success } else { p.danger };
        let attempts_color = if active_attempts > 0 {
            p.info
        } else {
            p.foreground
        };
        let sep = || iced::widget::vertical_rule(1).style(crate::theme::hairline_rule_style(p));
        let bar = iced::widget::row![
            crate::views::metric_cell(
                p,
                "HOSTS",
                format!("{avail_hosts} / {}", self.snapshot.machines.len()),
                hosts_color,
            ),
            sep(),
            crate::views::metric_cell(
                p,
                "CLAIMS",
                format!("{}", self.snapshot.claims.len()),
                p.foreground,
            ),
            sep(),
            crate::views::metric_cell(p, "WORK", work_val, p.foreground),
            sep(),
            crate::views::metric_cell(
                p,
                "ATTEMPTS",
                format!("{active_attempts} / {}", self.snapshot.panes.len()),
                attempts_color,
            ),
            sep(),
            crate::views::metric_cell(p, "RV / FIN", rv_fin_val, rv_fin_color),
        ]
        .height(iced::Length::Fixed(72.0))
        .width(iced::Length::Fill);
        iced::widget::container(bar)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn rv_finalizer_metric(&self, p: crate::theme::KilnPalette) -> (String, iced::Color) {
        let active_finalizers = self.snapshot.finalizers.len();
        let stuck_finalizers = self
            .snapshot
            .finalizers
            .iter()
            .filter(|f| f.phase.eq_ignore_ascii_case("finalizer_stuck"))
            .count();
        let value = if stuck_finalizers > 0 {
            format!(
                "RV:{} · {active_finalizers} ({stuck_finalizers}!)",
                self.snapshot.head_rv
            )
        } else {
            format!("RV:{} · F:{active_finalizers}", self.snapshot.head_rv)
        };
        let color = if stuck_finalizers > 0 {
            p.danger
        } else if active_finalizers > 0 {
            p.warning
        } else {
            p.foreground
        };
        (value, color)
    }
}
