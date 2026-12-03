//! Non-host entity inspector bodies and sparkline row helper.

pub(super) fn spark_row<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
    pct: f32,
    history: Vec<f32>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text(format!("{label} {pct:.0}%"))
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.foreground)
            .width(iced::Length::Fixed(58.0)),
        crate::views::chrome::render_sparkline(p, history, pct, 224.0, 18.0),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

pub(super) fn inbox_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let items = crate::core::upgrade::build_inbox_items(&app.snapshot);
    if items.is_empty() {
        return muted_line(p, "ALL CLEAR · 0 OPEN DECISIONS OR BLOCKERS.");
    }
    let mut col = iced::widget::column![].spacing(4);
    for item in items.iter().take(4) {
        col = col.push(
            iced::widget::text(format!("• {}", item.title))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }
    col.into()
}

pub(super) fn work_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let blocked = app.snapshot.work.iter().filter(|w| w.blocked).count();
    let mut col = iced::widget::column![muted_line(
        p,
        &format!("{} QUEUED · {blocked} BLOCKED", app.snapshot.work.len())
    )]
    .spacing(4);
    for item in app.snapshot.work.iter().take(4) {
        col = col.push(
            iced::widget::text(format!(
                "• {} ({})",
                crate::core::abbreviate_id(&item.title, 28),
                if item.blocked { "BLOCKED" } else { "QUEUED" }
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.foreground),
        );
    }
    col.into()
}

pub(super) fn claims_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let mut col = iced::widget::column![muted_line(
        p,
        &format!("{} OPEN CLAIMS · RV {}", app.snapshot.claims.len(), app.snapshot.head_rv)
    )]
    .spacing(4);
    for claim in app.snapshot.claims.iter().take(4) {
        col = col.push(
            iced::widget::text(format!(
                "#{} {}",
                claim.fence,
                crate::core::abbreviate_id(&claim.scope, 26)
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.foreground),
        );
    }
    col.into()
}

pub(super) fn cairn_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let counts = crate::core::summarize_cairn_stages(&app.snapshot.cairn_changes);
    muted_line(
        p,
        &format!(
            "{} ACTIVE CHANGES · {} ENROLLED PROJECTS",
            counts.total_active,
            app.snapshot.projects.len()
        ),
    )
}

pub(super) fn slurm_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    part_name: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let Some(slurm) = &app.snapshot.slurm_status else {
        return muted_line(p, "Slurm telemetry unavailable.");
    };
    let Some(part) = slurm.partitions.iter().find(|pt| pt.name == part_name) else {
        return muted_line(p, "Partition not found.");
    };
    muted_line(
        p,
        &format!(
            "STATE {} · NODES {}/{} · CPUS {}/{}",
            part.state, part.nodes_idle, part.nodes_total, part.cpus_idle, part.cpus_total
        ),
    )
}

pub(super) fn merge_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let badge = crate::core::format_merge_queue_sidebar_badge(app.snapshot.merge_train.as_ref());
    muted_line(p, &format!("MERGE TRAIN STATUS: {badge}"))
}

pub(super) fn trunk_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    muted_line(
        p,
        &format!(
            "COORDINATOR RV {} · {} PROJECTS",
            app.snapshot.head_rv,
            app.snapshot.projects.len()
        ),
    )
}

pub(super) fn muted_line<'a>(
    p: crate::theme::KilnPalette,
    text: &str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::text(text.to_owned())
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .into()
}
