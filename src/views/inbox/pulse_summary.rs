//! Compact FLEET PULSE SUMMARY card shown beneath NEEDS ATTENTION on the Inbox tab.

const MAX_INBOX_ANNOUNCE_ITEMS: usize = 5;

/// Pure projection of live fleet pulse metrics and recent `bots.announce` items for Inbox.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct InboxPulseSummary {
    pub(super) has_pulse: bool,
    pub(super) active_agents: usize,
    pub(super) live_sessions: u64,
    pub(super) cas_online_hosts: usize,
    pub(super) total_hosts: usize,
    pub(super) announcements: Vec<String>,
}

/// Derive live Inbox fleet summary from an optional [`crate::core::FleetPulseSnapshot`].
#[must_use]
pub(super) fn summarize_inbox_pulse(
    pulse: Option<&crate::core::FleetPulseSnapshot>,
) -> InboxPulseSummary {
    let Some(fp) = pulse else {
        return InboxPulseSummary::default();
    };
    let host_agents_sum: usize = fp
        .hosts
        .iter()
        .fold(0usize, |acc, h| acc.saturating_add(h.active_agents));
    let active_agents = fp.active_agents.len().max(host_agents_sum);
    let live_sessions = fp
        .hosts
        .iter()
        .fold(0u64, |acc, h| acc.saturating_add(h.sessions));
    let cas_online_hosts = fp.hosts.iter().filter(|h| h.cas_http_online).count();
    let total_hosts = fp.hosts.len();

    let mut announce_items: Vec<&crate::core::SwarmNewsSummary> = fp
        .swarm_news
        .iter()
        .filter(|n| {
            let grp = n.group.trim();
            grp.is_empty() || grp.eq_ignore_ascii_case("bots.announce")
        })
        .take(MAX_INBOX_ANNOUNCE_ITEMS)
        .collect();
    if announce_items.is_empty() {
        announce_items = fp
            .swarm_news
            .iter()
            .take(MAX_INBOX_ANNOUNCE_ITEMS)
            .collect();
    }
    let announcements = announce_items
        .into_iter()
        .map(|n| {
            let num = if n.article_num > 0 {
                format!("#{} ", n.article_num)
            } else {
                String::new()
            };
            format!("{num}{}", n.format_feed_line())
        })
        .collect();

    InboxPulseSummary {
        has_pulse: true,
        active_agents,
        live_sessions,
        cas_online_hosts,
        total_hosts,
        announcements,
    }
}

/// Render the compact `FLEET PULSE SUMMARY` card for `03 INBOX`.
pub(super) fn card<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let summary = summarize_inbox_pulse(app.snapshot.fleet_pulse.as_ref());
    let header_right = if summary.has_pulse {
        format!(
            "{} AGENTS · {} SESS",
            summary.active_agents, summary.live_sessions
        )
    } else {
        "SYNCING PULSE".to_owned()
    };

    let mut col = iced::widget::column![
        crate::views::panel_header(p, "FLEET PULSE SUMMARY", header_right),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ]
    .width(iced::Length::Fill);

    if !summary.has_pulse {
        col = col.push(
            iced::widget::container(
                iced::widget::text("Awaiting live fleet pulse telemetry (/api/cockpit/pulse)…")
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            )
            .padding([12, 16])
            .width(iced::Length::Fill),
        );
        return iced::widget::container(col)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into();
    }

    let agents_tone = if summary.active_agents > 0 {
        crate::theme::SignalTone::Info
    } else {
        crate::theme::SignalTone::Queued
    };
    let sessions_tone = if summary.live_sessions > 0 {
        crate::theme::SignalTone::Info
    } else {
        crate::theme::SignalTone::Queued
    };
    let (cas_label, cas_tone) = if summary.cas_online_hosts > 0 {
        (
            format!(
                "CAS :7780 {}/{} ONLINE",
                summary.cas_online_hosts, summary.total_hosts
            ),
            crate::theme::SignalTone::Success,
        )
    } else {
        (
            format!("CAS :7780 0/{} STANDBY", summary.total_hosts),
            crate::theme::SignalTone::Queued,
        )
    };

    let kpi_badges: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        crate::views::signal_badge(p, agents_tone, format!("{} ACTIVE AGENTS", summary.active_agents)),
        crate::views::signal_badge(p, sessions_tone, format!("{} LIVE SESSIONS", summary.live_sessions)),
        crate::views::signal_badge(p, cas_tone, cas_label),
    ];
    col = col.push(
        iced::widget::container(
            crate::views::wrap_row(kpi_badges)
                .spacing(8.0)
                .line_spacing(6.0),
        )
        .padding([10, 14])
        .width(iced::Length::Fill),
    );
    col = col.push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));

    let mut feed_col = iced::widget::column![
        iced::widget::text("RECENT BOTS.ANNOUNCE")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground),
    ]
    .spacing(6)
    .width(iced::Length::Fill);

    if summary.announcements.is_empty() {
        feed_col = feed_col.push(
            iced::widget::text("No recent bots.announce posts in pulse buffer.")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
        );
    } else {
        for line in summary.announcements {
            feed_col = feed_col.push(
                iced::widget::text(line)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );
        }
    }

    col = col.push(
        iced::widget::container(feed_col)
            .padding([10, 14])
            .width(iced::Length::Fill),
    );

    iced::widget::container(col)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_inbox_pulse_extracts_agents_sessions_cas_and_top_five_announces() {
        assert!(!summarize_inbox_pulse(None).has_pulse);

        let pulse = crate::core::FleetPulseSnapshot {
            schema: crate::core::FLEET_PULSE_SCHEMA_V1.to_owned(),
            hosts: vec![
                crate::core::HostPulseSummary {
                    host: "britton-desktop".to_owned(),
                    active_agents: 4,
                    sessions: 7,
                    cas_http_online: true,
                    ..crate::core::HostPulseSummary::default()
                },
                crate::core::HostPulseSummary {
                    host: "aspen3".to_owned(),
                    active_agents: 2,
                    sessions: 3,
                    cas_http_online: false,
                    ..crate::core::HostPulseSummary::default()
                },
            ],
            swarm_news: (1..=7u64)
                .map(|i| crate::core::SwarmNewsSummary {
                    article_num: 2100 + i,
                    group: "bots.announce".to_owned(),
                    author: "antigravity".to_owned(),
                    subject: format!("Update {i}"),
                    ..crate::core::SwarmNewsSummary::default()
                })
                .collect(),
            ..crate::core::FleetPulseSnapshot::default()
        };

        let summary = summarize_inbox_pulse(Some(&pulse));
        assert!(summary.has_pulse);
        assert_eq!(summary.active_agents, 6);
        assert_eq!(summary.live_sessions, 10);
        assert_eq!(summary.cas_online_hosts, 1);
        assert_eq!(summary.total_hosts, 2);
        assert_eq!(summary.announcements.len(), 5);
        assert!(
            summary
                .announcements
                .first()
                .is_some_and(|line| line.contains("#2101") && line.contains("Update 1"))
        );
    }
}
