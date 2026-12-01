//! Work queue, merge train, PR approvals, and work inspector view.

use iced::widget::{
    Space, button, column, container, horizontal_rule, horizontal_space, row, text, text_input,
    vertical_rule,
};
use iced::{Alignment, Element, Length};

use crate::core::{
    CockpitTab, DEFAULT_WORK_CANCEL_REASON, MAX_TOP_WORK_REPOS, MAX_WORK_PRIORITY, PendingMutation,
    WORK_PAGE_SIZE, WorkStatusFilter, abbreviate_id, classify_merge_train_status_tone,
    classify_work_badge, filter_and_sort_work_scoped, format_work_secondary_meta, matches_filter,
    merge_train_entry_matches_filter, summarize_fairness_strip, summarize_work_queue,
    summarize_work_repos, work_meta_key,
};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::views::{
    FONT_MONO, FONT_MONO_BOLD, FONT_SANS, FONT_SANS_SEMI, merge_train_metric_pill, panel_header,
    signal_badge,
};
use crate::{CockpitApp, Message};

impl CockpitApp {
    fn view_merge_train_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut panel = column![
            panel_header(
                p,
                "MERGE QUEUE (MERGE TRAIN)",
                "GET /V1/MERGE-TRAIN/STATUS · FIFO BATCH & BISECT",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let Some(mt) = &self.snapshot.merge_train else {
            panel = panel.push(
                container(
                    text("Merge train unavailable (older server or endpoint 404).")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([8, 16])
                .width(Length::Fill),
            );
            return container(panel)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p))
                .into();
        };

        let repo_label = mt.repository.as_deref().unwrap_or("unassigned");
        let base_suffix = mt
            .target_base_sha
            .as_deref()
            .map(|sha| format!("  ·  base {}", abbreviate_id(sha, 8)))
            .unwrap_or_default();
        let status_badge = if mt.paused {
            signal_badge(p, SignalTone::Warning, "PAUSED".to_owned())
        } else {
            signal_badge(p, SignalTone::Success, "ACTIVE".to_owned())
        };

        let mut header_row = row![
            text(format!("{repo_label} -> {}{base_suffix}", mt.target_branch))
                .font(FONT_MONO_BOLD)
                .size(12)
                .color(p.foreground),
            status_badge,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if let Some(batch_id) = &mt.active_batch_id {
            let batch_prs = if mt.active_batch_prs.is_empty() {
                String::new()
            } else {
                let list = mt
                    .active_batch_prs
                    .iter()
                    .map(|pr| format!("#{pr}"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(" ({list})")
            };
            let (batch_tone, batch_prefix) = if mt.active_batch_is_bisect {
                (SignalTone::Warning, "BISECT BATCH")
            } else {
                (SignalTone::Info, "BATCH")
            };
            header_row = header_row.push(signal_badge(
                p,
                batch_tone,
                format!("{batch_prefix} {}{batch_prs}", abbreviate_id(batch_id, 12)),
            ));
        }

        if let Some(phase) = &mt.bisect_phase {
            header_row = header_row.push(signal_badge(
                p,
                SignalTone::Warning,
                format!("BISECT: {}", phase.to_uppercase()),
            ));
        }

        header_row = header_row.push(horizontal_space()).push(
            button(
                text(if mt.paused { "RESUME" } else { "PAUSE" })
                    .font(FONT_MONO_BOLD)
                    .size(11),
            )
            .style(theme::action_button_style(p, mt.paused))
            .padding([5, 11])
            .on_press(Message::RequestMutation(PendingMutation::MergeTrainPause {
                pause: !mt.paused,
            })),
        );

        let mut status_block = column![header_row].spacing(4);
        if mt.paused && (mt.paused_by.is_some() || mt.paused_reason.is_some()) {
            let by = mt.paused_by.as_deref().unwrap_or("operator");
            let reason_suffix = mt
                .paused_reason
                .as_deref()
                .map(|r| format!("  ·  {r}"))
                .unwrap_or_default();
            status_block = status_block.push(
                text(format!("PAUSED BY {by}{reason_suffix}"))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.warning),
            );
        }

        let ejected_total = mt
            .metrics
            .bisect_ejected_total
            .saturating_add(mt.metrics.logic_kickback_total);
        let metrics_strip = row![
            merge_train_metric_pill(p, "QUEUED", format!("{}", mt.queue.len()), p.foreground),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            merge_train_metric_pill(
                p,
                "LANDED",
                format!("{}", mt.metrics.landed_total),
                if mt.metrics.landed_total > 0 {
                    p.success
                } else {
                    p.foreground
                },
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            merge_train_metric_pill(
                p,
                "EJECTED",
                format!("{ejected_total}"),
                if ejected_total > 0 {
                    p.danger
                } else {
                    p.foreground
                },
            ),
            vertical_rule(1).style(theme::hairline_rule_style(p)),
            merge_train_metric_pill(
                p,
                "AUTOFIX",
                format!("{}", mt.metrics.mechanical_autofix_total),
                if mt.metrics.mechanical_autofix_total > 0 {
                    p.info
                } else {
                    p.foreground
                },
            ),
        ]
        .height(Length::Fixed(42.0))
        .width(Length::Fill);

        panel = panel
            .push(
                container(status_block)
                    .padding([10, 16])
                    .width(Length::Fill),
            )
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
            .push(metrics_strip);

        let mut matched_count = 0usize;
        for entry in &mt.queue {
            if !merge_train_entry_matches_filter(entry, &self.filter) {
                continue;
            }
            panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            matched_count += 1;

            let tone = classify_merge_train_status_tone(&entry.status);
            let short_sha = if entry.head_sha.is_empty() {
                "n/a".to_owned()
            } else {
                entry.head_sha.chars().take(8).collect()
            };
            let mut meta_parts = vec![short_sha];
            if !entry.author.is_empty() {
                meta_parts.push(entry.author.clone());
            }
            if let Some(cid) = &entry.change_id {
                meta_parts.push(abbreviate_id(cid, 12));
            }
            let pr_row = row![
                text(format!("#{}", entry.position))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.muted_foreground)
                    .width(Length::Fixed(36.0)),
                text(format!("PR #{}", entry.pr_number))
                    .font(FONT_MONO_BOLD)
                    .size(12)
                    .color(p.foreground)
                    .width(Length::Fixed(76.0)),
                container(signal_badge(p, tone, entry.status.to_uppercase()))
                    .width(Length::Fixed(92.0)),
                text(meta_parts.join("  ·  "))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                button(text("DEQUEUE").font(FONT_MONO_BOLD).size(10))
                    .style(theme::danger_button_style(p))
                    .padding([4, 10])
                    .on_press(Message::RequestMutation(
                        PendingMutation::MergeTrainDequeue {
                            pr_number: entry.pr_number,
                        },
                    )),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            panel = panel.push(container(pr_row).padding([8, 16]).width(Length::Fill));
        }

        if matched_count == 0 {
            let empty_msg = if mt.queue.is_empty() {
                "Merge queue is empty."
            } else {
                "No matching queued PRs."
            };
            panel = panel
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text(empty_msg)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    )
                    .padding([8, 16])
                    .width(Length::Fill),
                );
        }

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    pub(crate) fn view_work(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let expected_rv = self.current_expected_rv();
        let counts = summarize_work_queue(
            &self.snapshot.work,
            &self.snapshot.work_meta,
            &self.snapshot.work_summary,
        );
        let top_repos = summarize_work_repos(&self.snapshot.work);
        let filtered_all = filter_and_sort_work_scoped(
            &self.snapshot.work,
            &self.snapshot.work_meta,
            self.work_status_filter,
            self.work_repo_filter.as_deref(),
            &self.filter,
            self.work_sort_mode,
            self.work_mine_only
                .then_some(self.snapshot.whoami.as_ref())
                .flatten(),
        );
        let total_matching = filtered_all.len();
        let display_limit = if self.work_show_all {
            total_matching
        } else {
            WORK_PAGE_SIZE
        };
        let visible_rows: Vec<_> = filtered_all.into_iter().take(display_limit).collect();

        // Action Bar row 1: Status filter pills + Sort toggle + Admit Work toggle.
        let status_pills = [
            (WorkStatusFilter::All, format!("ALL ({})", counts.total)),
            (
                WorkStatusFilter::FleetReady,
                format!("FLEET ({})", counts.fleet_ready),
            ),
            (
                WorkStatusFilter::Exhausted,
                format!("EXHAUSTED ({})", counts.exhausted),
            ),
            (
                WorkStatusFilter::Blocked,
                format!("BLOCKED ({})", counts.blocked),
            ),
            (
                WorkStatusFilter::Lattice,
                format!("LATTICE ({})", counts.lattice),
            ),
        ];
        let mut action_row = row![].spacing(6).align_y(Alignment::Center);
        for (filter_kind, label) in status_pills {
            let active = self.work_status_filter == filter_kind;
            action_row = action_row.push(
                button(text(label).font(FONT_MONO_BOLD).size(10))
                    .style(theme::action_button_style(p, active))
                    .padding([5, 9])
                    .on_press(Message::SetWorkStatusFilter(filter_kind)),
            );
        }
        if counts.truncated {
            action_row =
                action_row.push(signal_badge(p, SignalTone::Warning, "TRUNCATED".to_owned()));
        }
        action_row = action_row.push(horizontal_space());
        if self.modules.is_enabled(CockpitTab::Cairn) {
            action_row = action_row.push(
                button(text("MANAGE PROJECTS").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 10])
                    .on_press(Message::SelectTab(CockpitTab::Cairn)),
            );
        }
        action_row = action_row
            .push(
                button(
                    text(self.work_sort_mode.label())
                        .font(FONT_MONO_BOLD)
                        .size(10),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press(Message::CycleWorkSortMode),
            )
            .push(
                button(
                    text(if self.work_show_admit_form {
                        "CLOSE ADMIT"
                    } else {
                        "+ ADMIT WORK"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10),
                )
                .style(theme::action_button_style(p, !self.work_show_admit_form))
                .padding([5, 11])
                .on_press_maybe(
                    perms
                        .can_mutate_work
                        .then_some(Message::ToggleWorkAdmitForm),
                ),
            );

        // Action Bar row 2: Repo quick-filter chips (ALL REPOS + top 6).
        let mut repo_chips = row![
            button(
                text(format!("ALL REPOS ({})", self.snapshot.work.len()))
                    .font(FONT_MONO_BOLD)
                    .size(10),
            )
            .style(theme::action_button_style(
                p,
                self.work_repo_filter.is_none()
            ))
            .padding([4, 8])
            .on_press(Message::ToggleWorkRepoFilter(None)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (repo, count) in top_repos.into_iter().take(MAX_TOP_WORK_REPOS) {
            let active = self.work_repo_filter.as_deref() == Some(repo.as_str());
            let short_repo = repo.rsplit('/').next().unwrap_or(&repo);
            repo_chips = repo_chips.push(
                button(
                    text(format!("{short_repo} ({count})"))
                        .font(FONT_MONO)
                        .size(10),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::ToggleWorkRepoFilter(Some(repo))),
            );
        }

        let header_subtitle = if total_matching > visible_rows.len() {
            format!(
                "SHOWING {} OF {total_matching} MATCHING ({} TOTAL)",
                visible_rows.len(),
                counts.total
            )
        } else {
            format!("{total_matching} MATCHING · PRIORITY · STATE · ACTIONS")
        };

        let mut rows = column![
            panel_header(p, "QUEUED WORK ITEMS", header_subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![action_row, repo_chips].spacing(8))
                .padding([9, 16])
                .width(Length::Fill),
        ];

        if let Some(fairness) = &self.snapshot.fairness {
            let strip = summarize_fairness_strip(fairness);
            let mut fair_row = row![
                text("FAIR-SHARE")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
                signal_badge(p, SignalTone::Info, strip.total_label),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            if strip.tenant_pills.is_empty() {
                fair_row = fair_row.push(
                    text("No active tenant allocations")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                );
            } else {
                for pill in strip.tenant_pills.into_iter().take(6) {
                    let label = match pill.gpu_label {
                        Some(gpu) => format!(
                            "{} {} · {}% · {gpu} · Q{}",
                            pill.tenant, pill.slots_label, pill.share_pct, pill.queued
                        ),
                        None => format!(
                            "{} {} · {}% · Q{}",
                            pill.tenant, pill.slots_label, pill.share_pct, pill.queued
                        ),
                    };
                    fair_row = fair_row.push(signal_badge(p, pill.tone, label));
                }
            }

            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(fair_row)
                        .padding([7, 16])
                        .width(Length::Fill)
                        .style(theme::table_head_style(p)),
                );
        }

        if self.work_show_admit_form {
            let form = &self.work_admit_form;
            let admit_form_panel = container(
                column![
                    row![
                        text("ADMIT OPERATOR WORK ITEM")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text("POST /v1/work/admit")
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text_input("owner/repo", &form.repository)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitRepoChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(2)),
                        text_input("Work title", &form.title)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitTitleChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(3)),
                        text_input("Priority (1..255)", &form.priority)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitPriorityChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::Fixed(84.0)),
                        text_input("Budget (1..10)", &form.budget_attempts)
                            .style(theme::input_style(p))
                            .on_input(Message::WorkAdmitBudgetChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::Fixed(80.0)),
                        button(
                            text(if form.interactive { "FLEET" } else { "LATTICE" })
                                .font(FONT_MONO_BOLD)
                                .size(10),
                        )
                        .style(theme::action_button_style(p, form.interactive))
                        .padding([6, 10])
                        .on_press(Message::ToggleWorkAdmitInteractive),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        text_input(
                            "Requested outcome / prompt for agent…",
                            &form.requested_outcome
                        )
                        .style(theme::input_style(p))
                        .on_input(Message::WorkAdmitOutcomeChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(3)),
                        text_input(
                            "Permitted paths (comma-separated, optional)",
                            &form.permitted_paths
                        )
                        .style(theme::input_style(p))
                        .on_input(Message::WorkAdmitPathsChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(2)),
                        button(text("ADMIT").font(FONT_MONO_BOLD).size(11))
                            .style(theme::primary_button_style(p))
                            .padding([6, 14])
                            .on_press_maybe(
                                perms.can_mutate_work.then_some(Message::SubmitWorkAdmit),
                            ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(8),
            )
            .padding([10, 16])
            .width(Length::Fill)
            .style(theme::table_head_style(p));
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(admit_form_panel);
        }

        rows = rows
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
            .push(
                container(
                    row![
                        text("PRIO")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(48.0)),
                        text("STATE")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(58.0)),
                        text("REPOSITORY")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::FillPortion(2)),
                        text("TITLE & DISPATCH")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::FillPortion(4)),
                        text("ACTIONS")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(276.0)),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([6, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            )
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

        for (idx, w) in visible_rows.iter().enumerate() {
            if idx > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            let item_key = work_meta_key(&w.repository, &w.title);
            let meta = self.snapshot.work_meta.get(&item_key);
            let work_id = meta
                .map(|m| {
                    if m.work_id.is_empty() {
                        m.identity.clone()
                    } else {
                        m.work_id.clone()
                    }
                })
                .unwrap_or_default();
            let has_id = !work_id.is_empty();
            let is_inspected = self.work_inspected_key.as_deref() == Some(item_key.as_str());

            let (status, tone) = classify_work_badge(w, meta);
            let mut title_col = column![
                text(abbreviate_id(&w.title, 120))
                    .font(FONT_SANS_SEMI)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
            .spacing(2)
            .width(Length::FillPortion(4));
            if let Some(secondary) = format_work_secondary_meta(w, meta) {
                title_col = title_col.push(
                    text(secondary)
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                );
            }

            let mut quick_actions = row![
                button(
                    text(if is_inspected { "CLOSE" } else { "INSPECT" })
                        .font(FONT_MONO_BOLD)
                        .size(10),
                )
                .style(theme::action_button_style(p, is_inspected))
                .padding([4, 8])
                .on_press(Message::ToggleInspectWork(item_key.clone())),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .width(Length::Fixed(276.0));

            if has_id {
                if status == "LAT" {
                    quick_actions = quick_actions.push(
                        button(text("→ FLEET").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 8])
                            .on_press_maybe(perms.can_mutate_work.then(|| {
                                Message::RequestMutation(PendingMutation::PromoteWorkFleet {
                                    work_id: work_id.clone(),
                                    title: w.title.clone(),
                                    interactive: true,
                                })
                            })),
                    );
                } else if status == "EXH" {
                    quick_actions = quick_actions.push(
                        button(text("+2 RETRY").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 8])
                            .on_press_maybe(perms.can_mutate_work.then(|| {
                                Message::RequestMutation(PendingMutation::ResetWorkBudget {
                                    work_id: work_id.clone(),
                                    title: w.title.clone(),
                                    add_attempts: 2,
                                })
                            })),
                    );
                }
                if w.priority < 90 {
                    quick_actions = quick_actions.push(
                        button(text("BOOST").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 8])
                            .on_press_maybe(perms.can_mutate_work.then(|| {
                                Message::RequestMutation(PendingMutation::ReprioritizeWork {
                                    work_id: work_id.clone(),
                                    title: w.title.clone(),
                                    priority: 90,
                                    expected_rv,
                                })
                            })),
                    );
                }
                quick_actions = quick_actions.push(
                    button(text("CANCEL").font(FONT_MONO_BOLD).size(10))
                        .style(theme::danger_button_style(p))
                        .padding([4, 8])
                        .on_press_maybe(perms.can_mutate_work.then(|| {
                            Message::RequestMutation(PendingMutation::CancelWork {
                                work_id: work_id.clone(),
                                title: w.title.clone(),
                                reason: DEFAULT_WORK_CANCEL_REASON.to_owned(),
                            })
                        })),
                );
            }

            let item_row = row![
                text(format!("P{:<3}", w.priority))
                    .font(FONT_MONO_BOLD)
                    .size(12)
                    .color(p.foreground)
                    .width(Length::Fixed(48.0)),
                container(signal_badge(p, tone, status.to_owned())).width(Length::Fixed(58.0)),
                text(abbreviate_id(&w.repository, 48))
                    .font(FONT_MONO)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::FillPortion(2)),
                title_col,
                quick_actions,
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            rows = rows.push(container(item_row).padding([9, 16]).width(Length::Fill));

            if is_inspected {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
                rows = rows.push(self.view_work_inspector_drawer(p, w, meta, &work_id));
            }
        }

        if visible_rows.is_empty() {
            rows = rows.push(
                container(
                    text("No matching queued work.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        if total_matching > WORK_PAGE_SIZE {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        row![
                            text(format!(
                                "Showing {} of {} matching items",
                                visible_rows.len(),
                                total_matching
                            ))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                            horizontal_space(),
                            button(
                                text(if self.work_show_all {
                                    format!("SHOW TOP {WORK_PAGE_SIZE}")
                                } else {
                                    format!("SHOW ALL ({total_matching})")
                                })
                                .font(FONT_MONO_BOLD)
                                .size(10),
                            )
                            .style(theme::secondary_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::ToggleWorkShowAll),
                        ]
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    )
                    .padding([8, 16])
                    .width(Length::Fill)
                    .style(theme::table_head_style(p)),
                );
        }

        let work_panel = container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        column![
            self.view_merge_train_panel(p),
            self.view_pr_approvals_panel(p),
            work_panel,
        ]
        .spacing(12)
        .into()
    }

    fn view_work_inspector_drawer<'a>(
        &self,
        p: KilnPalette,
        w: &'a crate::core::WorkRow,
        meta: Option<&'a crate::core::WorkItemMeta>,
        work_id: &str,
    ) -> Element<'a, Message> {
        let rev_label = meta
            .and_then(|m| m.revision)
            .map_or_else(|| "n/a".to_owned(), |r| r.to_string());
        let attempts_label = match meta {
            Some(m) => match m.budget_attempts {
                Some(budget) => format!("{}/{budget}", m.attempt_count),
                None => format!("{}", m.attempt_count),
            },
            None => "0".to_owned(),
        };
        let target_label = meta
            .map(|m| m.dispatch_target.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(if w.blocked {
                "blocked"
            } else if w.interactive {
                "fleet"
            } else {
                "lattice"
            });
        let deferral_label = meta
            .and_then(|m| m.deferral_reason.as_deref())
            .unwrap_or("none");
        let paths_label = meta
            .map(|m| &m.permitted_paths)
            .filter(|paths| !paths.is_empty())
            .map_or_else(
                || "unrestricted / none".to_owned(),
                |paths| paths.join(", "),
            );
        let sources_label = meta
            .map(|m| &m.sources)
            .filter(|srcs| !srcs.is_empty())
            .map_or_else(|| "n/a".to_owned(), |srcs| srcs.join("  ·  "));
        let outcome_label = meta
            .and_then(|m| m.requested_outcome.as_deref())
            .unwrap_or("(no requested_outcome in /v1/work summary)");

        let mut drawer = column![
            row![
                text(format!(
                    "WORK ID: {}",
                    if work_id.is_empty() {
                        "(unavailable)"
                    } else {
                        work_id
                    }
                ))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground),
                horizontal_space(),
                text(format!(
                    "REV: {rev_label}  ·  ATTEMPTS: {attempts_label}  ·  TARGET: {target_label}"
                ))
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            ]
            .align_y(Alignment::Center),
            text(format!("DEFERRAL: {deferral_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
            text(format!("PERMITTED PATHS: {paths_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
            text(format!("SOURCES: {sources_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
            text(format!("OUTCOME: {outcome_label}"))
                .font(FONT_SANS)
                .size(12)
                .color(p.foreground)
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(4);

        if !work_id.is_empty() {
            let perms = self.caller_permissions();
            let expected_rv = self.current_expected_rv();
            let p_minus_10 = w.priority.saturating_sub(10).max(1);
            let p_plus_10 = w.priority.saturating_add(10).min(MAX_WORK_PRIORITY);
            let next_interactive = !w.interactive;
            let controls = row![
                button(text("P-10").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: p_minus_10,
                            expected_rv,
                        })
                    })),
                button(text("P+10").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: p_plus_10,
                            expected_rv,
                        })
                    })),
                button(text("BOOST P90").font(FONT_MONO_BOLD).size(10))
                    .style(theme::primary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: 90,
                            expected_rv,
                        })
                    })),
                button(text("+2 RETRY").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ResetWorkBudget {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            add_attempts: 2,
                        })
                    })),
                button(
                    text(if next_interactive {
                        "→ FLEET"
                    } else {
                        "→ LATTICE"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 9])
                .on_press_maybe(perms.can_mutate_work.then(|| {
                    Message::RequestMutation(PendingMutation::PromoteWorkFleet {
                        work_id: work_id.to_owned(),
                        title: w.title.clone(),
                        interactive: next_interactive,
                    })
                })),
                horizontal_space(),
                button(text("CANCEL WORK").font(FONT_MONO_BOLD).size(10))
                    .style(theme::danger_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::CancelWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            reason: DEFAULT_WORK_CANCEL_REASON.to_owned(),
                        })
                    })),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            drawer = drawer.push(Space::with_height(4)).push(controls);
        }

        container(drawer)
            .padding([10, 22])
            .width(Length::Fill)
            .style(theme::table_head_style(p))
            .into()
    }

    fn view_pr_approvals_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        if self.snapshot.approvals.is_empty() {
            return container(panel_header(
                p,
                "PR CONTRIBUTOR APPROVALS QUEUE",
                "0 PENDING · CANDIDATE-BOUND",
            ))
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into();
        }

        let mut rows = column![
            panel_header(
                p,
                "PR CONTRIBUTOR APPROVALS QUEUE",
                "CANDIDATE-BOUND · APPROVE / REJECT",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for appr in &self.snapshot.approvals {
            if !matches_filter(&self.filter, &appr.approval_id)
                && !matches_filter(&self.filter, &appr.repository)
                && !matches_filter(&self.filter, &appr.candidate_id)
                && !matches_filter(&self.filter, &appr.revision)
                && !matches_filter(&self.filter, &appr.author)
                && !matches_filter(&self.filter, &appr.status)
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let is_pending = appr.status.eq_ignore_ascii_case("pending");
            let status_tone = if is_pending {
                SignalTone::Warning
            } else if appr.status.eq_ignore_ascii_case("approved") {
                SignalTone::Success
            } else if appr.status.eq_ignore_ascii_case("rejected") {
                SignalTone::Danger
            } else {
                SignalTone::Queued
            };

            let rev_short: String = appr.revision.chars().take(12).collect();
            let cand_short = abbreviate_id(&appr.candidate_id, 14);
            let mut detail = format!(
                "author: {}  ·  candidate: {}  ·  rev: {}",
                if appr.author.is_empty() {
                    "unknown"
                } else {
                    appr.author.as_str()
                },
                cand_short,
                if rev_short.is_empty() {
                    "n/a"
                } else {
                    rev_short.as_str()
                },
            );
            if let Some(decided_by) = &appr.decided_by {
                detail.push_str(&format!("  ·  by: {decided_by}"));
            }
            if let Some(reason) = &appr.reason {
                detail.push_str(&format!("  ·  {reason}"));
            }

            let mut appr_row = row![
                column![
                    row![
                        text(format!("{}#{}", appr.repository, appr.pull_request_number))
                            .font(FONT_MONO_BOLD)
                            .size(13)
                            .color(p.foreground),
                        signal_badge(p, status_tone, appr.status.to_uppercase()),
                        text(abbreviate_id(&appr.approval_id, 14))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(detail)
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if is_pending {
                appr_row = appr_row
                    .push(
                        button(text("APPROVE").font(FONT_MONO_BOLD).size(11))
                            .style(theme::primary_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::RequestMutation(
                                PendingMutation::DecidePrApproval {
                                    approval_id: appr.approval_id.clone(),
                                    expected_candidate_id: appr.candidate_id.clone(),
                                    approve: true,
                                    reason: Some("approved via kiln-cockpit-gui".to_owned()),
                                },
                            )),
                    )
                    .push(
                        button(text("REJECT").font(FONT_MONO_BOLD).size(11))
                            .style(theme::danger_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::RequestMutation(
                                PendingMutation::DecidePrApproval {
                                    approval_id: appr.approval_id.clone(),
                                    expected_candidate_id: appr.candidate_id.clone(),
                                    approve: false,
                                    reason: Some("rejected via kiln-cockpit-gui".to_owned()),
                                },
                            )),
                    );
            }

            rows = rows.push(container(appr_row).padding([10, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching PR contributor approvals.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }
}
