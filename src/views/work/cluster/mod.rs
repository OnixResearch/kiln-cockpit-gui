//! Live Slurm cluster monitor panel orchestration.

mod header;
mod list;
mod submit;
mod tail;

fn unconfigured_panel<'a>(
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(iced::widget::column![
        crate::views::panel_header(p, "LIVE SLURM CLUSTER MONITOR", "UNCONFIGURED / DISABLED"),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(
            iced::widget::text(
                "Slurm is disabled or unavailable on this coordinator. Check `/v1/slurm/status` or switch to the coordinator endpoint.",
            )
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        )
        .padding(16),
    ])
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}

fn top_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    slurm: &'a kiln_fleet_core::wire_types::SlurmClusterStatusDto,
    can_trigger_build: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let cluster_name = slurm.cluster.as_deref().unwrap_or("slurm-cluster");
    let default_part = slurm.default_partition.as_deref().unwrap_or("batch");
    let (active_jobs, total_jobs) = crate::core::count_slurm_active_jobs(Some(slurm));

    let mut top_col = iced::widget::column![
        crate::views::panel_header(
            p,
            "LIVE SLURM CLUSTER MONITOR",
            format!(
                "{cluster_name} · DEFAULT {default_part} · {active_jobs} ACTIVE / {total_jobs} JOBS"
            ),
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        header::controls_bar(app, p, can_trigger_build),
    ]
    .width(iced::Length::Fill);

    if let Some(cards) = header::partition_cards(p, &slurm.partitions) {
        top_col = top_col
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(cards);
    }

    if app.slurm_work_submit_open {
        top_col = top_col
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(submit::render_form(app, p, default_part));
    }

    iced::widget::container(top_col)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

pub(super) fn render_panel(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let auth = app.caller_auth_context();
    let can_trigger_build =
        auth.is_connected() && auth.permits_action(crate::core::ApiTokenAction::TriggerBuild);
    let readiness = crate::core::slurm_readiness_from_status(app.snapshot.slurm_status.as_ref());

    let Some(slurm) = app
        .snapshot
        .slurm_status
        .as_ref()
        .filter(|s| s.configured && s.enabled)
    else {
        return unconfigured_panel(p);
    };

    let jobs_panel = list::render_panel(app, p, slurm, &auth, readiness.as_ref());
    let log_panel = tail::render_panel(app, p);
    let split = crate::views::adaptive_split(jobs_panel, log_panel)
        .min_row_width(720.0)
        .spacing(12.0)
        .ratio(crate::views::AdaptiveSplitRatio::Portions(1, 1));

    iced::widget::column![top_panel(app, p, slurm, can_trigger_build), split]
        .spacing(12)
        .width(iced::Length::Fill)
        .into()
}
