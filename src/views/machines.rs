//! Machines, live SDLC policy, Slurm cluster, OIDC identity, reconcile plan, and finalizers view.

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, text, text_input,
};
use iced::{Alignment, Element, Length};

use crate::client;
use crate::core::{
    COMPUTE_SCALE_PROVIDERS, DEFAULT_AUTOSCALE_MAX_WORKERS, DEFAULT_AUTOSCALE_MIN_WORKERS,
    DEFAULT_AUTOSCALE_POOL_ID, DEFAULT_SLURM_CANCEL_REASON, LivePolicyReloadMode,
    MAX_MACHINE_SLOT_CAP, PendingMutation, abbreviate_id, classify_slurm_partition_tone,
    classify_slurm_phase_tone, compute_provider_label, compute_provider_wire_str,
    condition_signal_tone, finalizer_clearable_keys, format_condition_badge_label,
    format_machine_conditions_summary, format_slurm_elapsed_limit, format_slurm_max_time,
    machine_is_degraded, machine_matches_filter, prove_compute_scale_apply,
    prove_finalizer_force_clear, prove_live_policy_reload, prove_machine_drain,
    prove_machine_pause, prove_machine_resume, prove_remediation_apply, prove_slurm_cancel,
    slurm_job_state_is_terminal, slurm_readiness_from_status, unavailable_machine_names,
};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::views::{FONT_MONO, FONT_MONO_BOLD, meter_block, panel_header, signal_badge, wrap_row};
use crate::{CockpitApp, Message, live_scale_observation};

impl CockpitApp {
    pub(crate) fn view_machines(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut rows = column![
            panel_header(
                p,
                "ENROLLED MACHINES & LIVE RESOURCE PRESSURE",
                "60 FPS DEMAND-DRIVEN TELEMETRY",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let auth = self.caller_auth_context();
        let unavailable_hosts = unavailable_machine_names(&self.snapshot.machines);
        let mut count = 0usize;
        for m in &self.snapshot.machines {
            if !machine_matches_filter(m, &self.filter) {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let is_paused = m.pause_reason.is_some();
            let is_degraded = machine_is_degraded(m);
            let (state_label, tone) = if is_paused {
                ("PAUSED", SignalTone::Warning)
            } else if m.draining {
                ("DRAINING", SignalTone::Warning)
            } else if m.overloaded {
                ("OVERLOADED", SignalTone::Danger)
            } else if m.health.eq_ignore_ascii_case("available") {
                ("AVAILABLE", SignalTone::Success)
            } else {
                ("UNAVAILABLE", SignalTone::Danger)
            };

            let mut identity_items: Vec<Element<'_, Message>> = vec![
                text(&m.name)
                    .font(FONT_MONO_BOLD)
                    .size(15)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
                signal_badge(p, tone, state_label.to_owned()),
            ];

            if let Some(drift) = &m.drift_state {
                let (drift_label, drift_tone) = match drift.as_str() {
                    "in_sync" => ("IN_SYNC".to_owned(), SignalTone::Success),
                    "drifted" => ("DRIFTED".to_owned(), SignalTone::Warning),
                    "degraded" => ("DEGRADED".to_owned(), SignalTone::Danger),
                    "unknown" => ("DRIFT: UNKNOWN".to_owned(), SignalTone::Queued),
                    other => (
                        format!("DRIFT: {}", other.to_uppercase()),
                        SignalTone::Queued,
                    ),
                };
                identity_items.push(signal_badge(p, drift_tone, drift_label));
            }
            if is_paused && m.draining {
                identity_items.push(signal_badge(p, SignalTone::Warning, "[PAUSED]".to_owned()));
            }

            let live_slot_override = self
                .live_policy
                .as_ref()
                .and_then(|lp| lp.machine_slot_overrides.get(&m.name))
                .copied();
            let effective_cap = live_slot_override
                .unwrap_or_else(|| u32::try_from(m.cap_slots).unwrap_or(MAX_MACHINE_SLOT_CAP))
                .min(MAX_MACHINE_SLOT_CAP);
            let slots_configurable = m.health.eq_ignore_ascii_case("available")
                || m.cap_slots > 0
                || live_slot_override.is_some();
            let dec_slots = effective_cap.saturating_sub(1);
            let inc_slots = effective_cap.saturating_add(1).min(MAX_MACHINE_SLOT_CAP);
            let reload_witness_dec = (slots_configurable && effective_cap > 0)
                .then(|| prove_live_policy_reload(&auth, LivePolicyReloadMode::Reconcile).ok())
                .flatten();
            let reload_witness_inc = (slots_configurable && effective_cap < MAX_MACHINE_SLOT_CAP)
                .then(|| prove_live_policy_reload(&auth, LivePolicyReloadMode::Reconcile).ok())
                .flatten();

            let pause_resume_msg = if is_paused {
                prove_machine_resume(&auth, &m.name, is_degraded)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::ResumeMachine { witness })
                    })
            } else {
                prove_machine_pause(&auth, &m.name, &[], &unavailable_hosts)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::PauseMachine {
                            witness,
                            reason: "kiln-cockpit-gui operator pause".to_owned(),
                        })
                    })
            };
            let drain_msg = prove_machine_drain(&auth, &m.name, !m.draining)
                .ok()
                .map(|witness| Message::RequestMutation(PendingMutation::DrainMachine { witness }));

            let header = row![
                wrap_row(identity_items).spacing(8.0).line_spacing(4.0),
                button(
                    text(if is_paused { "RESUME" } else { "PAUSE" })
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, is_paused))
                .padding([5, 11])
                .on_press_maybe(pause_resume_msg),
                button(
                    text(if m.draining { "UNDRAIN" } else { "DRAIN" })
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, m.draining))
                .padding([5, 11])
                .on_press_maybe(drain_msg),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            let slots_text = if slots_configurable {
                format!("SLOTS {}/{}", m.free_slots, m.cap_slots)
            } else {
                "SLOTS 0/0 (UNCONFIGURED)".to_owned()
            };
            let mut meta_row = row![
                text(slots_text)
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                button(text("-1").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([3, 7])
                    .on_press_maybe(reload_witness_dec.map(|witness| {
                        Message::RequestMutation(PendingMutation::ReloadConfig {
                            witness,
                            machine_slot: Some((m.name.clone(), dec_slots)),
                            autonomous_reconcile: None,
                            auto_remediate: None,
                            reload_from_disk: false,
                        })
                    })),
                button(text("+1").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([3, 7])
                    .on_press_maybe(reload_witness_inc.map(|witness| {
                        Message::RequestMutation(PendingMutation::ReloadConfig {
                            witness,
                            machine_slot: Some((m.name.clone(), inc_slots)),
                            autonomous_reconcile: None,
                            auto_remediate: None,
                            reload_from_disk: false,
                        })
                    })),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if let Some(ov) = live_slot_override {
                meta_row =
                    meta_row.push(signal_badge(p, SignalTone::Info, format!("OVERRIDE:{ov}")));
            }

            meta_row = meta_row.push(
                text(format!("taints={}", m.taint_count))
                    .font(FONT_MONO)
                    .size(11)
                    .color(if m.taint_count > 0 {
                        p.warning
                    } else {
                        p.muted_foreground
                    }),
            );

            let mut item = column![header, meta_row].spacing(8);

            if !m.conditions.is_empty() || m.drift_detail.is_some() {
                let mut cond_items: Vec<Element<'_, Message>> = vec![
                    text("CONDITIONS")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                ];
                for cond in &m.conditions {
                    cond_items.push(signal_badge(
                        p,
                        condition_signal_tone(cond),
                        format_condition_badge_label(cond),
                    ));
                }
                if let Some(detail) = &m.drift_detail {
                    cond_items.push(
                        text(detail)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .into(),
                    );
                }
                item = item.push(wrap_row(cond_items).spacing(6.0).line_spacing(4.0));

                let cond_summary = format_machine_conditions_summary(&m.conditions);
                let has_attention = m.conditions.iter().any(|c| {
                    !c.reason.is_empty()
                        && (!c.status.eq_ignore_ascii_case("true")
                            || c.kind.eq_ignore_ascii_case("degraded"))
                });
                if has_attention && !cond_summary.is_empty() {
                    item = item.push(text(cond_summary).font(FONT_MONO).size(11).color(p.warning));
                }
            }

            if let Some(reason) = &m.pause_reason {
                let display_reason = if reason.trim().is_empty() {
                    "(operator pause)"
                } else {
                    reason.as_str()
                };
                item = item.push(
                    text(format!("PAUSE REASON: {display_reason}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.warning),
                );
            }

            if let (Some(cpu), Some(mem)) = (m.cpu_pct, m.mem_pct) {
                let smooth_cpu = self.gauges.display(&m.name, "cpu", cpu);
                let smooth_mem = self.gauges.display(&m.name, "mem", mem);
                let mut meters = row![
                    meter_block(p, "CPU", smooth_cpu),
                    meter_block(p, "RAM", smooth_mem),
                ]
                .spacing(18);
                if let Some(gpu) = m.gpu_pct {
                    let smooth_gpu = self.gauges.display(&m.name, "gpu", gpu);
                    meters = meters.push(meter_block(p, "GPU", smooth_gpu));
                }
                item = item.push(meters);
            } else {
                item = item.push(
                    text("NO PRESSURE SAMPLE RECEIVED")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                );
            }

            rows = rows.push(container(item).padding([14, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching hosts.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let machines_panel = container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        column![
            machines_panel,
            self.view_live_sdlc_panel(p),
            self.view_slurm_cluster_panel(p),
            self.view_workload_identity_panel(p),
            self.view_reconcile_plan_panel(p),
            self.view_finalizers_panel(p),
        ]
        .spacing(12)
        .into()
    }

    fn view_live_sdlc_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "LIVE SDLC CONTROL & COMPUTE AUTOSCALING",
                "POST /V1/CONFIG/RELOAD · /V1/COMPUTE/SCALE/{PLAN,APPLY}",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let auto_reconcile = self
            .live_policy
            .as_ref()
            .is_some_and(|lp| lp.autonomous_reconcile);
        let auto_remediate = self
            .live_policy
            .as_ref()
            .is_some_and(|lp| lp.auto_remediate);

        let mut policy_items: Vec<Element<'_, Message>> = vec![
            text("LIVE POLICY")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        ];

        if let Some(lp) = &self.live_policy {
            policy_items.push(signal_badge(
                p,
                SignalTone::Info,
                format!("GEN:{}", lp.generation),
            ));
            policy_items.push(signal_badge(
                p,
                if lp.autonomous_reconcile {
                    SignalTone::Success
                } else {
                    SignalTone::Queued
                },
                if lp.autonomous_reconcile {
                    "RECONCILE:ON".to_owned()
                } else {
                    "RECONCILE:OFF".to_owned()
                },
            ));
            policy_items.push(signal_badge(
                p,
                if lp.auto_remediate {
                    SignalTone::Success
                } else {
                    SignalTone::Queued
                },
                if lp.auto_remediate {
                    "AUTO_REMEDIATE:ON".to_owned()
                } else {
                    "AUTO_REMEDIATE:OFF".to_owned()
                },
            ));
            if !lp.machine_slot_overrides.is_empty() {
                policy_items.push(signal_badge(
                    p,
                    SignalTone::Warning,
                    format!("OVERRIDES:{}", lp.machine_slot_overrides.len()),
                ));
            }
        } else {
            policy_items.push(signal_badge(
                p,
                SignalTone::Queued,
                "UNSYNCED (CLICK RELOAD DISK)".to_owned(),
            ));
        }

        let policy_status = wrap_row(policy_items).spacing(8.0).line_spacing(4.0);

        let auth = self.caller_auth_context();
        let policy_actions: Vec<Element<'_, Message>> = vec![
            button(
                text(if auto_reconcile {
                    "RECONCILE: ON"
                } else {
                    "RECONCILE: OFF"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, auto_reconcile))
            .padding([5, 10])
            .on_press_maybe(
                prove_live_policy_reload(&auth, LivePolicyReloadMode::Reconcile)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::ReloadConfig {
                            witness,
                            machine_slot: None,
                            autonomous_reconcile: Some(!auto_reconcile),
                            auto_remediate: None,
                            reload_from_disk: false,
                        })
                    }),
            )
            .into(),
            button(
                text(if auto_remediate {
                    "REMEDIATE: ON"
                } else {
                    "REMEDIATE: OFF"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, auto_remediate))
            .padding([5, 10])
            .on_press_maybe(
                prove_live_policy_reload(&auth, LivePolicyReloadMode::Remediate)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::ReloadConfig {
                            witness,
                            machine_slot: None,
                            autonomous_reconcile: None,
                            auto_remediate: Some(!auto_remediate),
                            reload_from_disk: false,
                        })
                    }),
            )
            .into(),
            button(
                text("RELOAD DISK")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(
                prove_live_policy_reload(&auth, LivePolicyReloadMode::ReloadDisk)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::ReloadConfig {
                            witness,
                            machine_slot: None,
                            autonomous_reconcile: None,
                            auto_remediate: None,
                            reload_from_disk: true,
                        })
                    }),
            )
            .into(),
        ];

        panel = panel
            .push(
                container(
                    column![
                        policy_status,
                        wrap_row(policy_actions).spacing(8.0).line_spacing(6.0),
                    ]
                    .spacing(8),
                )
                .padding([10, 16])
                .width(Length::Fill),
            )
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

        let (queue_depth, active_workers, idle_workers, pressure_permille) =
            live_scale_observation(&self.snapshot);
        let selected_provider_wire = compute_provider_wire_str(self.compute_scale_provider);
        let mut provider_items: Vec<Element<'_, Message>> = vec![
            text("PROVIDER")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        ];
        for kind in COMPUTE_SCALE_PROVIDERS {
            let active = self.compute_scale_provider == kind;
            provider_items.push(
                button(
                    text(compute_provider_label(kind))
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([3, 8])
                .on_press(Message::SelectComputeScaleProvider(kind))
                .into(),
            );
        }
        let provider_row = wrap_row(provider_items).spacing(6.0).line_spacing(4.0);

        let mut scale_info = row![
            text("COMPUTE SCALE")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        if let Some(dec) = &self.autoscale_decision {
            let tone = match dec.action.as_str() {
                "scale_up" => SignalTone::Success,
                "scale_down" => SignalTone::Info,
                "budget_capped" => SignalTone::Danger,
                "cooldown_active" => SignalTone::Warning,
                _ => SignalTone::Queued,
            };
            scale_info = scale_info
                .push(signal_badge(p, tone, dec.action.to_uppercase()))
                .push(
                    text(format!(
                        "{}  {} -> {} (delta {})  ·  {}",
                        dec.pool_id, dec.current_workers, dec.target_workers, dec.delta, dec.reason
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                );
        } else {
            scale_info = scale_info.push(
                text(format!(
                    "POOL {} ({}) · bounds {}..={} · q={} act={} idle={} p={}%",
                    DEFAULT_AUTOSCALE_POOL_ID,
                    selected_provider_wire,
                    DEFAULT_AUTOSCALE_MIN_WORKERS,
                    DEFAULT_AUTOSCALE_MAX_WORKERS,
                    queue_depth,
                    active_workers,
                    idle_workers,
                    pressure_permille / 10,
                ))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::WordOrGlyph)
                .width(Length::Fill),
            );
        }

        let slurm_enabled = self
            .snapshot
            .slurm_status
            .as_ref()
            .is_some_and(|s| s.configured && s.enabled);
        let scale_apply_msg = prove_compute_scale_apply(
            &auth,
            DEFAULT_AUTOSCALE_POOL_ID,
            self.compute_scale_provider,
            slurm_enabled,
        )
        .ok()
        .map(|witness| {
            Message::RequestMutation(PendingMutation::ApplyComputeScale {
                witness,
                min_workers: DEFAULT_AUTOSCALE_MIN_WORKERS,
                max_workers: DEFAULT_AUTOSCALE_MAX_WORKERS,
                queue_depth,
                active_workers,
                idle_workers,
                pressure_permille,
            })
        });
        let scale_actions = wrap_row(vec![
            button(
                text("SCALE PLAN")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(Message::PlanComputeScale)
            .into(),
            button(
                text("SCALE APPLY")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(scale_apply_msg)
            .into(),
        ])
        .spacing(8.0)
        .line_spacing(6.0);

        panel = panel.push(
            container(column![provider_row, scale_info, scale_actions].spacing(8))
                .padding([10, 16])
                .width(Length::Fill),
        );

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_slurm_cluster_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let auth = self.caller_auth_context();
        let slurm_opt = self.snapshot.slurm_status.as_ref();
        let slurm_readiness = slurm_readiness_from_status(slurm_opt);
        let slurm_enabled = slurm_opt.is_some_and(|s| s.configured && s.enabled);

        let mut panel = column![
            panel_header(
                p,
                "SLURM CLUSTER",
                "GET /V1/SLURM/STATUS · POST /V1/SLURM/{SUBMIT,JOBS/:ID/CANCEL}",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        // Status header + active / max_in_flight
        let mut status_items: Vec<Element<'_, Message>> = Vec::new();
        match slurm_opt {
            Some(slurm) if slurm.enabled => {
                let cluster = slurm.cluster.as_deref().unwrap_or("default");
                status_items.push(signal_badge(
                    p,
                    SignalTone::Success,
                    format!("SLURM ONLINE · {cluster}"),
                ));
                status_items.push(signal_badge(
                    p,
                    SignalTone::Info,
                    format!("JOBS {}/{}", slurm.active_jobs, slurm.max_in_flight),
                ));
                if let Some(def_part) = slurm.default_partition.as_deref() {
                    status_items.push(
                        text(format!("DEFAULT: {def_part}"))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None)
                            .into(),
                    );
                }
            }
            Some(slurm) if slurm.configured => {
                let cluster = slurm.cluster.as_deref().unwrap_or("default");
                status_items.push(signal_badge(
                    p,
                    SignalTone::Warning,
                    format!("SLURM DISABLED · {cluster}"),
                ));
            }
            _ => {
                status_items.push(signal_badge(
                    p,
                    SignalTone::Queued,
                    "SLURM UNCONFIGURED".to_owned(),
                ));
            }
        }
        if let Some(err) = slurm_opt.and_then(|s| s.error.as_deref()) {
            status_items.push(
                text(format!("ERR: {err}"))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.danger)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
            );
        }
        panel = panel.push(
            container(wrap_row(status_items).spacing(8.0).line_spacing(4.0))
                .padding([10, 16])
                .width(Length::Fill),
        );

        // Partition summary cards
        if let Some(slurm) = slurm_opt
            && !slurm.partitions.is_empty()
        {
            panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            let mut card_items: Vec<Element<'_, Message>> =
                Vec::with_capacity(slurm.partitions.len());
            for part in &slurm.partitions {
                let state_tone = classify_slurm_partition_tone(&part.state);
                let part_name = part.name.clone();
                let card_body = column![
                    row![
                        text(&part.name)
                            .font(FONT_MONO_BOLD)
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::None),
                        signal_badge(p, state_tone, part.state.to_uppercase()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(format!(
                        "NODES {}/{} IDLE  ·  GPUS {}/{} FREE",
                        part.nodes_idle, part.nodes_total, part.gpus_idle, part.gpus_total
                    ))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                    text(format!(
                        "CPUS {}/{}  ·  MAX {}",
                        part.cpus_idle,
                        part.cpus_total,
                        format_slurm_max_time(part.max_time_minutes)
                    ))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                ]
                .spacing(3);
                card_items.push(
                    button(container(card_body).padding([6, 10]))
                        .style(theme::secondary_button_style(p))
                        .padding(0)
                        .on_press(Message::SlurmPartitionChanged(part_name))
                        .into(),
                );
            }
            panel = panel.push(
                container(
                    column![
                        text("PARTITIONS")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground),
                        wrap_row(card_items).spacing(8.0).line_spacing(6.0),
                    ]
                    .spacing(6),
                )
                .padding([10, 16])
                .width(Length::Fill),
            );
        }

        // Active/recent Slurm jobs list
        if let Some(slurm) = slurm_opt
            && !slurm.jobs.is_empty()
        {
            panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            let mut jobs_col = column![
                text("SLURM JOBS")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
            ]
            .spacing(6);
            for job in &slurm.jobs {
                let phase_tone = classify_slurm_phase_tone(&job.phase);
                let short_corr = abbreviate_id(&job.correlation_id, 10);
                let elapsed_limit =
                    format_slurm_elapsed_limit(job.elapsed_secs, job.time_limit_minutes);
                let tenant_str = job.tenant.as_deref().unwrap_or("-");
                let meta_strip = wrap_row(vec![
                    text(short_corr)
                        .font(FONT_MONO_BOLD)
                        .size(12)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    signal_badge(p, SignalTone::Info, job.external_ref.clone()),
                    signal_badge(p, phase_tone, job.phase.to_uppercase()),
                    text(&job.partition)
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                ])
                .spacing(6.0)
                .line_spacing(4.0);
                let cancel_state = if slurm_job_state_is_terminal(&job.phase) {
                    job.phase.as_str()
                } else if !job.state.trim().is_empty() {
                    job.state.as_str()
                } else {
                    job.phase.as_str()
                };
                let cancel_msg = prove_slurm_cancel(
                    &auth,
                    slurm_readiness.as_ref(),
                    &job.correlation_id,
                    cancel_state,
                )
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::CancelSlurmJob {
                        witness,
                        external_ref: job.external_ref.clone(),
                        reason: DEFAULT_SLURM_CANCEL_REASON.to_owned(),
                    })
                });
                let action_strip = wrap_row(vec![
                    button(
                        text("TAIL LOG")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([4, 9])
                    .on_press(Message::SelectSlurmJob(job.external_ref.clone()))
                    .into(),
                    button(
                        text("CANCEL")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(p))
                    .padding([4, 9])
                    .on_press_maybe(cancel_msg)
                    .into(),
                ])
                .spacing(6.0)
                .line_spacing(4.0);
                let job_row = column![
                    meta_strip,
                    text(format!(
                        "{}  ·  {} GPU / {} CPU / {} MiB  ·  tenant: {}  ·  {}",
                        job.name, job.gpus, job.cpus, job.memory_mb, tenant_str, elapsed_limit
                    ))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph),
                    action_strip,
                ]
                .spacing(4)
                .width(Length::Fill);
                jobs_col = jobs_col.push(job_row);
            }
            panel = panel.push(container(jobs_col).padding([10, 16]).width(Length::Fill));
        } else if slurm_enabled {
            panel = panel
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text("No active or recent Slurm jobs.")
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    )
                    .padding([8, 16]),
                );
        }

        // Compact inline SUBMIT BATCH JOB form (RBAC-gated & disabled when !slurm.enabled)
        panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
        let form = &self.slurm_submit_form;
        let part_placeholder = slurm_opt
            .and_then(|s| s.default_partition.as_deref())
            .unwrap_or("partition");
        let submit_proof = self.prove_slurm_submit_form();
        let submit_enabled = submit_proof.is_ok();
        let submit_hint = if !slurm_enabled {
            Some(
                "Slurm is unconfigured or disabled on coordinator — batch submission unavailable."
                    .to_owned(),
            )
        } else {
            submit_proof.err()
        };

        let mut submit_col = column![
            row![
                text("SUBMIT BATCH JOB")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.foreground),
                horizontal_space(),
                text("POST /v1/slurm/submit")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            ]
            .align_y(Alignment::Center),
            row![
                column![
                    text("PARTITION")
                        .font(FONT_MONO)
                        .size(9)
                        .color(p.muted_foreground),
                    text_input(part_placeholder, &form.partition)
                        .style(theme::input_style(p))
                        .on_input(Message::SlurmPartitionChanged)
                        .padding([5, 8])
                        .size(11)
                        .width(Length::Fill),
                ]
                .spacing(3)
                .width(Length::FillPortion(2)),
                column![
                    text("CPUS")
                        .font(FONT_MONO)
                        .size(9)
                        .color(p.muted_foreground),
                    text_input("cpus", &form.cpus)
                        .style(theme::input_style(p))
                        .on_input(Message::SlurmCpusChanged)
                        .padding([5, 8])
                        .size(11)
                        .width(Length::Fill),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
                column![
                    text("MEM (MB)")
                        .font(FONT_MONO)
                        .size(9)
                        .color(p.muted_foreground),
                    text_input("mem_mb", &form.mem_mb)
                        .style(theme::input_style(p))
                        .on_input(Message::SlurmMemChanged)
                        .padding([5, 8])
                        .size(11)
                        .width(Length::Fill),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
                column![
                    text("GPUS")
                        .font(FONT_MONO)
                        .size(9)
                        .color(p.muted_foreground),
                    text_input("gpus", &form.gpus)
                        .style(theme::input_style(p))
                        .on_input(Message::SlurmGpusChanged)
                        .padding([5, 8])
                        .size(11)
                        .width(Length::Fill),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
                column![
                    text("TIME (MIN)")
                        .font(FONT_MONO)
                        .size(9)
                        .color(p.muted_foreground),
                    text_input("time_min", &form.time_min)
                        .style(theme::input_style(p))
                        .on_input(Message::SlurmTimeChanged)
                        .padding([5, 8])
                        .size(11)
                        .width(Length::Fill),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
            ]
            .spacing(6)
            .align_y(Alignment::End)
            .width(Length::Fill),
            row![
                text_input("command (e.g. nix build .#check)", &form.command)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCommandChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fill),
                button(
                    text("SUBMIT BATCH JOB")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(p))
                .padding([5, 11])
                .on_press_maybe(submit_enabled.then_some(Message::SubmitSlurmJobForm)),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(6);

        if let Some(hint) = submit_hint {
            submit_col = submit_col.push(
                text(hint)
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            );
        }

        panel = panel.push(
            container(submit_col)
                .padding([10, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
        );

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_workload_identity_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "WORKLOAD IDENTITY (OIDC / JWKS)",
                "/.WELL-KNOWN/OPENID-CONFIGURATION · /.WELL-KNOWN/JWKS.JSON",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if let Some(wi) = &self.snapshot.workload_identity {
            let kid_text = wi
                .active_kid
                .as_deref()
                .map_or_else(|| "none".to_owned(), |kid| abbreviate_id(kid, 16));
            let auth_badge = if client::has_bearer_token() {
                signal_badge(p, SignalTone::Success, "BEARER AUTH".to_owned())
            } else {
                signal_badge(p, SignalTone::Queued, "PEER AUTH".to_owned())
            };
            let body = column![
                row![
                    signal_badge(p, SignalTone::Info, format!("KID: {kid_text}")),
                    signal_badge(
                        p,
                        if wi.key_count > 0 {
                            SignalTone::Success
                        } else {
                            SignalTone::Warning
                        },
                        format!("JWKS KEYS: {}", wi.key_count),
                    ),
                    auth_badge,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!("ISSUER: {}  ·  JWKS: {}", wi.issuer, wi.jwks_uri))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(6);
            panel = panel.push(container(body).padding([12, 16]).width(Length::Fill));
        } else {
            panel = panel.push(
                container(
                    text("Workload Identity OIDC/JWKS unavailable (older server or endpoint 404).")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(Length::Fill),
            );
        }

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_reconcile_plan_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "DRY-RUN RECONCILE & REMEDIATION PLAN",
                "GET /V1/RECONCILE/PLAN · POST /V1/REMEDIATE/{PLAN,APPLY}",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if let Some(plan) = &self.snapshot.reconcile_plan {
            let mode_badge = signal_badge(
                p,
                SignalTone::Info,
                if plan.dry_run {
                    "DRY_RUN".to_owned()
                } else {
                    "LIVE_PLAN".to_owned()
                },
            );
            let status_badge = if plan.halted {
                signal_badge(p, SignalTone::Danger, "HALTED".to_owned())
            } else {
                signal_badge(p, SignalTone::Success, "READY".to_owned())
            };

            let summary_row = wrap_row(vec![
                mode_badge,
                status_badge,
                text(format!(
                    "DRIFT ACTIONS: {}  ·  FINALIZER ACTIONS: {}",
                    plan.drift_action_count, plan.finalizer_action_count
                ))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(text::Wrapping::WordOrGlyph)
                .into(),
            ])
            .spacing(10.0)
            .line_spacing(4.0);

            let breakdown_row = text(format!(
                "HOSTS: IN_SYNC {} · DRIFTED {} · DEGRADED {}  |  ATTEMPTS: TERM {} · STUCK {}",
                plan.in_sync_count,
                plan.drifted_count,
                plan.degraded_count,
                plan.terminating_attempts,
                plan.stuck_attempts,
            ))
            .font(FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(text::Wrapping::WordOrGlyph);

            let mut body = column![summary_row, breakdown_row].spacing(6);
            if let Some(reason) = &plan.halt_reason {
                body = body.push(
                    text(format!("HALT REASON: {reason}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.danger),
                );
            }
            panel = panel.push(container(body).padding([12, 16]).width(Length::Fill));
        } else {
            panel = panel.push(
                container(
                    text("Reconcile plan unavailable (endpoint 404 or disconnected).")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(Length::Fill),
            );
        }

        panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

        let mut remediation_info = row![
            text("REMEDIATION")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        if let Some(preview) = &self.remediation_preview {
            let tone = match preview.action.as_str() {
                "enqueue_repair_work" => SignalTone::Success,
                "escalate_operator" => SignalTone::Danger,
                "defer_cooldown" | "skip_active_duplicate" => SignalTone::Warning,
                _ => SignalTone::Queued,
            };
            remediation_info = remediation_info
                .push(signal_badge(p, tone, preview.action.to_uppercase()))
                .push(
                    text(format!(
                        "{}  ·  {}",
                        abbreviate_id(&preview.fingerprint, 12),
                        preview.reason
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.foreground)
                    .width(Length::Fill),
                );
        } else {
            remediation_info = remediation_info.push(
                text("Zero side-effects policy probe.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .width(Length::Fill),
            );
        }
        let remediation_error_summary = self.remediation_preview.as_ref().map_or_else(
            || "cockpit operator remediation trigger".to_owned(),
            |preview| preview.reason.clone(),
        );
        let auth = self.caller_auth_context();
        let apply_remediation_msg = prove_remediation_apply(&auth, "onixresearch/kiln")
            .ok()
            .map(|witness| {
                Message::RequestMutation(PendingMutation::ApplyRemediation {
                    witness,
                    repository: "onixresearch/kiln".to_owned(),
                    branch: "main".to_owned(),
                    revision: "HEAD".to_owned(),
                    candidate_id: "cockpit-live-remediate".to_owned(),
                    gate_name: "cargo-test".to_owned(),
                    error_summary: remediation_error_summary,
                })
            });
        let remediation_actions = wrap_row(vec![
            button(
                text("PREVIEW")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(Message::PreviewRemediation)
            .into(),
            button(
                text("APPLY REMEDIATION")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(apply_remediation_msg)
            .into(),
        ])
        .spacing(8.0)
        .line_spacing(6.0);
        panel = panel.push(
            container(column![remediation_info, remediation_actions].spacing(8))
                .padding([10, 16])
                .width(Length::Fill),
        );

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_finalizers_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "LIFECYCLE FINALIZERS",
                "TERMINATING & STUCK CLEANUP OBLIGATIONS · POST /V1/FINALIZERS/{ID}/FORCE-CLEAR",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if self.snapshot.finalizers.is_empty() {
            panel = panel.push(
                container(
                    text("No active or stuck lifecycle finalizers.")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(Length::Fill),
            );
        } else {
            let reason_bar = container(
                row![
                    text("FORCE-CLEAR REASON")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.muted_foreground),
                    text_input(
                        "Single-line operator reason for force-clear…",
                        &self.finalizer_reason
                    )
                    .style(theme::input_style(p))
                    .on_input(Message::FinalizerReasonChanged)
                    .width(Length::Fill)
                    .padding([6, 10])
                    .size(11),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 16])
            .width(Length::Fill);
            panel = panel
                .push(reason_bar)
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

            for (idx, fin) in self.snapshot.finalizers.iter().enumerate() {
                if idx > 0 {
                    panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
                }
                let is_stuck = fin.phase.eq_ignore_ascii_case("finalizer_stuck");
                let is_terminal = fin.phase.eq_ignore_ascii_case("terminal");
                let tone = if is_stuck {
                    SignalTone::Danger
                } else if is_terminal {
                    SignalTone::Success
                } else {
                    SignalTone::Warning
                };

                let fin_header = row![
                    text(abbreviate_id(&fin.attempt, 20))
                        .font(FONT_MONO_BOLD)
                        .size(12)
                        .color(p.foreground),
                    signal_badge(p, tone, fin.phase.to_uppercase()),
                    text(format!("PENDING: {}", fin.pending_count))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                let mut row_col = column![fin_header].spacing(6);
                if fin.stuck_key.is_some() || fin.last_error.is_some() {
                    let detail = format!(
                        "{}{}",
                        fin.stuck_key
                            .as_deref()
                            .map_or_else(String::new, |k| format!("stuck_key={k}  ")),
                        fin.last_error.as_deref().unwrap_or(""),
                    );
                    row_col =
                        row_col.push(text(detail).font(FONT_MONO).size(11).color(if is_stuck {
                            p.danger
                        } else {
                            p.muted_foreground
                        }));
                }
                let clearable =
                    finalizer_clearable_keys(fin, &self.snapshot.finalizer_pending_keys);
                if !clearable.is_empty() {
                    let auth = self.caller_auth_context();
                    let pending_refs: Vec<&str> = clearable.iter().map(String::as_str).collect();
                    let mut action_items: Vec<Element<'_, Message>> =
                        Vec::with_capacity(clearable.len());
                    for key in &clearable {
                        let clear_msg = prove_finalizer_force_clear(
                            &auth,
                            &fin.attempt,
                            &fin.phase,
                            &pending_refs,
                            key,
                            &self.finalizer_reason,
                        )
                        .ok()
                        .map(|witness| {
                            Message::RequestMutation(PendingMutation::ForceClearFinalizer {
                                witness,
                            })
                        });
                        action_items.push(
                            button(
                                text(format!("FORCE CLEAR {key}"))
                                    .font(FONT_MONO_BOLD)
                                    .size(10)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::danger_button_style(p))
                            .padding([4, 9])
                            .on_press_maybe(clear_msg)
                            .into(),
                        );
                    }
                    row_col = row_col.push(wrap_row(action_items).spacing(8.0).line_spacing(6.0));
                }
                panel = panel.push(container(row_col).padding([10, 16]).width(Length::Fill));
            }
        }

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }
}
