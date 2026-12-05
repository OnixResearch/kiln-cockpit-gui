//! NASA-1975 Mantle Executor telemetry panel (`GET /api/mantle/status`).

const RECEIPT_PREVIEW_CHARS: usize = 18;
const NAR_SHA_PREVIEW_CHARS: usize = 16;

impl crate::shell::CockpitApp {
    pub(super) fn view_mantle_executor_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut panel = iced::widget::column![
            crate::views::panel_header(p, "MANTLE EXECUTOR", "GET /API/MANTLE/STATUS"),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        if let Some(mantle) = &self.snapshot.mantle_status {
            panel = panel.push(Self::view_mantle_executor_body(p, mantle));
        } else {
            panel = panel.push(
                iced::widget::container(
                    iced::widget::text(
                        "Mantle Executor telemetry unavailable (older server or endpoint 404).",
                    )
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                )
                .padding([12, 16])
                .width(iced::Length::Fill),
            );
        }

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_mantle_executor_body<'a>(
        p: crate::theme::KilnPalette,
        mantle: &'a crate::core::MantleStatusSnapshot,
    ) -> iced::Element<'a, crate::shell::Message> {
        let (status_tone, status_label) = if mantle.is_healthy() {
            (crate::theme::SignalTone::Success, "MANTLE ONLINE")
        } else if mantle.available {
            (crate::theme::SignalTone::Warning, "MANTLE DEGRADED")
        } else {
            (crate::theme::SignalTone::Danger, "MANTLE OFFLINE")
        };

        let rc_tone = if mantle.rust_cache_online {
            crate::theme::SignalTone::Success
        } else {
            crate::theme::SignalTone::Queued
        };
        let rc_label = if mantle.rust_cache_online {
            "RUST-CACHE: ONLINE"
        } else {
            "RUST-CACHE: STANDBY"
        };

        let online_builders = mantle.online_builder_count();
        let total_builders = mantle.builder_pool.len();
        let builder_tone = if online_builders > 0 && online_builders == total_builders {
            crate::theme::SignalTone::Success
        } else if online_builders > 0 {
            crate::theme::SignalTone::Warning
        } else {
            crate::theme::SignalTone::Queued
        };

        let cache_label = match mantle.cache_hit_rate_pct() {
            Some(pct) => {
                let total = mantle.cache_hits.saturating_add(mantle.cache_misses);
                format!("CACHE HIT: {pct}% ({}/{total})", mantle.cache_hits)
            }
            None => "CACHE HIT: -- (0/0)".to_owned(),
        };

        let summary_badges = crate::views::wrap_row(vec![
            crate::views::signal_badge(p, status_tone, status_label.to_owned()),
            crate::views::signal_badge(p, rc_tone, rc_label.to_owned()),
            crate::views::signal_badge(
                p,
                builder_tone,
                format!("BUILDERS: {online_builders}/{total_builders}"),
            ),
            crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                format!("PROJECTS: {}", mantle.enrolled_projects.len()),
            ),
            crate::views::signal_badge(p, crate::theme::SignalTone::Info, cache_label),
        ])
        .spacing(6.0)
        .line_spacing(4.0);

        let mut body = iced::widget::column![summary_badges].spacing(6);

        if !mantle.builder_pool.is_empty() {
            let host_badges: Vec<iced::Element<'a, crate::shell::Message>> = mantle
                .builder_pool
                .iter()
                .map(|node| {
                    let tone = if node.online {
                        crate::theme::SignalTone::Success
                    } else {
                        crate::theme::SignalTone::Warning
                    };
                    let state = if node.online { "UP" } else { "DOWN" };
                    crate::views::signal_badge(
                        p,
                        tone,
                        format!("{} ({}) · {state}", node.host, node.role),
                    )
                })
                .collect();
            body = body.push(
                crate::views::wrap_row(host_badges)
                    .spacing(6.0)
                    .line_spacing(4.0),
            );
        }

        if let Some(build) = &mantle.last_build {
            let outcome_tone = if build.outcome.eq_ignore_ascii_case("success") {
                crate::theme::SignalTone::Success
            } else if build.outcome.is_empty() {
                crate::theme::SignalTone::Queued
            } else {
                crate::theme::SignalTone::Danger
            };
            let receipt = crate::core::abbreviate_id(&build.receipt_identity, RECEIPT_PREVIEW_CHARS);
            let nar_sha = crate::core::abbreviate_id(&build.nar_sha256, NAR_SHA_PREVIEW_CHARS);
            body = body.push(
                crate::views::wrap_row(vec![
                    crate::views::signal_badge(
                        p,
                        outcome_tone,
                        format!("LAST: {}", build.outcome.to_uppercase()),
                    ),
                    crate::views::signal_badge(
                        p,
                        crate::theme::SignalTone::Info,
                        format!("CACHE: {}", build.cache.to_uppercase()),
                    ),
                    iced::widget::text(format!(
                        "{}  ·  RECEIPT: {receipt}  ·  NAR: {nar_sha} ({} B)",
                        build.plan, build.nar_size
                    ))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
                ])
                .spacing(6.0)
                .line_spacing(4.0),
            );
        } else {
            body = body.push(
                iced::widget::text("LAST BUILD: none recorded")
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );
        }

        iced::widget::container(body)
            .padding([12, 16])
            .width(iced::Length::Fill)
            .into()
    }
}
