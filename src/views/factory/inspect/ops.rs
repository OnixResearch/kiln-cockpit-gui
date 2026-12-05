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

    col = col
        .push(
            iced::widget::row![
                iced::widget::text(format!("CPU {}%", m.cpu_pct.unwrap_or(0)))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
                crate::views::chrome::render_sparkline(p, cpu_pts, cpu_f, 110.0, 22.0),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .push(
            iced::widget::row![
                iced::widget::text(format!("RAM {}%", m.mem_pct.unwrap_or(0)))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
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
    let Some(claim) = app.snapshot.claims.iter().find(|c| c.identity == id) else {
        return super::detail::empty_hint(p, "Claim released or expired.");
    };
    let meta = app.snapshot.claim_meta.get(&claim.identity);
    let auth = app.caller_auth_context();
    let is_open = claim.state.as_deref().is_none_or(|s| {
        s.trim().eq_ignore_ascii_case("open") || s.trim().eq_ignore_ascii_case("active")
    });
    let holder_host = meta
        .and_then(|m| m.host.as_deref())
        .or_else(|| claim.holder.rsplit_once('@').map(|(_, h)| h));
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

    iced::widget::container(
        iced::widget::column![
            iced::widget::text(&claim.scope)
                .font(crate::views::FONT_MONO_BOLD)
                .size(12)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::text(format!("HOLDER {} · FENCE #{}", claim.holder, claim.fence))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::text(&claim.purpose)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            crate::views::chrome::copy_chip(
                p,
                crate::core::abbreviate_id(&claim.identity, 14),
                claim.identity.clone(),
            ),
            iced::widget::button(
                iced::widget::text("RELEASE CLAIM")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([5, 9])
            .on_press_maybe(release_msg),
        ]
        .spacing(8)
        .width(iced::Length::Fill),
    )
    .padding(10)
    .width(iced::Length::Fill)
    .into()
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
