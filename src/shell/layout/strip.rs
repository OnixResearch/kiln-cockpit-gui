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

/// Count live Herdr panes currently classified as `WORKING`.
#[must_use]
pub(super) fn working_herdr_pane_count(
    panes: &[crate::core::PaneRow],
    pane_meta: &std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
) -> usize {
    panes
        .iter()
        .filter(|pane| {
            let key = crate::core::pane_meta_key(&pane.machine, &pane.pane_id);
            let meta = pane_meta.get(&key);
            let (label, _) = crate::core::classify_herdr_pane_badge(
                meta.and_then(|m| m.agent_status.as_deref()),
                meta.is_none_or(|m| m.seen),
            );
            label == "WORKING"
        })
        .count()
}

/// Effective live active count for the top `ATTEMPTS` KPI and `07 LIVE PANES` rail badge:
/// `max(active_attempts, working_herdr_panes)`.
#[must_use]
pub(super) fn live_active_pane_count(
    attempts: &[crate::core::AttemptRow],
    panes: &[crate::core::PaneRow],
    pane_meta: &std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
) -> usize {
    let active_attempts = crate::core::active_attempt_count(attempts);
    let working_panes = working_herdr_pane_count(panes, pane_meta);
    active_attempts.max(working_panes)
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
        let live_active = live_active_pane_count(
            &self.snapshot.attempts,
            &self.snapshot.panes,
            &self.snapshot.pane_meta,
        );
        let hosts_color = if avail_hosts > 0 { p.success } else { p.danger };
        let inbox_color = if is_inbox_critical {
            p.danger
        } else {
            p.foreground
        };
        let attempts_color = if live_active > 0 {
            p.info
        } else {
            p.foreground
        };
        let blocked = (blocked_work > 0).then(|| (format!("· {blocked_work}B"), p.warning));
        let hosts = format!("{avail_hosts}/{}", self.snapshot.machines.len());
        let claims = format!("{}", self.snapshot.claims.len());
        let work = format!("{}", self.snapshot.work.len());
        let attempts = format!("{live_active}/{}", self.snapshot.panes.len());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pane(machine: &str, pane_id: &str) -> crate::core::PaneRow {
        crate::core::PaneRow {
            machine: machine.to_owned(),
            pane_id: pane_id.to_owned(),
            command: "omp".to_owned(),
            title: pane_id.to_owned(),
            ..crate::core::PaneRow::default()
        }
    }

    fn sample_meta(machine: &str, pane_id: &str, status: &str) -> crate::core::HerdrPaneMeta {
        crate::core::HerdrPaneMeta {
            machine: machine.to_owned(),
            pane_id: pane_id.to_owned(),
            agent_status: Some(status.to_owned()),
            seen: true,
            ..crate::core::HerdrPaneMeta::default()
        }
    }

    #[test]
    fn live_active_pane_count_takes_max_of_active_attempts_and_working_herdr_panes() {
        let panes = vec![
            sample_pane("britton-desktop", "t1"),
            sample_pane("britton-desktop", "t2"),
            sample_pane("aspen3", "t3"),
            sample_pane("aspen3", "t4"),
            sample_pane("aspen3", "t5"),
        ];
        let mut meta = std::collections::BTreeMap::new();
        for (m, pid, st) in [
            ("britton-desktop", "t1", "working"),
            ("britton-desktop", "t2", "running"),
            ("aspen3", "t3", "done"),
            ("aspen3", "t4", "working"),
            ("aspen3", "t5", "idle"),
        ] {
            let _ = meta.insert(
                crate::core::pane_meta_key(m, pid),
                sample_meta(m, pid, st),
            );
        }

        // 0 attempts + 3 WORKING panes -> 3
        assert_eq!(working_herdr_pane_count(&panes, &meta), 3);
        assert_eq!(live_active_pane_count(&[], &panes, &meta), 3);

        // 1 active attempt + 3 WORKING panes -> 3
        let one_active = vec![crate::core::AttemptRow {
            state: "running".to_owned(),
            ..crate::core::AttemptRow::default()
        }];
        assert_eq!(live_active_pane_count(&one_active, &panes, &meta), 3);

        // 4 active attempts + 3 WORKING panes -> 4
        let four_active = vec![
            crate::core::AttemptRow {
                state: "running".to_owned(),
                ..crate::core::AttemptRow::default()
            };
            4
        ];
        assert_eq!(live_active_pane_count(&four_active, &panes, &meta), 4);

        // Terminal attempts do not count
        let terminal_only = vec![crate::core::AttemptRow {
            state: "verified".to_owned(),
            ..crate::core::AttemptRow::default()
        }];
        assert_eq!(live_active_pane_count(&terminal_only, &[], &meta), 0);
    }
}
