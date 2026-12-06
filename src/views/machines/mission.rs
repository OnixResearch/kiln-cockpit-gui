//! Phase 6 Real-Time Fleet-Truth Mission Control panels (`kiln.fleet-pulse.v1`):
//! - `HAPPENING RIGHT NOW — ACTIVE AGENTS`
//! - `LIVE SWARM FEED (bots.announce)`
//! - `RECENT DEPLOYS & LATTICE RUNS`
//!
//! Plus shared host pulse telemetry strip rendering.

const GPU_MINI_BAR_WIDTH: f32 = 52.0;
const GPU_MINI_BAR_HEIGHT: f32 = 8.0;
const TOUCHED_SAMPLE_PREVIEW: usize = 3;
const GEN_SHORT_CHARS: usize = 24;
/// Maximum height for Mission Control scrollable feed bodies so `02 MACHINES`
/// stays compact and scannable while allowing smooth scrolling through all items.
const MISSION_FEED_MAX_HEIGHT: f32 = 360.0;

/// Wraps a Mission Control feed body in a bounded vertical `scrollable` container.
fn scrollable_mission_body<'a>(
    p: crate::theme::KilnPalette,
    rows: iced::widget::Column<'a, crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::scrollable(
            iced::widget::container(rows.width(iced::Length::Fill))
                .padding(iced::Padding {
                    top: 0.0,
                    right: 6.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .width(iced::Length::Fill),
        )
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .spacing(2),
        ))
        .style(crate::theme::scrollable_style(p))
        .width(iced::Length::Fill),
    )
    .max_height(MISSION_FEED_MAX_HEIGHT)
    .width(iced::Length::Fill)
    .into()
}

/// Mobile-safe panel header that stacks title & subtitle cleanly instead of
/// squeezing the subtitle into a narrow vertical column at `390x844`.
fn mission_panel_header<'a>(
    p: crate::theme::KilnPalette,
    title: &'static str,
    subtitle: String,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::column![
            iced::widget::text(title)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
            iced::widget::text(subtitle)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(2)
        .width(iced::Length::Fill),
    )
    .padding([8, 12])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

/// Renders a wrapping telemetry badge strip for one host's [`crate::core::HostPulseSummary`].
pub(crate) fn render_host_pulse_strip<'a>(
    p: crate::theme::KilnPalette,
    hp: &'a crate::core::HostPulseSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(7);

    items.push(crate::views::signal_badge(
        p,
        hp.agents_tone(),
        hp.format_agents_badge(),
    ));

    if let Some(sessions_badge) = hp.format_sessions_badge() {
        items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            sessions_badge,
        ));
    }

    if hp.is_synced() {
        items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Success,
            "SYNCED".to_owned(),
        ));
    }

    if let Some(gpu_readout) = hp.format_gpu_vram_readout() {
        let bar_pct = f32::from(
            hp.gpu_util_pct
                .or_else(|| hp.vram_util_pct())
                .unwrap_or(0)
                .min(100),
        );
        items.push(
            iced::widget::row![
                iced::widget::text(gpu_readout)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.info)
                    .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::progress_bar(0.0..=100.0, bar_pct)
                    .style(crate::theme::meter_bar_style(p, bar_pct))
                    .width(iced::Length::Fixed(GPU_MINI_BAR_WIDTH))
                    .height(iced::Length::Fixed(GPU_MINI_BAR_HEIGHT)),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .into(),
        );
    }

    let vm_tone = if hp.active_vms > 0 {
        crate::theme::SignalTone::Info
    } else {
        crate::theme::SignalTone::Queued
    };
    items.push(crate::views::signal_badge(
        p,
        vm_tone,
        hp.format_vms_badge(),
    ));

    let (cas_label, cas_tone) = hp.cas_badge();
    items.push(crate::views::signal_badge(p, cas_tone, cas_label.to_owned()));

    if let Some(gen_str) = hp
        .current_system_gen
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        items.push(
            iced::widget::text(format!(
                "GEN {}",
                crate::core::abbreviate_id(gen_str, GEN_SHORT_CHARS)
            ))
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
        );
    }

    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

/// Renders one active agent row (`[HOST] [TOOL] [REPO/SCOPE] — purpose · fence #N · expires in Xm · M files touched`),
/// cleanly wrapping on mobile `390x844`.
pub(crate) fn render_active_agent_mission_row<'a>(
    p: crate::theme::KilnPalette,
    agent: &'a crate::core::ActiveAgentSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let host_short = crate::core::abbreviate_id(
        if agent.host.trim().is_empty() {
            "unknown-host"
        } else {
            agent.host.trim()
        },
        18,
    );
    let tool_short = crate::core::abbreviate_id(
        if agent.tool.trim().is_empty() {
            "agent"
        } else {
            agent.tool.trim()
        },
        14,
    );
    let exp_tone = if agent.expires_in_secs < 300 {
        crate::theme::SignalTone::Warning
    } else {
        crate::theme::SignalTone::Success
    };

    let badges = crate::views::wrap_row(vec![
        crate::views::signal_badge(p, crate::theme::SignalTone::Info, host_short),
        crate::views::signal_badge(p, crate::theme::SignalTone::Queued, tool_short),
        crate::views::signal_badge(p, exp_tone, format!("EXP {}", agent.format_expires_label())),
    ])
    .spacing(5.0)
    .line_spacing(3.0);

    let mut col = iced::widget::column![
        badges,
        iced::widget::text(agent.format_detail_line())
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    ]
    .spacing(3)
    .width(iced::Length::Fill);

    if !agent.touched_sample.is_empty() {
        let sample: Vec<&str> = agent
            .touched_sample
            .iter()
            .take(TOUCHED_SAMPLE_PREVIEW)
            .map(String::as_str)
            .collect();
        col = col.push(
            iced::widget::text(format!("TOUCHED: {}", sample.join(", ")))
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        );
    }

    iced::widget::container(col)
        .padding([6, 12])
        .width(iced::Length::Fill)
        .into()
}

/// Renders one `swarm-news` announcement row (`[group] subject — author`).
pub(crate) fn render_swarm_news_row<'a>(
    p: crate::theme::KilnPalette,
    news: &'a crate::core::SwarmNewsSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let mut top_chips: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(2);
    if news.article_num > 0 {
        top_chips.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            format!("#{}", news.article_num),
        ));
    }
    if !news.posted_at.trim().is_empty() {
        top_chips.push(
            iced::widget::text(crate::core::abbreviate_id(news.posted_at.trim(), 24))
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into(),
        );
    }

    let mut col = iced::widget::column![].spacing(2).width(iced::Length::Fill);
    if !top_chips.is_empty() {
        col = col.push(
            crate::views::wrap_row(top_chips)
                .spacing(5.0)
                .line_spacing(3.0),
        );
    }
    col = col.push(
        iced::widget::text(news.format_feed_line())
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    );

    iced::widget::container(col)
        .padding([5, 12])
        .width(iced::Length::Fill)
        .into()
}

/// Renders one persisted deploy or ship receipt row (`host · commit · smoke OK · timestamp`).
pub(crate) fn render_deploy_receipt_row<'a>(
    p: crate::theme::KilnPalette,
    receipt: &'a crate::core::DeployReceiptSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let badge_label = if receipt.smoke_passed {
        "SMOKE OK"
    } else {
        "SMOKE FAIL"
    };
    let kind_badge = if receipt.schema.contains("ship-receipt") {
        "SHIP"
    } else {
        "DEPLOY"
    };
    let chips = crate::views::wrap_row(vec![
        crate::views::signal_badge(p, crate::theme::SignalTone::Info, kind_badge.to_owned()),
        crate::views::signal_badge(p, receipt.smoke_tone(), badge_label.to_owned()),
    ])
    .spacing(5.0)
    .line_spacing(3.0);

    iced::widget::container(
        iced::widget::column![
            chips,
            iced::widget::text(receipt.format_receipt_line())
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(2)
        .width(iced::Length::Fill),
    )
    .padding([5, 12])
    .width(iced::Length::Fill)
    .into()
}

/// Renders one persisted Lattice workflow run row (`workflow · verdict · X/Y nodes`).
pub(crate) fn render_lattice_run_row<'a>(
    p: crate::theme::KilnPalette,
    run: &'a crate::core::LatticeRunSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let verdict_short = crate::core::abbreviate_id(
        &if run.verdict.trim().is_empty() {
            "UNKNOWN".to_owned()
        } else {
            run.verdict.trim().to_uppercase()
        },
        12,
    );
    let secondary_badge = run.format_nodes_badge().unwrap_or_else(|| {
        if run.verdict_tone() == crate::core::SignalTone::Info {
            "RUN".to_owned()
        } else {
            "VERDICT".to_owned()
        }
    });
    let chips = crate::views::wrap_row(vec![
        crate::views::signal_badge(p, run.verdict_tone(), verdict_short),
        crate::views::signal_badge(p, crate::theme::SignalTone::Queued, secondary_badge),
    ])
    .spacing(5.0)
    .line_spacing(3.0);

    iced::widget::container(
        iced::widget::column![
            chips,
            iced::widget::text(run.format_run_line())
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(2)
        .width(iced::Length::Fill),
    )
    .padding([5, 12])
    .width(iced::Length::Fill)
    .into()
}

pub(crate) fn agent_matches_query(
    agent: &crate::core::ActiveAgentSummary,
    query: &str,
) -> bool {
    let q = query.trim();
    q.is_empty()
        || crate::core::matches_filter(q, &agent.host)
        || crate::core::matches_filter(q, &agent.tool)
        || crate::core::matches_filter(q, &agent.target)
        || crate::core::matches_filter(q, &agent.primary_path)
        || crate::core::matches_filter(q, &agent.purpose)
}

impl crate::shell::CockpitApp {
    /// Renders the `HAPPENING RIGHT NOW — ACTIVE AGENTS` Mission Control panel.
    pub(super) fn view_active_agents_mission_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let agents: Vec<&crate::core::ActiveAgentSummary> = self
            .snapshot
            .fleet_pulse
            .as_ref()
            .map(|pulse| {
                pulse
                    .active_agents
                    .iter()
                    .filter(|a| agent_matches_query(a, &self.filter))
                    .collect()
            })
            .unwrap_or_default();

        let subtitle = match &self.snapshot.fleet_pulse {
            Some(pulse) => format!(
                "{} LIVE AGENTS ({} TOTAL) · KILN.FLEET-PULSE.V1",
                agents.len(),
                pulse.active_agents.len()
            ),
            None => "AWAITING GET /API/COCKPIT/PULSE".to_owned(),
        };

        let mut panel = iced::widget::column![
            mission_panel_header(p, "HAPPENING RIGHT NOW — ACTIVE AGENTS", subtitle),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        if agents.is_empty() {
            let msg = if self.snapshot.fleet_pulse.is_none() {
                "Live fleet pulse telemetry pending or unavailable on this endpoint."
            } else {
                "No active coding agents holding claims match the current filter."
            };
            panel = panel.push(
                iced::widget::container(
                    iced::widget::text(msg)
                        .font(crate::views::FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                )
                .padding([12, 16])
                .width(iced::Length::Fill),
            );
        } else {
            let mut body = iced::widget::column![].width(iced::Length::Fill);
            for (idx, agent) in agents.into_iter().enumerate() {
                if idx > 0 {
                    body = body.push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    );
                }
                body = body.push(render_active_agent_mission_row(p, agent));
            }
            panel = panel.push(scrollable_mission_body(p, body));
        }

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    /// Renders `LIVE SWARM FEED (bots.announce)` + `RECENT DEPLOYS & LATTICE RUNS`
    /// side-by-side on wide screens (`>= 960px`) and stacked cleanly on narrow/mobile screens.
    pub(super) fn view_fleet_pulse_feeds_row(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let stacked = iced::widget::column![
            self.view_swarm_feed_panel(p),
            self.view_deploys_and_lattice_panel(p),
        ]
        .spacing(12)
        .width(iced::Length::Fill);

        let side_by_side = iced::widget::row![
            iced::widget::container(self.view_swarm_feed_panel(p))
                .width(iced::Length::FillPortion(1)),
            iced::widget::container(self.view_deploys_and_lattice_panel(p))
                .width(iced::Length::FillPortion(1)),
        ]
        .spacing(12)
        .width(iced::Length::Fill);

        let wide = iced::widget::row![
            iced::widget::container(self.view_swarm_feed_panel(p))
                .width(iced::Length::FillPortion(1)),
            iced::widget::container(self.view_deploys_and_lattice_panel(p))
                .width(iced::Length::FillPortion(1)),
        ]
        .spacing(12)
        .width(iced::Length::Fill);

        crate::views::width_switch(
            [stacked.into(), side_by_side.into(), wide.into()],
            (960.0, 1280.0),
        )
        .into()
    }

    fn view_swarm_feed_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let news: &[crate::core::SwarmNewsSummary] = self
            .snapshot
            .fleet_pulse
            .as_ref()
            .map_or(&[], |pulse| pulse.swarm_news.as_slice());

        let mut panel = iced::widget::column![
            mission_panel_header(
                p,
                "LIVE SWARM FEED (bots.announce)",
                format!("{} POSTS · SWARM.BLR.DEV", news.len()),
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        if news.is_empty() {
            panel = panel.push(
                iced::widget::container(
                    iced::widget::text("No swarm-news announcements recorded in current pulse.")
                        .font(crate::views::FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                )
                .padding([12, 16])
                .width(iced::Length::Fill),
            );
        } else {
            let mut body = iced::widget::column![].width(iced::Length::Fill);
            for (idx, item) in news.iter().enumerate() {
                if idx > 0 {
                    body = body.push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    );
                }
                body = body.push(render_swarm_news_row(p, item));
            }
            panel = panel.push(scrollable_mission_body(p, body));
        }

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_deploys_and_lattice_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let receipts: &[crate::core::DeployReceiptSummary] = self
            .snapshot
            .fleet_pulse
            .as_ref()
            .map_or(&[], |pulse| pulse.deploy_receipts.as_slice());
        let runs: &[crate::core::LatticeRunSummary] = self
            .snapshot
            .fleet_pulse
            .as_ref()
            .map_or(&[], |pulse| pulse.lattice_runs.as_slice());

        let mut panel = iced::widget::column![
            mission_panel_header(
                p,
                "RECENT DEPLOYS & LATTICE RUNS",
                format!("{} RECEIPTS · {} RUNS", receipts.len(), runs.len()),
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        if receipts.is_empty() && runs.is_empty() {
            panel = panel.push(
                iced::widget::container(
                    iced::widget::text("No persisted deploy receipts or Lattice runs recorded.")
                        .font(crate::views::FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                )
                .padding([12, 16])
                .width(iced::Length::Fill),
            );
        } else {
            let mut body = iced::widget::column![].width(iced::Length::Fill);
            for (idx, receipt) in receipts.iter().enumerate() {
                if idx > 0 {
                    body = body.push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    );
                }
                body = body.push(render_deploy_receipt_row(p, receipt));
            }
            if !runs.is_empty() {
                if !receipts.is_empty() {
                    body = body.push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    );
                }
                body = body.push(
                    iced::widget::container(
                        iced::widget::text("LATTICE WORKFLOW VERDICTS")
                            .font(crate::views::FONT_MONO_BOLD)
                            .size(9)
                            .color(p.muted_foreground)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                    )
                    .padding([4, 12])
                    .width(iced::Length::Fill)
                    .style(crate::theme::table_head_style(p)),
                );
                for (idx, run) in runs.iter().enumerate() {
                    if idx > 0 {
                        body = body.push(
                            iced::widget::horizontal_rule(1)
                                .style(crate::theme::hairline_rule_style(p)),
                        );
                    }
                    body = body.push(render_lattice_run_row(p, run));
                }
            }
            panel = panel.push(scrollable_mission_body(p, body));
        }

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }
}
