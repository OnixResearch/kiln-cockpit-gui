//! NASA-1975 Mantle Executor telemetry panel (`GET /api/mantle/status` + SSE `/api/cockpit/events`).

const RECEIPT_PREVIEW_CHARS: usize = 18;
const NAR_SHA_PREVIEW_CHARS: usize = 16;
const MAX_MANTLE_TRIGGER_PROJECTS: usize = 8;

/// Typed operator trigger action rendered in the `MANTLE EXECUTOR` panel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MantleTriggerAction {
    Canary,
    ProjectBuild(String),
}

impl MantleTriggerAction {
    pub(crate) fn into_message(self) -> crate::shell::Message {
        match self {
            Self::Canary => crate::shell::Message::TriggerMantleCanary,
            Self::ProjectBuild(project) => {
                crate::shell::Message::TriggerMantleProjectBuild(project)
            }
        }
    }
}

/// Pure view-model for one interactive Mantle build trigger button.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MantleTriggerButtonVm {
    pub(crate) label: String,
    pub(crate) action: MantleTriggerAction,
    pub(crate) enabled: bool,
}

/// Pure view-model for one Tailscale Mantle CAS `:7780` peer status chip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MantleCasPeerChipVm {
    pub(crate) label: String,
    pub(crate) tone: crate::theme::SignalTone,
}

/// Pure view-model projection for the upgraded `MANTLE EXECUTOR` panel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MantlePanelViewModel {
    pub(crate) sse_badge: String,
    pub(crate) sse_tone: crate::theme::SignalTone,
    pub(crate) reproducibility_badge: String,
    pub(crate) reproducibility_tone: crate::theme::SignalTone,
    pub(crate) cas_mesh_badge: Option<(String, crate::theme::SignalTone)>,
    pub(crate) cas_peer_chips: Vec<MantleCasPeerChipVm>,
    pub(crate) recent_builds_line: String,
    pub(crate) cache_diff_line: String,
    pub(crate) provenance_line: String,
    pub(crate) triggers: Vec<MantleTriggerButtonVm>,
}

/// Projects [`crate::core::MantleStatusSnapshot`] and [`crate::sse::SseConnectionState`]
/// into pure, deterministic panel strings, tones, and interactive trigger buttons.
#[must_use]
pub(crate) fn project_mantle_panel_view_model(
    mantle: &crate::core::MantleStatusSnapshot,
    sse_state: crate::sse::SseConnectionState,
    trigger_inflight: bool,
) -> MantlePanelViewModel {
    let sse_badge = sse_state.badge_label();
    let sse_tone = sse_state.signal_tone();
    let reproducibility_badge = format!("REPRO: {}", mantle.reproducibility.badge_label());
    let reproducibility_tone = mantle.reproducibility.signal_tone();
    let cas_mesh_badge = mantle.cas_mesh_badge();
    let cas_peer_chips: Vec<MantleCasPeerChipVm> = mantle
        .cas_peer_health
        .iter()
        .take(crate::core::MAX_CAS_PEERS)
        .map(|peer| MantleCasPeerChipVm {
            label: peer.format_chip_label(),
            tone: peer.signal_tone(),
        })
        .collect();
    let recent_builds_line = mantle.format_recent_builds_summary();
    let cache_diff_line = match &mantle.last_cache_diff {
        Some(diff) => format!("CACHE DIFF: {}", diff.format_readout()),
        None => "CACHE DIFF: none recorded".to_owned(),
    };
    let provenance_line = match &mantle.provenance {
        Some(chain) => format!("PROVENANCE: {}", chain.format_chain()),
        None => "PROVENANCE: none recorded".to_owned(),
    };

    let can_trigger = mantle.available && !trigger_inflight;
    let mut triggers = Vec::with_capacity(
        1usize.saturating_add(mantle.enrolled_projects.len().min(MAX_MANTLE_TRIGGER_PROJECTS)),
    );
    triggers.push(MantleTriggerButtonVm {
        label: if trigger_inflight {
            "CANARY RUNNING…".to_owned()
        } else {
            "RUN CANARY".to_owned()
        },
        action: MantleTriggerAction::Canary,
        enabled: can_trigger,
    });
    for project in mantle
        .enrolled_projects
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .take(MAX_MANTLE_TRIGGER_PROJECTS)
    {
        triggers.push(MantleTriggerButtonVm {
            label: format!("BUILD {}", project.to_uppercase()),
            action: MantleTriggerAction::ProjectBuild(project.to_owned()),
            enabled: can_trigger,
        });
    }

    MantlePanelViewModel {
        sse_badge,
        sse_tone,
        reproducibility_badge,
        reproducibility_tone,
        cas_mesh_badge,
        cas_peer_chips,
        recent_builds_line,
        cache_diff_line,
        provenance_line,
        triggers,
    }
}

impl crate::shell::CockpitApp {
    pub(super) fn view_mantle_executor_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut panel = iced::widget::column![
            crate::views::panel_header(
                p,
                "MANTLE EXECUTOR",
                "GET /API/MANTLE/STATUS · SSE · POST /API/MANTLE/{CANARY,BUILD}",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        if let Some(mantle) = &self.snapshot.mantle_status {
            panel = panel.push(self.view_mantle_executor_body(p, mantle));
        } else {
            panel = panel.push(
                iced::widget::container(
                    iced::widget::column![
                        crate::views::wrap_row(vec![crate::views::signal_badge(
                            p,
                            self.sse_state.signal_tone(),
                            self.sse_state.badge_label(),
                        )])
                        .spacing(6.0)
                        .line_spacing(4.0),
                        iced::widget::text(
                            "Mantle Executor telemetry unavailable (older server or endpoint 404).",
                        )
                        .font(crate::views::FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(6),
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
        &'a self,
        p: crate::theme::KilnPalette,
        mantle: &'a crate::core::MantleStatusSnapshot,
    ) -> iced::Element<'a, crate::shell::Message> {
        let vm =
            project_mantle_panel_view_model(mantle, self.sse_state, self.mantle_trigger_inflight);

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

        let (online_builders, total_builders) = if !mantle.builder_pool.is_empty() {
            (mantle.online_builder_count(), mantle.builder_pool.len())
        } else {
            (self.snapshot.builders_online, self.snapshot.builders_total)
        };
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

        let mut summary_items = vec![
            crate::views::signal_badge(p, status_tone, status_label.to_owned()),
            crate::views::signal_badge(p, vm.sse_tone, vm.sse_badge),
            crate::views::signal_badge(p, rc_tone, rc_label.to_owned()),
            crate::views::signal_badge(
                p,
                builder_tone,
                format!("BUILDERS: {online_builders}/{total_builders}"),
            ),
        ];
        if let Some((cas_label, cas_tone)) = vm.cas_mesh_badge {
            summary_items.push(crate::views::signal_badge(p, cas_tone, cas_label));
        }
        summary_items.extend([
            crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                format!("PROJECTS: {}", mantle.enrolled_projects.len()),
            ),
            crate::views::signal_badge(p, crate::theme::SignalTone::Info, cache_label),
            crate::views::signal_badge(p, vm.reproducibility_tone, vm.reproducibility_badge),
        ]);
        let summary_badges = crate::views::wrap_row(summary_items)
            .spacing(6.0)
            .line_spacing(4.0);

        let mut body = iced::widget::column![summary_badges].spacing(6);

        let trigger_buttons: Vec<iced::Element<'a, crate::shell::Message>> = vm
            .triggers
            .into_iter()
            .map(|btn| {
                let is_canary = matches!(btn.action, MantleTriggerAction::Canary);
                let button = iced::widget::button(
                    iced::widget::text(btn.label)
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .padding([5, 10])
                .on_press_maybe(btn.enabled.then(|| btn.action.into_message()));
                if is_canary {
                    button.style(crate::theme::primary_button_style(p)).into()
                } else {
                    button.style(crate::theme::secondary_button_style(p)).into()
                }
            })
            .collect();
        body = body.push(
            crate::views::wrap_row(trigger_buttons)
                .spacing(6.0)
                .line_spacing(4.0),
        );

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

        if !vm.cas_peer_chips.is_empty() {
            let cas_chips: Vec<iced::Element<'a, crate::shell::Message>> = vm
                .cas_peer_chips
                .into_iter()
                .map(|chip| crate::views::signal_badge(p, chip.tone, chip.label))
                .collect();
            body = body.push(
                crate::views::wrap_row(cas_chips)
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
            enrolled_projects: vec!["kiln".to_owned(), "mantle".to_owned()],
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

        let vm = project_mantle_panel_view_model(
            &snap,
            crate::sse::SseConnectionState::Live {
                last_heartbeat_ms: 42_000,
                events_received: 5,
            },
            false,
        );
        assert_eq!(vm.sse_badge, "SSE: LIVE");
        assert_eq!(vm.sse_tone, crate::theme::SignalTone::Success);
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
        assert_eq!(
            vm.triggers,
            vec![
                MantleTriggerButtonVm {
                    label: "RUN CANARY".to_owned(),
                    action: MantleTriggerAction::Canary,
                    enabled: true,
                },
                MantleTriggerButtonVm {
                    label: "BUILD KILN".to_owned(),
                    action: MantleTriggerAction::ProjectBuild("kiln".to_owned()),
                    enabled: true,
                },
                MantleTriggerButtonVm {
                    label: "BUILD MANTLE".to_owned(),
                    action: MantleTriggerAction::ProjectBuild("mantle".to_owned()),
                    enabled: true,
                },
            ]
        );
    }

    #[test]
    fn projects_empty_and_equivocation_states_cleanly() {
        let equiv = crate::core::MantleStatusSnapshot {
            reproducibility: crate::core::MantleReproducibilityState::Equivocation,
            ..crate::core::MantleStatusSnapshot::default()
        };
        let vm = project_mantle_panel_view_model(
            &equiv,
            crate::sse::SseConnectionState::Reconnecting {
                attempt: 3,
                backoff_ms: 4_000,
            },
            false,
        );
        assert_eq!(vm.sse_badge, "SSE: RECONNECTING (#3 · 4s)");
        assert_eq!(vm.sse_tone, crate::theme::SignalTone::Warning);
        assert_eq!(vm.reproducibility_badge, "REPRO: EQUIVOCATION");
        assert_eq!(vm.reproducibility_tone, crate::theme::SignalTone::Danger);
        assert_eq!(vm.recent_builds_line, "RECENT BUILDS (0): none recorded");
        assert_eq!(vm.cache_diff_line, "CACHE DIFF: none recorded");
        assert_eq!(vm.provenance_line, "PROVENANCE: none recorded");
        // Unavailable Mantle disables triggers fail-closed.
        assert_eq!(vm.triggers.len(), 1);
        assert!(vm.triggers.first().is_some_and(|b| !b.enabled));

        let single = crate::core::MantleStatusSnapshot {
            reproducibility: crate::core::MantleReproducibilityState::SingleHost,
            ..crate::core::MantleStatusSnapshot::default()
        };
        let single_vm = project_mantle_panel_view_model(
            &single,
            crate::sse::SseConnectionState::Connecting,
            false,
        );
        assert_eq!(single_vm.sse_badge, "SSE: CONNECTING");
        assert_eq!(single_vm.sse_tone, crate::theme::SignalTone::Info);
        assert_eq!(single_vm.reproducibility_badge, "REPRO: SINGLE HOST");
        assert_eq!(single_vm.reproducibility_tone, crate::theme::SignalTone::Info);

        let none = crate::core::MantleStatusSnapshot::default();
        let none_vm = project_mantle_panel_view_model(
            &none,
            crate::sse::SseConnectionState::Disconnected,
            false,
        );
        assert_eq!(none_vm.sse_badge, "SSE: DISCONNECTED");
        assert_eq!(none_vm.sse_tone, crate::theme::SignalTone::Queued);
        assert_eq!(none_vm.reproducibility_badge, "REPRO: NONE");
        assert_eq!(none_vm.reproducibility_tone, crate::theme::SignalTone::Queued);
    }

    #[test]
    fn trigger_buttons_disable_inflight_skip_blank_names_and_enforce_cap() {
        let mut projects = vec!["  ".to_owned(), "".to_owned()];
        for idx in 0..12 {
            projects.push(format!("proj-{idx}"));
        }
        let snap = crate::core::MantleStatusSnapshot {
            available: true,
            doctor_ok: true,
            enrolled_projects: projects,
            ..crate::core::MantleStatusSnapshot::default()
        };

        let vm_idle = project_mantle_panel_view_model(
            &snap,
            crate::sse::SseConnectionState::Live {
                last_heartbeat_ms: 1,
                events_received: 1,
            },
            false,
        );
        assert_eq!(vm_idle.triggers.len(), 1 + MAX_MANTLE_TRIGGER_PROJECTS);
        assert!(vm_idle.triggers.iter().all(|b| b.enabled));
        assert!(matches!(
            vm_idle.triggers.first().map(|b| b.action.clone().into_message()),
            Some(crate::shell::Message::TriggerMantleCanary)
        ));
        assert!(matches!(
            vm_idle.triggers.get(1).map(|b| b.action.clone().into_message()),
            Some(crate::shell::Message::TriggerMantleProjectBuild(p)) if p == "proj-0"
        ));

        let vm_busy = project_mantle_panel_view_model(
            &snap,
            crate::sse::SseConnectionState::Live {
                last_heartbeat_ms: 1,
                events_received: 1,
            },
            true,
        );
        assert!(vm_busy.triggers.iter().all(|b| !b.enabled));
        assert_eq!(
            vm_busy.triggers.first().map(|b| b.label.as_str()),
            Some("CANARY RUNNING…")
        );
    }

    #[test]
    fn projects_cas_mesh_badge_and_per_peer_chips() {
        let snap = crate::core::MantleStatusSnapshot {
            available: true,
            doctor_ok: true,
            cas_peer_health: vec![
                crate::core::MantleCasPeerHealth {
                    host: "britton-desktop".to_owned(),
                    address: "100.110.43.11".to_owned(),
                    cache_endpoint: "http://100.110.43.11:7780".to_owned(),
                    reachable: true,
                    healthy: true,
                    status_code: Some(200),
                    error: None,
                },
                crate::core::MantleCasPeerHealth {
                    host: "aspen3".to_owned(),
                    address: "100.110.43.12".to_owned(),
                    cache_endpoint: "http://100.110.43.12:7780".to_owned(),
                    reachable: false,
                    healthy: false,
                    status_code: None,
                    error: Some("connection refused".to_owned()),
                },
            ],
            ..crate::core::MantleStatusSnapshot::default()
        };

        let vm = project_mantle_panel_view_model(
            &snap,
            crate::sse::SseConnectionState::Live {
                last_heartbeat_ms: 1_000,
                events_received: 2,
            },
            false,
        );
        assert_eq!(
            vm.cas_mesh_badge,
            Some((
                "CAS MESH: 1/2 ONLINE".to_owned(),
                crate::theme::SignalTone::Warning
            ))
        );
        assert_eq!(
            vm.cas_peer_chips,
            vec![
                MantleCasPeerChipVm {
                    label: "britton-desktop :7780 OK".to_owned(),
                    tone: crate::theme::SignalTone::Success,
                },
                MantleCasPeerChipVm {
                    label: "aspen3 :7780 DOWN".to_owned(),
                    tone: crate::theme::SignalTone::Danger,
                },
            ]
        );
    }
}
