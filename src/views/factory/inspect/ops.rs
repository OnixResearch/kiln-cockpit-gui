//! Machine, Claim, and Work actions inside the Command Deck right-hand Inspector.

pub(super) fn render_machine_action<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    host: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let Some(m) = app.snapshot.machines.iter().find(|row| row.name == host) else {
        return super::detail::empty_hint(p, "Host no longer present in snapshot.");
    };
    let (pause_msg, drain_msg) = prove_host_controls(app, m);
    let is_paused = m.pause_reason.is_some();
    let cpu_pts = app.hud.telemetry.cpu_series(&m.name);
    let mem_pts = app.hud.telemetry.mem_series(&m.name);
    let cpu_f = u16::try_from(m.cpu_pct.unwrap_or(0).min(100)).map_or(0.0, f32::from);
    let mem_f = u16::try_from(m.mem_pct.unwrap_or(0).min(100)).map_or(0.0, f32::from);

    let pulse_host = app.snapshot.host_pulse(&m.name);
    let slot_or_agents = pulse_host.map_or_else(
        || format!("SLOTS {}", crate::core::upgrade::format_slots_label(m)),
        crate::core::HostPulseSummary::format_agents_badge,
    );

    let mut col = iced::widget::column![
        iced::widget::text(&m.name)
            .font(crate::views::FONT_MONO_BOLD)
            .size(13)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        iced::widget::text(format!(
            "HEALTH {} · {slot_or_agents} · TAINTS {}",
            m.health.to_uppercase(),
            m.taint_count
        ))
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .width(iced::Length::Fill);

    if let Some(hp) = pulse_host {
        col = col.push(crate::views::machines::mission::render_host_pulse_strip(p, hp));
    }

    let cpu_color = super::super::hosts::telemetry_threshold_color(p, m.cpu_pct);
    let mem_color = super::super::hosts::telemetry_threshold_color(p, m.mem_pct);

    col = col
        .push(
            iced::widget::row![
                iced::widget::text(format!("CPU {}%", m.cpu_pct.unwrap_or(0)))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(cpu_color),
                crate::views::chrome::render_sparkline(p, cpu_pts, cpu_f, 110.0, 22.0),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .push(
            iced::widget::row![
                iced::widget::text(format!("RAM {}%", m.mem_pct.unwrap_or(0)))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(mem_color),
                crate::views::chrome::render_sparkline(p, mem_pts, mem_f, 110.0, 22.0),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .push(host_control_buttons(p, is_paused, m.draining, pause_msg, drain_msg));

    if let Some(detail) = &m.drift_detail {
        col = col.push(crate::views::chrome::copy_chip(
            p,
            crate::core::abbreviate_id(detail, 26),
            detail.clone(),
        ));
    }

    iced::widget::container(col)
        .padding(10)
        .width(iced::Length::Fill)
        .into()
}

fn prove_host_controls(
    app: &crate::shell::CockpitApp,
    m: &crate::core::MachineRow,
) -> (Option<crate::shell::Message>, Option<crate::shell::Message>) {
    let auth = app.caller_auth_context();
    let unavail: std::collections::BTreeSet<String> = app
        .snapshot
        .machines
        .iter()
        .filter(|row| !row.health.eq_ignore_ascii_case("available"))
        .map(|row| row.name.clone())
        .collect();
    let pause_msg = if m.pause_reason.is_some() {
        let is_deg = crate::core::machine_is_degraded(m);
        crate::core::prove_machine_resume(&auth, &m.name, is_deg)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(
                    crate::core::PendingMutation::ResumeMachine { witness },
                )
            })
    } else {
        crate::core::prove_machine_pause(&auth, &m.name, &[], &unavail)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(
                    crate::core::PendingMutation::PauseMachine {
                        witness,
                        reason: "command deck pause".to_owned(),
                    },
                )
            })
    };
    let drain_msg = crate::core::prove_machine_drain(&auth, &m.name, !m.draining)
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::DrainMachine {
                witness,
            })
        });
    (pause_msg, drain_msg)
}

fn host_control_buttons<'a>(
    p: crate::theme::KilnPalette,
    is_paused: bool,
    is_draining: bool,
    pause_msg: Option<crate::shell::Message>,
    drain_msg: Option<crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::button(
            iced::widget::text(if is_paused { "RESUME HOST" } else { "PAUSE HOST" })
                .font(crate::views::FONT_MONO_BOLD)
                .size(10),
        )
        .style(move |t: &iced::Theme, s: iced::widget::button::Status| {
            if is_paused {
                crate::theme::primary_button_style(p)(t, s)
            } else {
                crate::theme::danger_button_style(p)(t, s)
            }
        })
        .padding([5, 9])
        .on_press_maybe(pause_msg),
        iced::widget::button(
            iced::widget::text(if is_draining { "UNDRAIN" } else { "DRAIN" })
                .font(crate::views::FONT_MONO_BOLD)
                .size(10),
        )
        .style(crate::theme::danger_button_style(p))
        .padding([5, 9])
        .on_press_maybe(drain_msg),
    ]
    .spacing(6)
    .into()
}

pub(super) fn render_claim_action<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    id: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let claim_opt = app.snapshot.claims.iter().find(|c| c.identity == id);
    let agent_opt = app.snapshot.fleet_pulse.as_ref().and_then(|pulse| {
        pulse.active_agents.iter().find(|a| {
            (!a.claim_id.trim().is_empty() && a.claim_id == id)
                || claim_opt.is_some_and(|c| a.fence > 0 && a.fence == c.fence)
        })
    });

    let Some(claim) = claim_opt else {
        return match agent_opt {
            Some(agent) => render_pulse_agent_fallback_action(app, p, agent),
            None => super::detail::empty_hint(p, "Claim released or expired."),
        };
    };

    let now_ms = crate::client::unix_now_ms();
    let meta = app.snapshot.claim_meta.get(&claim.identity);
    let auth = app.caller_auth_context();
    let is_open = claim.state.as_deref().is_none_or(|s| {
        s.trim().eq_ignore_ascii_case("open") || s.trim().eq_ignore_ascii_case("active")
    });
    let expires_ms = meta.and_then(|m| m.expires_ms).or(claim.expires_ms);
    let holder_host = meta
        .and_then(|m| m.host.as_deref())
        .or_else(|| agent_opt.map(|a| a.host.as_str()).filter(|h| !h.trim().is_empty()))
        .or_else(|| claim.holder.rsplit_once('@').map(|(_, h)| h));

    let renew_msg = crate::core::prove_claim_renew(
        &auth,
        &kiln_fleet_core::action_witnesses::ClaimRenewInput {
            identity: &claim.identity,
            fence: claim.fence,
            is_open,
            expires_ms,
            now_ms,
            holder_host,
        },
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::RenewClaim {
            witness,
            scope: claim.scope.clone(),
        })
    });

    let release_msg = crate::core::prove_claim_release(
        &auth,
        &claim.identity,
        claim.fence,
        is_open,
        holder_host,
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::ReleaseClaim {
            witness,
            scope: claim.scope.clone(),
        })
    });

    let mut badges: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(4);
    if let Some(exp) = expires_ms {
        let ttl = crate::core::classify_claim_ttl_badge(exp, now_ms);
        badges.push(crate::views::signal_badge(p, ttl.tone, ttl.label));
    }
    if let Some(host) = holder_host.filter(|h| !h.trim().is_empty()) {
        badges.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            host.to_owned(),
        ));
    }
    if let Some(tool) = meta
        .and_then(|m| m.tool.as_deref())
        .or_else(|| agent_opt.map(|a| a.tool.as_str()))
        .filter(|t| !t.trim().is_empty())
    {
        badges.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            tool.to_owned(),
        ));
    }
    if let Some(agent) = agent_opt
        && agent.renew_count > 0
    {
        badges.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("RENEW ×{}", agent.renew_count),
        ));
    }

    let mut col = iced::widget::column![
        iced::widget::text(&claim.scope)
            .font(crate::views::FONT_MONO_BOLD)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .width(iced::Length::Fill);

    if !badges.is_empty() {
        col = col.push(
            crate::views::wrap_row(badges)
                .spacing(5.0)
                .line_spacing(3.0),
        );
    }

    col = col
        .push(
            iced::widget::text(format!("HOLDER {} · FENCE #{}", claim.holder, claim.fence))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        )
        .push(
            iced::widget::text(&claim.purpose)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );

    if let Some(agent) = agent_opt {
        col = push_touched_files_section(col, p, agent);
    }

    col = col.push(crate::views::chrome::copy_chip(
        p,
        crate::core::abbreviate_id(&claim.identity, 14),
        claim.identity.clone(),
    ));

    let mut actions: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        iced::widget::button(
            iced::widget::text("+60M RENEW")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(renew_msg)
        .into(),
        iced::widget::button(
            iced::widget::text("RELEASE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::danger_button_style(p))
        .padding([5, 9])
        .on_press_maybe(release_msg)
        .into(),
    ];

    if let Some(host_btn) = view_host_button(app, p, holder_host) {
        actions.push(host_btn);
    }

    col = col.push(
        crate::views::wrap_row(actions)
            .spacing(6.0)
            .line_spacing(4.0),
    );

    iced::widget::container(col)
        .padding(10)
        .width(iced::Length::Fill)
        .into()
}

fn render_pulse_agent_fallback_action<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    agent: &'a crate::core::ActiveAgentSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let exp_tone = if agent.expires_in_secs < 300 {
        crate::theme::SignalTone::Warning
    } else {
        crate::theme::SignalTone::Success
    };
    let mut badges: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        crate::views::signal_badge(p, exp_tone, format!("EXP {}", agent.format_expires_label())),
    ];
    if !agent.host.trim().is_empty() {
        badges.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            agent.host.clone(),
        ));
    }
    if !agent.tool.trim().is_empty() {
        badges.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            agent.tool.clone(),
        ));
    }

    let mut col = iced::widget::column![
        iced::widget::text(agent.format_scope_label())
            .font(crate::views::FONT_MONO_BOLD)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        crate::views::wrap_row(badges)
            .spacing(5.0)
            .line_spacing(3.0),
        iced::widget::text(format!("SESSION {} · FENCE #{}", agent.session, agent.fence))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .width(iced::Length::Fill);

    if !agent.purpose.trim().is_empty() {
        col = col.push(
            iced::widget::text(&agent.purpose)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }

    col = push_touched_files_section(col, p, agent);

    if !agent.claim_id.trim().is_empty() {
        col = col.push(crate::views::chrome::copy_chip(
            p,
            crate::core::abbreviate_id(&agent.claim_id, 14),
            agent.claim_id.clone(),
        ));
    }

    let mut actions: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(2);
    if let Some(host_btn) = view_host_button(app, p, Some(agent.host.as_str())) {
        actions.push(host_btn);
    }
    actions.push(
        iced::widget::button(
            iced::widget::text("ALL CLAIMS ->")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press(crate::shell::Message::SelectTab(
            crate::core::CockpitTab::Claims,
        ))
        .into(),
    );
    col = col.push(
        crate::views::wrap_row(actions)
            .spacing(6.0)
            .line_spacing(4.0),
    );

    iced::widget::container(col)
        .padding(10)
        .width(iced::Length::Fill)
        .into()
}

fn push_touched_files_section<'a>(
    mut col: iced::widget::Column<'a, crate::shell::Message>,
    p: crate::theme::KilnPalette,
    agent: &'a crate::core::ActiveAgentSummary,
) -> iced::widget::Column<'a, crate::shell::Message> {
    if agent.touched_count == 0 && agent.touched_sample.is_empty() {
        return col;
    }
    let count = agent.touched_count.max(agent.touched_sample.len());
    let mut files_col = iced::widget::column![
        iced::widget::text(format!("TOUCHED FILES ({count})"))
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .color(p.muted_foreground),
    ]
    .spacing(2)
    .width(iced::Length::Fill);

    for path in &agent.touched_sample {
        files_col = files_col.push(
            iced::widget::text(format!("· {path}"))
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }
    if count > agent.touched_sample.len() {
        let extra = count.saturating_sub(agent.touched_sample.len());
        files_col = files_col.push(
            iced::widget::text(format!("+{extra} more touched paths"))
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground),
        );
    }

    col = col.push(
        iced::widget::container(files_col)
            .padding([6, 8])
            .width(iced::Length::Fill)
            .style(crate::theme::table_head_style(p)),
    );
    col
}

fn view_host_button<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    holder_host: Option<&str>,
) -> Option<iced::Element<'a, crate::shell::Message>> {
    let host = holder_host?.trim();
    if host.is_empty() {
        return None;
    }
    let resolved = app
        .snapshot
        .machines
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(host))
        .map_or_else(|| host.to_owned(), |m| m.name.clone());
    Some(
        iced::widget::button(
            iced::widget::text("VIEW HOST ->")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::DeckSelect(
            crate::core::factory::DeckFocus::Machine(resolved),
        )))
        .into(),
    )
}

pub(super) fn render_work_action<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    key: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let Some(row) = app
        .snapshot
        .work
        .iter()
        .find(|w| crate::core::work_meta_key(&w.repository, &w.title) == key)
    else {
        return super::detail::empty_hint(p, "Work item no longer queued.");
    };
    let meta = app.snapshot.work_meta.get(key);
    let reason = meta
        .and_then(|m| m.deferral_reason.as_deref().or(m.requested_outcome.as_deref()))
        .unwrap_or("Ready / unblocked");
    let status = if row.blocked { "BLOCKED" } else { "QUEUED" };

    iced::widget::container(
        iced::widget::column![
            iced::widget::text(&row.title)
                .font(crate::views::FONT_MONO_BOLD)
                .size(12)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::text(format!("{} · P{} · {status}", row.repository, row.priority))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.info)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::text(format!("DETAIL: {reason}"))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(if row.blocked { p.danger } else { p.muted_foreground })
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::button(
                iced::widget::text("INSPECT IN WORK QUEUE ->")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([5, 9])
            .on_press(crate::shell::Message::ToggleInspectWork(key.to_owned())),
        ]
        .spacing(8)
        .width(iced::Length::Fill),
    )
    .padding(10)
    .width(iced::Length::Fill)
    .into()
}
