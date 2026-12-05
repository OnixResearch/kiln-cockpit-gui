//! NASA-1975 Mantle Executor telemetry panel (`GET /api/mantle/status` + SSE `/api/cockpit/events`).

const RECEIPT_PREVIEW_CHARS: usize = 18;
const NAR_SHA_PREVIEW_CHARS: usize = 16;

/// Pure view-model projection for the upgraded `MANTLE EXECUTOR` panel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MantlePanelViewModel {
    pub(crate) reproducibility_badge: String,
    pub(crate) reproducibility_tone: crate::theme::SignalTone,
    pub(crate) recent_builds_line: String,
    pub(crate) cache_diff_line: String,
    pub(crate) provenance_line: String,
}

/// Projects [`crate::core::MantleStatusSnapshot`] into pure, deterministic panel strings and tones.
#[must_use]
pub(crate) fn project_mantle_panel_view_model(
    mantle: &crate::core::MantleStatusSnapshot,
) -> MantlePanelViewModel {
    let reproducibility_badge = format!("REPRO: {}", mantle.reproducibility.badge_label());
    let reproducibility_tone = mantle.reproducibility.signal_tone();
    let recent_builds_line = mantle.format_recent_builds_summary();
    let cache_diff_line = match &mantle.last_cache_diff {
        Some(diff) => format!("CACHE DIFF: {}", diff.format_readout()),
        None => "CACHE DIFF: none recorded".to_owned(),
    };
    let provenance_line = match &mantle.provenance {
        Some(chain) => format!("PROVENANCE: {}", chain.format_chain()),
        None => "PROVENANCE: none recorded".to_owned(),
    };
    MantlePanelViewModel {
        reproducibility_badge,
        reproducibility_tone,
        recent_builds_line,
        cache_diff_line,
        provenance_line,
    }
}

impl crate::shell::CockpitApp {
    pub(super) fn view_mantle_executor_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut panel = iced::widget::column![
            crate::views::panel_header(p, "MANTLE EXECUTOR", "GET /API/MANTLE/STATUS · SSE"),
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
        let vm = project_mantle_panel_view_model(mantle);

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
            crate::views::signal_badge(p, vm.reproducibility_tone, vm.reproducibility_badge),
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

        body = body.push(
            iced::widget::text(vm.recent_builds_line)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
        body = body.push(
            iced::widget::text(vm.cache_diff_line)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
        body = body.push(
            iced::widget::text(vm.provenance_line)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );

        iced::widget::container(body)
            .padding([12, 16])
            .width(iced::Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_full_phase2_telemetry_view_model() {
        let snap = crate::core::MantleStatusSnapshot {
            schema: crate::core::MANTLE_STATUS_SCHEMA_V1.to_owned(),
            available: true,
            doctor_ok: true,
            recent_builds: vec![
                crate::core::MantleLastBuildSummary {
                    plan: "kiln".to_owned(),
                    outcome: "failed".to_owned(),
                    cache: "miss".to_owned(),
                    ..crate::core::MantleLastBuildSummary::default()
                },
                crate::core::MantleLastBuildSummary {
                    plan: "kiln".to_owned(),
                    outcome: "success".to_owned(),
                    cache: "local_hit".to_owned(),
                    ..crate::core::MantleLastBuildSummary::default()
                },
            ],
            last_cache_diff: Some(crate::core::MantleCacheDiffSummary {
                previous_receipt: "b3:1111".to_owned(),
                current_receipt: "b3:2222".to_owned(),
                changed_inputs: vec!["env:RUSTFLAGS".to_owned(), "drv:kiln-core".to_owned()],
                summary: "2 inputs changed".to_owned(),
            }),
            reproducibility: crate::core::MantleReproducibilityState::VerifiedDualHost,
            provenance: Some(crate::core::MantleProvenanceChain {
                commit_sha: "0123456789abcdef".to_owned(),
                aterm_hash: "b3:aaaa1111bbbb2222".to_owned(),
                nar_sha256: "cccc3333dddd4444".to_owned(),
                host_system_path: "x86_64-linux".to_owned(),
            }),
            ..crate::core::MantleStatusSnapshot::default()
        };

        let vm = project_mantle_panel_view_model(&snap);
        assert_eq!(vm.reproducibility_badge, "REPRO: VERIFIED 2-HOST");
        assert_eq!(vm.reproducibility_tone, crate::theme::SignalTone::Success);
        assert_eq!(
            vm.recent_builds_line,
            "RECENT BUILDS (2): success/local_hit, failed/miss"
        );
        assert_eq!(
            vm.cache_diff_line,
            "CACHE DIFF: 2 inputs changed [env:RUSTFLAGS, drv:kiln-core]"
        );
        assert!(vm.provenance_line.starts_with("PROVENANCE: "));
        assert!(vm.provenance_line.contains(" -> "));
        assert!(vm.provenance_line.ends_with(" -> x86_64-linux"));
    }

    #[test]
    fn projects_empty_and_equivocation_states_cleanly() {
        let equiv = crate::core::MantleStatusSnapshot {
            reproducibility: crate::core::MantleReproducibilityState::Equivocation,
            ..crate::core::MantleStatusSnapshot::default()
        };
        let vm = project_mantle_panel_view_model(&equiv);
        assert_eq!(vm.reproducibility_badge, "REPRO: EQUIVOCATION");
        assert_eq!(vm.reproducibility_tone, crate::theme::SignalTone::Danger);
        assert_eq!(vm.recent_builds_line, "RECENT BUILDS (0): none recorded");
        assert_eq!(vm.cache_diff_line, "CACHE DIFF: none recorded");
        assert_eq!(vm.provenance_line, "PROVENANCE: none recorded");

        let single = crate::core::MantleStatusSnapshot {
            reproducibility: crate::core::MantleReproducibilityState::SingleHost,
            ..crate::core::MantleStatusSnapshot::default()
        };
        let single_vm = project_mantle_panel_view_model(&single);
        assert_eq!(single_vm.reproducibility_badge, "REPRO: SINGLE HOST");
        assert_eq!(single_vm.reproducibility_tone, crate::theme::SignalTone::Info);

        let none = crate::core::MantleStatusSnapshot::default();
        let none_vm = project_mantle_panel_view_model(&none);
        assert_eq!(none_vm.reproducibility_badge, "REPRO: NONE");
        assert_eq!(none_vm.reproducibility_tone, crate::theme::SignalTone::Queued);
    }
}
