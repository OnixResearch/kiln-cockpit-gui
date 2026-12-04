//! One-row telemetry bar at the top of the workspace and shared rail module counters.

/// Muted mono label + bold mono value on one line, spread across the bar on desktop
/// or compact shrink-wrapped on narrow mobile viewports.
fn telemetry_cell<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
    value: String,
    color: iced::Color,
    extra: Option<(String, iced::Color)>,
    compact: bool,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text(label)
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::text(value)
            .font(crate::views::FONT_MONO_BOLD)
            .size(if compact { 11 } else { 12 })
            .color(color)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .push_maybe(extra.map(|(text, tone)| {
        iced::widget::text(text)
            .font(crate::views::FONT_MONO_BOLD)
            .size(if compact { 11 } else { 12 })
            .color(tone)
            .wrapping(iced::widget::text::Wrapping::None)
    }))
    .spacing(if compact { 4 } else { 6 })
    .padding(if compact { [3, 6] } else { [0, 12] })
    .align_y(iced::Alignment::Center)
    .width(if compact {
        iced::Length::Shrink
    } else {
        iced::Length::Fill
    })
    .into()
}

/// A machine reports a drift state other than in-sync/unknown.
fn is_drifting(machine: &crate::core::MachineRow) -> bool {
    machine.drift_state.as_deref().is_some_and(|state| {
        let state = state.trim();
        !(state.is_empty()
            || state.eq_ignore_ascii_case("in_sync")
            || state.eq_ignore_ascii_case("unknown"))
    })
}

impl crate::shell::CockpitApp {
    pub(crate) fn render_metrics_bar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let compact = self.hud.rail_compact;
        if compact {
            let wrapped = crate::views::wrap_row(self.telemetry_cells(p, true))
                .spacing(6.0)
                .line_spacing(4.0);
            return iced::widget::container(wrapped)
                .padding([4, 6])
                .width(iced::Length::Fill)
                .style(crate::theme::framed_panel_style(p))
                .into();
        }
        let mut bar = iced::widget::row![]
            .height(iced::Length::Fixed(34.0))
            .align_y(iced::Alignment::Center)
            .width(iced::Length::Fill);
        for (idx, cell) in self.telemetry_cells(p, false).into_iter().enumerate() {
            if idx > 0 {
                bar = bar.push(
                    iced::widget::vertical_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            bar = bar.push(cell);
        }
        iced::widget::container(bar)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    /// `HOSTS · INBOX · CLAIMS · WORK · ATTEMPTS` telemetry cells in bar order.
    fn telemetry_cells(
        &self,
        p: crate::theme::KilnPalette,
        compact: bool,
    ) -> Vec<iced::Element<'_, crate::shell::Message>> {
        let avail_hosts = self
            .snapshot
            .machines
            .iter()
            .filter(|m| m.health.eq_ignore_ascii_case("available") && !m.draining)
            .count();
        let inbox = crate::core::upgrade::build_inbox_items(&self.snapshot);
        let is_inbox_critical = inbox
            .iter()
            .any(|item| item.urgency == crate::core::upgrade::InboxUrgency::Critical);
        let blocked_work = self.snapshot.work.iter().filter(|w| w.blocked).count();
        let active_attempts = crate::core::active_attempt_count(&self.snapshot.attempts);
        let hosts_color = if avail_hosts > 0 { p.success } else { p.danger };
        let inbox_color = if is_inbox_critical {
            p.danger
        } else {
            p.foreground
        };
        let attempts_color = if active_attempts > 0 {
            p.info
        } else {
            p.foreground
        };
        let blocked = (blocked_work > 0).then(|| (format!("· {blocked_work}B"), p.warning));
        let hosts = format!("{avail_hosts}/{}", self.snapshot.machines.len());
        let claims = format!("{}", self.snapshot.claims.len());
        let work = format!("{}", self.snapshot.work.len());
        let attempts = format!("{active_attempts}/{}", self.snapshot.panes.len());
        vec![
            telemetry_cell(p, "HOSTS", hosts, hosts_color, None, compact),
            telemetry_cell(
                p,
                "INBOX",
                format!("{}", inbox.len()),
                inbox_color,
                None,
                compact,
            ),
            telemetry_cell(p, "CLAIMS", claims, p.foreground, None, compact),
            telemetry_cell(p, "WORK", work, p.foreground, blocked, compact),
            telemetry_cell(p, "ATTEMPTS", attempts, attempts_color, None, compact),
        ]
    }

    /// Rail urgency pip: crimson on INBOX while open decisions are critical, amber on
    /// MACHINES while any host is overloaded or drifted.
    pub(super) fn nav_pip(
        &self,
        p: crate::theme::KilnPalette,
        tab: crate::core::CockpitTab,
    ) -> Option<iced::Color> {
        match tab {
            crate::core::CockpitTab::Factory => self
                .snapshot
                .machines
                .iter()
                .any(|m| m.overloaded || !m.health.eq_ignore_ascii_case("available"))
                .then_some(crate::theme::BRAND_RED),
            crate::core::CockpitTab::Inbox => crate::core::upgrade::build_inbox_items(&self.snapshot)
                .iter()
                .any(|item| item.urgency == crate::core::upgrade::InboxUrgency::Critical)
                .then_some(crate::theme::BRAND_RED),
            crate::core::CockpitTab::Machines => self
                .snapshot
                .machines
                .iter()
                .any(|m| m.overloaded || is_drifting(m))
                .then_some(p.warning),
            crate::core::CockpitTab::Panes => self
                .snapshot
                .pane_meta
                .values()
                .any(|m| {
                    m.agent_status.as_deref().is_some_and(|s| {
                        let low = s.trim().to_ascii_lowercase();
                        matches!(low.as_str(), "blocked" | "needs_attention" | "error" | "failed")
                    })
                })
                .then_some(crate::theme::BRAND_RED),
            crate::core::CockpitTab::Claims
            | crate::core::CockpitTab::Work
            | crate::core::CockpitTab::MergeQueue
            | crate::core::CockpitTab::Cairn
            | crate::core::CockpitTab::Editor
            | crate::core::CockpitTab::Egglog => None,
        }
    }

    /// Rail count badge for one module tab.
    pub(super) fn sidebar_tab_count(
        &self,
        tab: crate::core::CockpitTab,
        active_attempts: usize,
    ) -> String {
        match tab {
            crate::core::CockpitTab::Factory => "MAP".to_owned(),
            crate::core::CockpitTab::Machines => format!("{}", self.snapshot.machines.len()),
            crate::core::CockpitTab::Inbox => {
                format!(
                    "{}",
                    crate::core::upgrade::build_inbox_items(&self.snapshot).len()
                )
            }
            crate::core::CockpitTab::Claims => {
                if self.snapshot.tokens.is_empty() {
                    format!("{}", self.snapshot.claims.len())
                } else {
                    format!(
                        "{}/{}",
                        self.snapshot.claims.len(),
                        self.snapshot.tokens.len()
                    )
                }
            }
            crate::core::CockpitTab::Work => {
                if self.snapshot.approvals.is_empty() {
                    format!("{}", self.snapshot.work.len())
                } else {
                    format!(
                        "{}/{}",
                        self.snapshot.work.len(),
                        self.snapshot.approvals.len()
                    )
                }
            }
            crate::core::CockpitTab::MergeQueue => {
                crate::core::format_merge_queue_sidebar_badge(self.snapshot.merge_train.as_ref())
            }
            crate::core::CockpitTab::Panes => {
                format!("{active_attempts}/{}", self.snapshot.panes.len())
            }
            crate::core::CockpitTab::Cairn => {
                let counts = crate::core::summarize_cairn_stages(&self.snapshot.cairn_changes);
                format!("{}", counts.total_active)
            }
            crate::core::CockpitTab::Editor => {
                format!("{}", self.graph_editor.graph().node_count())
            }
            crate::core::CockpitTab::Egglog => "EGG".to_owned(),
        }
    }
}
