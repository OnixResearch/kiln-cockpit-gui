//! Center column of the Tactical Command Deck: Active Agents, Live Panes, and Live Swarm Feed.

const DECK_ACTIVE_AGENTS_PREVIEW: usize = 8;
const DECK_PANES_PREVIEW: usize = 8;
const DECK_SWARM_FEED_PREVIEW: usize = 8;
const DECK_CLAIMS_FALLBACK_PREVIEW: usize = 8;
const ACTIVE_AGENT_TOUCHED_PREVIEW: usize = 3;

struct PaneDisplay<'a> {
    pane: &'a crate::core::PaneRow,
    meta: Option<&'a crate::core::HerdrPaneMeta>,
    label: String,
    sub: String,
    is_selected: bool,
}

impl crate::shell::CockpitApp {
    pub(super) fn render_active_agents_pane(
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
                    .filter(|a| {
                        crate::views::machines::mission::agent_matches_query(a, &self.filter)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let right = super::nav_link_btn(p, "MACHINES ->", crate::core::CockpitTab::Machines);
        let header = super::pane_header(
            p,
            "HAPPENING RIGHT NOW — ACTIVE AGENTS",
            format!("{}", agents.len()),
            right,
        );

        let mut list = iced::widget::column![].spacing(0).width(iced::Length::Fill);
        let mut footer = None;
        if agents.is_empty() {
            let msg = if self.snapshot.fleet_pulse.is_none() {
                "Awaiting live GET /api/cockpit/pulse telemetry."
            } else {
                "No active coding agents holding claims match the filter."
            };
            list = list.push(super::empty_label(p, msg));
        } else {
            let total_agents = agents.len();
            for (idx, agent) in agents.into_iter().take(DECK_ACTIVE_AGENTS_PREVIEW).enumerate() {
                if idx > 0 {
                    list = list.push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    );
                }
                let focus = resolve_agent_focus(agent, &self.snapshot);
                let is_selected = self.hud.deck_focus.as_ref() == Some(&focus);
                list = list.push(render_active_agent_row(p, agent, focus, is_selected));
            }
            if total_agents > DECK_ACTIVE_AGENTS_PREVIEW {
                let remaining = total_agents.saturating_sub(DECK_ACTIVE_AGENTS_PREVIEW);
                footer = Some(render_overflow_footer(
                    p,
                    format!("+{remaining} MORE ACTIVE AGENTS ->"),
                    crate::core::CockpitTab::Machines,
                ));
            }
        }
        super::pane_shell_with_footer(p, header, list.into(), footer)
    }

    pub(super) fn render_panes_pane(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let right = super::nav_link_btn(p, "ALL PANES ->", crate::core::CockpitTab::Panes);
        let header = super::pane_header(
            p,
            "LIVE AGENTS & PANES",
            format!("{}", self.snapshot.panes.len()),
            right,
        );

        let now_ms = crate::client::unix_now_ms();
        let mut ranked_panes: Vec<(&crate::core::PaneRow, Option<&crate::core::HerdrPaneMeta>)> =
            self.snapshot
                .panes
                .iter()
                .map(|pane| {
                    let meta = self
                        .snapshot
                        .pane_meta
                        .get(&crate::core::pane_meta_key(&pane.machine, &pane.pane_id));
                    (pane, meta)
                })
                .collect();
        ranked_panes.sort_by(|(a_pane, a_meta), (b_pane, b_meta)| {
            let a_rank = crate::core::herdr_attention_rank(
                a_meta.and_then(|m| m.agent_status.as_deref()),
                a_meta.is_none_or(|m| m.seen),
            );
            let b_rank = crate::core::herdr_attention_rank(
                b_meta.and_then(|m| m.agent_status.as_deref()),
                b_meta.is_none_or(|m| m.seen),
            );
            (a_rank, &a_pane.machine, &a_pane.pane_id).cmp(&(
                b_rank,
                &b_pane.machine,
                &b_pane.pane_id,
            ))
        });

        let mut list = iced::widget::column![].spacing(0).width(iced::Length::Fill);
        let mut shown = 0usize;
        let mut total_matching = 0usize;
        for (pane, meta) in ranked_panes {
            let label = pane_primary_label(pane, meta);
            let sub = crate::core::format_herdr_pane_subtitle(meta, &pane.command, &pane.title);
            if !self.filter.trim().is_empty()
                && !crate::core::matches_filter(&self.filter, &pane.machine)
                && !crate::core::matches_filter(&self.filter, &label)
                && !crate::core::matches_filter(&self.filter, &sub)
            {
                continue;
            }
            total_matching += 1;
            if shown >= DECK_PANES_PREVIEW {
                continue;
            }
            if shown > 0 {
                list = list.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            shown += 1;
            let is_selected = matches!(
                &self.hud.deck_focus,
                Some(crate::core::factory::DeckFocus::Pane { machine, pane_id })
                    if machine == &pane.machine && pane_id == &pane.pane_id
            );
            list = list.push(render_pane_row(
                p,
                &PaneDisplay { pane, meta, label, sub, is_selected },
                now_ms,
            ));
        }

        let mut footer = None;
        if shown == 0 {
            list = list.push(super::empty_label(p, "No active agent panes match the filter."));
        } else if total_matching > DECK_PANES_PREVIEW {
            let remaining = total_matching.saturating_sub(DECK_PANES_PREVIEW);
            footer = Some(render_overflow_footer(
                p,
                format!("+{remaining} MORE PANES ->"),
                crate::core::CockpitTab::Panes,
            ));
        }
        super::pane_shell_with_footer(p, header, list.into(), footer)
    }

    pub(super) fn render_claims_feed_pane(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let now_ms = crate::client::unix_now_ms();
        let right = super::nav_link_btn(p, "ALL CLAIMS ->", crate::core::CockpitTab::Claims);

        let swarm_news: Vec<&crate::core::SwarmNewsSummary> = self
            .snapshot
            .fleet_pulse
            .as_ref()
            .map(|pulse| {
                pulse
                    .swarm_news
                    .iter()
                    .filter(|news| {
                        self.filter.trim().is_empty()
                            || crate::core::matches_filter(&self.filter, &news.group)
                            || crate::core::matches_filter(&self.filter, &news.subject)
                            || crate::core::matches_filter(&self.filter, &news.author)
                    })
                    .collect()
            })
            .unwrap_or_default();

        if !swarm_news.is_empty() {
            let total_news = swarm_news.len();
            let header = super::pane_header(
                p,
                "LIVE SWARM FEED (bots.announce)",
                format!("{total_news}"),
                right,
            );
            let mut list = iced::widget::column![].spacing(0).width(iced::Length::Fill);
            for (idx, news) in swarm_news.into_iter().take(DECK_SWARM_FEED_PREVIEW).enumerate() {
                if idx > 0 {
                    list = list.push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    );
                }
                let action = resolve_swarm_news_action(news, &self.snapshot.machines);
                let is_selected = matches!(
                    (&action, &self.hud.deck_focus),
                    (
                        crate::shell::Message::Ui(crate::shell::UiMsg::DeckSelect(target)),
                        Some(current),
                    ) if target == current
                );
                list = list.push(render_clickable_swarm_news_row(p, news, action, is_selected));
            }
            let footer = (total_news > DECK_SWARM_FEED_PREVIEW).then(|| {
                let remaining = total_news.saturating_sub(DECK_SWARM_FEED_PREVIEW);
                render_overflow_footer(
                    p,
                    format!("+{remaining} MORE POSTS ->"),
                    crate::core::CockpitTab::Machines,
                )
            });
            return super::pane_shell_with_footer(p, header, list.into(), footer);
        }

        // Fallback gracefully to open claims + event feed only when `swarm_news` is empty.
        let matching_claims: Vec<&crate::core::ClaimRow> = self
            .snapshot
            .claims
            .iter()
            .filter(|claim| {
                self.filter.trim().is_empty()
                    || crate::core::matches_filter(&self.filter, &claim.scope)
                    || crate::core::matches_filter(&self.filter, &claim.holder)
                    || crate::core::matches_filter(&self.filter, &claim.purpose)
            })
            .collect();
        let total_claims = matching_claims.len();
        let header = super::pane_header(
            p,
            "LIVE SWARM FEED (bots.announce)",
            format!("{total_claims} CLAIMS"),
            right,
        );

        let mut list = iced::widget::column![].spacing(0).width(iced::Length::Fill);
        for (idx, claim) in matching_claims
            .into_iter()
            .take(DECK_CLAIMS_FALLBACK_PREVIEW)
            .enumerate()
        {
            if idx > 0 {
                list = list.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            let meta = self.snapshot.claim_meta.get(&claim.identity);
            let is_selected = matches!(
                &self.hud.deck_focus,
                Some(crate::core::factory::DeckFocus::Claim(id)) if id == &claim.identity
            );
            list = list.push(render_claim_row(p, claim, meta, now_ms, is_selected));
        }
        let footer = (total_claims > DECK_CLAIMS_FALLBACK_PREVIEW).then(|| {
            let remaining = total_claims.saturating_sub(DECK_CLAIMS_FALLBACK_PREVIEW);
            render_overflow_footer(
                p,
                format!("+{remaining} MORE CLAIMS ->"),
                crate::core::CockpitTab::Claims,
            )
        });

        if total_claims == 0 {
            let feed = crate::core::factory::build_event_feed(&self.snapshot, &self.hud.audit);
            if feed.is_empty() {
                list = list.push(super::empty_label(
                    p,
                    "No swarm announcements or active claims.",
                ));
            } else {
                for ev in feed {
                    list = list.push(render_event_row(p, ev));
                }
            }
        }
        super::pane_shell_with_footer(p, header, list.into(), footer)
    }
}

fn pane_primary_label(
    pane: &crate::core::PaneRow,
    meta: Option<&crate::core::HerdrPaneMeta>,
) -> String {
    meta.and_then(|m| m.pane_label.as_deref().or(m.name.as_deref()).or(m.agent.as_deref()))
        .filter(|s| !s.trim().is_empty())
        .map_or_else(|| pane.pane_id.clone(), str::to_owned)
}

fn render_pane_row<'a>(
    p: crate::theme::KilnPalette,
    disp: &PaneDisplay<'a>,
    now_ms: u64,
) -> iced::Element<'a, crate::shell::Message> {
    let (status_txt, status_tone) = crate::core::format_herdr_status_badge(disp.meta);
    let mut chips: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        crate::views::signal_badge(p, crate::theme::SignalTone::Info, disp.pane.machine.clone()),
        crate::views::signal_badge(p, status_tone, status_txt),
    ];
    if let Some(m) = disp.meta {
        if m.backend
            .as_deref()
            .is_some_and(|b| b.eq_ignore_ascii_case("rex"))
        {
            chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                "REX".to_owned(),
            ));
        }
        if let Some(unseen) = m.unseen_turns
            && unseen > 0
        {
            chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Warning,
                format!("+{unseen} NEW"),
            ));
        }
        for port in m.listening_ports.iter().take(2) {
            chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Queued,
                format!(":{port}"),
            ));
        }
        if let Some(turn) = m.turn {
            chips.push(
                iced::widget::text(format!("T#{turn}"))
                    .font(crate::views::FONT_MONO)
                    .size(9)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }
        if let Some(since_ms) = m.status_ms {
            chips.push(
                iced::widget::text(crate::core::format_herdr_elapsed_age(since_ms, now_ms))
                    .font(crate::views::FONT_MONO)
                    .size(9)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }
    }
    chips.push(
        iced::widget::text(crate::core::abbreviate_id(&disp.label, 28))
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(if disp.is_selected {
                crate::theme::BRAND_RED
            } else {
                p.foreground
            })
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
    );

    let select_body = iced::widget::column![
        crate::views::wrap_row(chips)
            .spacing(5.0)
            .line_spacing(3.0),
        iced::widget::text(crate::core::abbreviate_id(&disp.sub, 72))
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(2)
    .width(iced::Length::Fill);

    let select_btn = iced::widget::button(select_body)
        .padding([5, 8])
        .width(iced::Length::Fill)
        .style(super::row_btn_style(p, disp.is_selected))
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::DeckSelect(crate::core::factory::DeckFocus::Pane {
                machine: disp.pane.machine.clone(),
                pane_id: disp.pane.pane_id.clone(),
            }),
        ));

    let attach_btn = iced::widget::button(
        iced::widget::text("ATTACH")
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([4, 7])
    .style(crate::theme::secondary_button_style(p))
    .on_press(crate::shell::Message::OpenRioPane(
        disp.pane.machine.clone(),
        disp.pane.pane_id.clone(),
    ));

    iced::widget::container(
        iced::widget::row![select_btn, attach_btn]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .width(iced::Length::Fill),
    )
    .padding([0, 6])
    .width(iced::Length::Fill)
    .into()
}

fn render_claim_row<'a>(
    p: crate::theme::KilnPalette,
    claim: &'a crate::core::ClaimRow,
    meta: Option<&crate::core::ClaimItemMeta>,
    now_ms: u64,
    is_selected: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let ttl_badge = meta
        .and_then(|m| m.expires_ms)
        .or(claim.expires_ms)
        .map(|exp| crate::core::classify_claim_ttl_badge(exp, now_ms));

    let mut chips: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(2);
    if let Some(ttl) = ttl_badge {
        chips.push(crate::views::signal_badge(p, ttl.tone, ttl.label));
    }
    chips.push(
        iced::widget::text(crate::core::abbreviate_id(&claim.scope, 42))
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(if is_selected { crate::theme::BRAND_RED } else { p.foreground })
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
    );

    let holder_short = crate::core::abbreviate_id(&claim.holder, 34);
    let content = iced::widget::column![
        crate::views::wrap_row(chips).spacing(5.0).line_spacing(3.0),
        iced::widget::text(format!("{holder_short} · #{}", claim.fence))
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(2)
    .width(iced::Length::Fill);

    iced::widget::button(content)
        .padding([5, 10])
        .width(iced::Length::Fill)
        .style(super::row_btn_style(p, is_selected))
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::DeckSelect(crate::core::factory::DeckFocus::Claim(
                claim.identity.clone(),
            )),
        ))
        .into()
}

fn render_event_row<'a>(
    p: crate::theme::KilnPalette,
    ev: crate::core::factory::EventFeedRow,
) -> iced::Element<'a, crate::shell::Message> {
    let color = match ev.tone {
        crate::core::factory::EventTone::Ok => p.success,
        crate::core::factory::EventTone::Info => p.info,
        crate::core::factory::EventTone::Warning => p.warning,
        crate::core::factory::EventTone::Danger => p.danger,
    };
    iced::widget::container(
        iced::widget::row![
            iced::widget::text(ev.tag)
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .color(color)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text(ev.summary)
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
    )
    .padding([3, 10])
    .width(iced::Length::Fill)
    .into()
}

/// Resolve an active agent summary to its underlying Claim or Host focus in the Action Deck.
#[must_use]
pub(super) fn resolve_agent_focus(
    agent: &crate::core::ActiveAgentSummary,
    snapshot: &crate::core::CockpitSnapshot,
) -> crate::core::factory::DeckFocus {
    let claim_id = agent.claim_id.trim();
    if let Some(claim) = snapshot.claims.iter().find(|c| {
        (!claim_id.is_empty() && c.identity == claim_id)
            || (agent.fence > 0 && c.fence == agent.fence)
    }) {
        return crate::core::factory::DeckFocus::Claim(claim.identity.clone());
    }
    if !claim_id.is_empty() {
        return crate::core::factory::DeckFocus::Claim(claim_id.to_owned());
    }
    let host = agent.host.trim();
    if let Some(machine) = snapshot
        .machines
        .iter()
        .find(|m| !host.is_empty() && m.name.eq_ignore_ascii_case(host))
    {
        return crate::core::factory::DeckFocus::Machine(machine.name.clone());
    }
    crate::core::factory::DeckFocus::Machine(host.to_owned())
}

/// Resolve a swarm-news post click to focusing the mentioned host in the Action Deck
/// or navigating to Claims / Machines cleanly.
#[must_use]
pub(super) fn resolve_swarm_news_action(
    news: &crate::core::SwarmNewsSummary,
    machines: &[crate::core::MachineRow],
) -> crate::shell::Message {
    let author_lc = news.author.to_ascii_lowercase();
    let subject_lc = news.subject.to_ascii_lowercase();
    let snippet_lc = news.snippet.to_ascii_lowercase();
    if let Some(machine) = machines.iter().find(|m| {
        let name_lc = m.name.trim().to_ascii_lowercase();
        !name_lc.is_empty()
            && (author_lc.contains(&name_lc)
                || subject_lc.contains(&name_lc)
                || snippet_lc.contains(&name_lc))
    }) {
        return crate::shell::Message::Ui(crate::shell::UiMsg::DeckSelect(
            crate::core::factory::DeckFocus::Machine(machine.name.clone()),
        ));
    }
    if news.group.trim().eq_ignore_ascii_case("bots.claims") {
        crate::shell::Message::SelectTab(crate::core::CockpitTab::Claims)
    } else {
        crate::shell::Message::SelectTab(crate::core::CockpitTab::Machines)
    }
}

fn render_active_agent_row<'a>(
    p: crate::theme::KilnPalette,
    agent: &'a crate::core::ActiveAgentSummary,
    focus: crate::core::factory::DeckFocus,
    is_selected: bool,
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
            .font(if is_selected {
                crate::views::FONT_MONO_BOLD
            } else {
                crate::views::FONT_MONO
            })
            .size(10)
            .color(if is_selected {
                crate::theme::BRAND_RED
            } else {
                p.foreground
            })
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    ]
    .spacing(3)
    .width(iced::Length::Fill);

    if !agent.touched_sample.is_empty() {
        let sample: Vec<&str> = agent
            .touched_sample
            .iter()
            .take(ACTIVE_AGENT_TOUCHED_PREVIEW)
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

    iced::widget::button(col)
        .padding([5, 10])
        .width(iced::Length::Fill)
        .style(super::row_btn_style(p, is_selected))
        .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::DeckSelect(
            focus,
        )))
        .into()
}

fn render_clickable_swarm_news_row<'a>(
    p: crate::theme::KilnPalette,
    news: &'a crate::core::SwarmNewsSummary,
    action: crate::shell::Message,
    is_selected: bool,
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
            .font(if is_selected {
                crate::views::FONT_MONO_BOLD
            } else {
                crate::views::FONT_MONO
            })
            .size(10)
            .color(if is_selected {
                crate::theme::BRAND_RED
            } else {
                p.foreground
            })
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    );

    iced::widget::button(col)
        .padding([5, 10])
        .width(iced::Length::Fill)
        .style(super::row_btn_style(p, is_selected))
        .on_press(action)
        .into()
}

fn render_overflow_footer<'a>(
    p: crate::theme::KilnPalette,
    label: String,
    tab: crate::core::CockpitTab,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::button(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .color(p.info)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([5, 10])
    .width(iced::Length::Fill)
    .style(crate::theme::ghost_button_style(p))
    .on_press(crate::shell::Message::SelectTab(tab))
    .into()
}
