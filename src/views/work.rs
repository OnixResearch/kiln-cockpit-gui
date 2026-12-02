//! Work queue, PR approvals, and work inspector view.

use iced::widget::{
    Space, button, column, container, horizontal_rule, horizontal_space, row, text, text_input,
};
use iced::{Alignment, Element, Length};

use crate::core::{
    CockpitTab, DEFAULT_WORK_CANCEL_REASON, MAX_TOP_WORK_REPOS, MAX_WORK_PRIORITY, PendingMutation,
    WORK_PAGE_SIZE, WorkQueueSummary, WorkStatusFilter, abbreviate_id, classify_work_badge,
    extract_cairn_change_id_from_work, filter_and_sort_work_scoped, format_work_secondary_meta,
    matches_filter, merge_train_in_flight_count, slurm_mutation_allowed, summarize_fairness_strip,
    summarize_work_queue, summarize_work_repos, work_matches_mine, work_meta_key,
};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::views::{
    FONT_MONO, FONT_MONO_BOLD, FONT_SANS, FONT_SANS_SEMI, panel_header, signal_badge, wrap_row,
};
use crate::{CockpitApp, Message};

impl CockpitApp {
    fn view_merge_train_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let summary_row = if let Some(mt) = &self.snapshot.merge_train {
            let sha_label = mt
                .target_base_sha
                .as_deref()
                .map_or_else(|| "pending".to_owned(), |s| abbreviate_id(s, 8));
            let in_flight = merge_train_in_flight_count(mt);
            let queued = mt.queue.len();
            let (status_label, status_tone) = if mt.paused {
                ("PAUSED", SignalTone::Warning)
            } else if mt.bisect.is_some() || mt.bisect_phase.is_some() || mt.active_batch_is_bisect
            {
                ("BISECT", SignalTone::Warning)
            } else {
                ("ACTIVE", SignalTone::Success)
            };

            row![
                text(format!(
                    "MERGE TRAIN: {} @ {sha_label}  ·  {in_flight}+{queued}",
                    mt.target_branch
                ))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(text::Wrapping::WordOrGlyph)
                .width(Length::Fill),
                signal_badge(p, status_tone, status_label.to_owned()),
                button(
                    text("OPEN MERGE QUEUE ->")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 11])
                .on_press(Message::SelectTab(CockpitTab::MergeQueue)),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill)
        } else {
            row![
                text("MERGE TRAIN: unavailable (older server or endpoint 404)")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                button(
                    text("OPEN MERGE QUEUE ->")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 11])
                .on_press(Message::SelectTab(CockpitTab::MergeQueue)),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill)
        };

        container(summary_row)
            .padding([8, 14])
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    pub(crate) fn view_work(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let expected_rv = self.current_expected_rv();
        let mine_whoami = self
            .work_mine_only
            .then_some(self.snapshot.whoami.as_ref())
            .flatten();
        let (counts, top_repos, scope_total_work) = if let Some(whoami) = mine_whoami {
            let scoped_work: Vec<_> = self
                .snapshot
                .work
                .iter()
                .filter(|w| {
                    let item_meta = self
                        .snapshot
                        .work_meta
                        .get(&work_meta_key(&w.repository, &w.title));
                    work_matches_mine(w, item_meta, Some(whoami))
                })
                .cloned()
                .collect();
            let scoped_summary = WorkQueueSummary::default();
            let c = summarize_work_queue(&scoped_work, &self.snapshot.work_meta, &scoped_summary);
            let r = summarize_work_repos(&scoped_work);
            (c, r, scoped_work.len())
        } else {
            (
                summarize_work_queue(
                    &self.snapshot.work,
                    &self.snapshot.work_meta,
                    &self.snapshot.work_summary,
                ),
                summarize_work_repos(&self.snapshot.work),
                self.snapshot.work.len(),
            )
        };
        let filtered_all = filter_and_sort_work_scoped(
            &self.snapshot.work,
            &self.snapshot.work_meta,
            self.work_status_filter,
            self.work_repo_filter.as_deref(),
            &self.filter,
            self.work_sort_mode,
            mine_whoami,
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
        let mut status_items: Vec<Element<'_, Message>> =
            Vec::with_capacity(status_pills.len() + 1);
        for (filter_kind, label) in status_pills {
            let active = self.work_status_filter == filter_kind;
            status_items.push(
                button(
                    text(label)
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([5, 9])
                .on_press(Message::SetWorkStatusFilter(filter_kind))
                .into(),
            );
        }
        if counts.truncated {
            status_items.push(signal_badge(p, SignalTone::Warning, "TRUNCATED".to_owned()));
        }

        let mut right_action_items: Vec<Element<'_, Message>> = Vec::new();
        if self.modules.is_enabled(CockpitTab::Cairn) {
            right_action_items.push(
                button(
                    text("MANAGE PROJECTS")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press(Message::SelectTab(CockpitTab::Cairn))
                .into(),
            );
        }
        right_action_items.push(
            button(
                text(self.work_sort_mode.label())
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(Message::CycleWorkSortMode)
            .into(),
        );
        right_action_items.push(
            button(
                text(if self.work_show_admit_form {
                    "CLOSE ADMIT"
                } else {
                    "+ ADMIT WORK"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, !self.work_show_admit_form))
            .padding([5, 11])
            .on_press_maybe(
                perms
                    .can_mutate_work
                    .then_some(Message::ToggleWorkAdmitForm),
            )
            .into(),
        );

        let action_row = column![
            wrap_row(status_items).spacing(6.0).line_spacing(6.0),
            wrap_row(right_action_items).spacing(6.0).line_spacing(6.0),
        ]
        .spacing(6)
        .width(Length::Fill);

        // Action Bar row 2: Repo quick-filter chips (ALL REPOS + top 6).
        let mut repo_items: Vec<Element<'_, Message>> = vec![
            button(
                text(format!("ALL REPOS ({scope_total_work})"))
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(
                p,
                self.work_repo_filter.is_none(),
            ))
            .padding([4, 8])
            .on_press(Message::ToggleWorkRepoFilter(None))
            .into(),
        ];
        for (repo, count) in top_repos.into_iter().take(MAX_TOP_WORK_REPOS) {
            let active = self.work_repo_filter.as_deref() == Some(repo.as_str());
            let short_repo = repo.rsplit('/').next().unwrap_or(&repo);
            repo_items.push(
                button(
                    text(format!("{short_repo} ({count})"))
                        .font(FONT_MONO)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::ToggleWorkRepoFilter(Some(repo)))
                .into(),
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
            container(column![action_row, wrap_row(repo_items)].spacing(8))
                .padding([9, 16])
                .width(Length::Fill),
        ];

        if let Some(fairness) = &self.snapshot.fairness {
            let strip = summarize_fairness_strip(fairness);
            let mut fair_items: Vec<Element<'_, Message>> = vec![
                text("FAIR-SHARE")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
                signal_badge(p, SignalTone::Info, strip.total_label),
            ];
            if strip.tenant_pills.is_empty() {
                fair_items.push(
                    text("No active tenant allocations")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                );
            } else {
                for pill in strip.tenant_pills {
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
                    fair_items.push(signal_badge(p, pill.tone, label));
                }
            }
            let fair_body: Element<'_, Message> =
                wrap_row(fair_items).spacing(6.0).line_spacing(6.0).into();

            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(fair_body)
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
                        column![
                            text("REPOSITORY")
                                .font(FONT_MONO)
                                .size(9)
                                .color(p.muted_foreground),
                            text_input("owner/repo", &form.repository)
                                .style(theme::input_style(p))
                                .on_input(Message::WorkAdmitRepoChanged)
                                .padding([6, 9])
                                .size(12)
                                .width(Length::Fill),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(2)),
                        column![
                            text("WORK TITLE")
                                .font(FONT_MONO)
                                .size(9)
                                .color(p.muted_foreground),
                            text_input("Work title", &form.title)
                                .style(theme::input_style(p))
                                .on_input(Message::WorkAdmitTitleChanged)
                                .padding([6, 9])
                                .size(12)
                                .width(Length::Fill),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(3)),
                        column![
                            text("PRIO")
                                .font(FONT_MONO)
                                .size(9)
                                .color(p.muted_foreground),
                            text_input("1..255", &form.priority)
                                .style(theme::input_style(p))
                                .on_input(Message::WorkAdmitPriorityChanged)
                                .padding([6, 9])
                                .size(12)
                                .width(Length::Fixed(64.0)),
                        ]
                        .spacing(3),
                        column![
                            text("BUDGET")
                                .font(FONT_MONO)
                                .size(9)
                                .color(p.muted_foreground),
                            text_input("1..10", &form.budget_attempts)
                                .style(theme::input_style(p))
                                .on_input(Message::WorkAdmitBudgetChanged)
                                .padding([6, 9])
                                .size(12)
                                .width(Length::Fixed(60.0)),
                        ]
                        .spacing(3),
                        column![
                            text("MODE")
                                .font(FONT_MONO)
                                .size(9)
                                .color(p.muted_foreground),
                            button(
                                text(if form.interactive { "FLEET" } else { "LATTICE" })
                                    .font(FONT_MONO_BOLD)
                                    .size(10)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::action_button_style(p, form.interactive))
                            .padding([7, 10])
                            .on_press(Message::ToggleWorkAdmitInteractive),
                        ]
                        .spacing(3),
                    ]
                    .spacing(8)
                    .align_y(Alignment::End),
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
                        button(
                            text("ADMIT")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::primary_button_style(p))
                        .padding([6, 14])
                        .on_press_maybe(perms.can_mutate_work.then_some(Message::SubmitWorkAdmit),),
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
                            .width(Length::Fixed(40.0)),
                        text("STATE")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(48.0)),
                        text("WORK ITEM & REPOSITORY")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fill),
                        text("ACTIONS")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .color(p.muted_foreground)
                            .width(Length::Fixed(186.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([6, 12])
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
            let repo_short = abbreviate_id(&w.repository, 48);
            let mut title_col = column![
                text(abbreviate_id(&w.title, 120))
                    .font(FONT_SANS_SEMI)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
            .spacing(2)
            .width(Length::Fill);
            let secondary_opt = format_work_secondary_meta(w, meta);
            let has_active_deferral = !w.blocked
                && w.interactive
                && meta.and_then(|m| m.deferral_reason.as_deref()).is_some();
            let subline = match secondary_opt {
                Some(sec) => format!("{repo_short}  ·  {sec}"),
                None => repo_short,
            };
            let secondary_color = if has_active_deferral {
                p.warning
            } else {
                p.muted_foreground
            };
            title_col = title_col.push(
                text(subline)
                    .font(FONT_MONO)
                    .size(10)
                    .color(secondary_color)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            );

            let mut quick_actions: Vec<Element<'_, Message>> = vec![
                button(
                    text(if is_inspected { "CLOSE" } else { "INSPECT" })
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, is_inspected))
                .padding([4, 7])
                .on_press(Message::ToggleInspectWork(item_key.clone()))
                .into(),
            ];

            if has_id {
                if status == "LAT" {
                    quick_actions.push(
                        button(
                            text("-> FLEET")
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([4, 7])
                        .on_press_maybe(perms.can_mutate_work.then(|| {
                            Message::RequestMutation(PendingMutation::PromoteWorkFleet {
                                work_id: work_id.clone(),
                                title: w.title.clone(),
                                interactive: true,
                            })
                        }))
                        .into(),
                    );
                } else if status == "EXH" {
                    quick_actions.push(
                        button(
                            text("+2 RETRY")
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([4, 7])
                        .on_press_maybe(perms.can_mutate_work.then(|| {
                            Message::RequestMutation(PendingMutation::ResetWorkBudget {
                                work_id: work_id.clone(),
                                title: w.title.clone(),
                                add_attempts: 2,
                            })
                        }))
                        .into(),
                    );
                }
                if w.priority < 90 {
                    quick_actions.push(
                        button(
                            text("BOOST")
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([4, 7])
                        .on_press_maybe(perms.can_mutate_work.then(|| {
                            Message::RequestMutation(PendingMutation::ReprioritizeWork {
                                work_id: work_id.clone(),
                                title: w.title.clone(),
                                priority: 90,
                                expected_rv,
                            })
                        }))
                        .into(),
                    );
                }
                quick_actions.push(
                    button(
                        text("CANCEL")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(p))
                    .padding([4, 7])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::CancelWork {
                            work_id: work_id.clone(),
                            title: w.title.clone(),
                            reason: DEFAULT_WORK_CANCEL_REASON.to_owned(),
                        })
                    }))
                    .into(),
                );
            }

            let item_row = row![
                text(format!("P{:<3}", w.priority))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::None)
                    .width(Length::Fixed(40.0)),
                container(signal_badge(p, tone, status.to_owned())).width(Length::Fixed(48.0)),
                title_col,
                container(wrap_row(quick_actions).spacing(4.0).line_spacing(4.0))
                    .width(Length::Fixed(186.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            rows = rows.push(container(item_row).padding([9, 12]).width(Length::Fill));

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

        let work_id_display = if work_id.is_empty() {
            "(unavailable)".to_owned()
        } else {
            abbreviate_id(work_id, 24)
        };
        let cairn_change_id = extract_cairn_change_id_from_work(w, meta);

        let mut drawer = column![
            wrap_row(vec![
                text(format!("WORK ID: {work_id_display}"))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
                text(format!(
                    "REV: {rev_label}  ·  ATTEMPTS: {attempts_label}  ·  TARGET: {target_label}"
                ))
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
            ])
            .spacing(12.0)
            .line_spacing(4.0),
            text(format!("DEFERRAL: {deferral_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(if deferral_label == "none" {
                    p.muted_foreground
                } else {
                    p.warning
                })
                .wrapping(text::Wrapping::WordOrGlyph),
            text(format!("PERMITTED PATHS: {paths_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::WordOrGlyph),
            text(format!("SOURCES: {sources_label}"))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::WordOrGlyph),
            text(format!("OUTCOME: {outcome_label}"))
                .font(FONT_SANS)
                .size(12)
                .color(p.foreground)
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(4);

        if cairn_change_id.is_some() && deferral_label.contains("base commit") {
            drawer = drawer.push(
                text("TIP: Cairn work without a git base commit can be dispatched directly via LAUNCH ON SLURM or OPEN IN CAIRN.")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.info)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }

        if !work_id.is_empty() || cairn_change_id.is_some() {
            let perms = self.caller_permissions();
            let expected_rv = self.current_expected_rv();
            let p_minus_10 = w.priority.saturating_sub(10).max(1);
            let p_plus_10 = w.priority.saturating_add(10).min(MAX_WORK_PRIORITY);
            let next_interactive = !w.interactive;
            let mut left_controls: Vec<Element<'_, Message>> = Vec::new();
            if let Some(cid) = &cairn_change_id {
                left_controls.push(
                    button(
                        text("LAUNCH ON SLURM")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::primary_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(slurm_mutation_allowed(perms).then(|| {
                        Message::RunSlurmCairnDagForChange {
                            repository: w.repository.clone(),
                            change_id: cid.clone(),
                            dry_run: false,
                        }
                    }))
                    .into(),
                );
                if self.modules.is_enabled(CockpitTab::Cairn) {
                    left_controls.push(
                        button(
                            text("OPEN IN CAIRN")
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([5, 9])
                        .on_press(Message::OpenWorkInCairn(w.repository.clone(), cid.clone()))
                        .into(),
                    );
                }
            }
            if !work_id.is_empty() {
                left_controls.extend([
                    button(
                        text("P-10")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: p_minus_10,
                            expected_rv,
                        })
                    }))
                    .into(),
                    button(
                        text("P+10")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: p_plus_10,
                            expected_rv,
                        })
                    }))
                    .into(),
                    button(
                        text("BOOST P90")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::primary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ReprioritizeWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            priority: 90,
                            expected_rv,
                        })
                    }))
                    .into(),
                    button(
                        text("+2 RETRY")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::ResetWorkBudget {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            add_attempts: 2,
                        })
                    }))
                    .into(),
                    button(
                        text(if next_interactive {
                            "-> FLEET"
                        } else {
                            "-> LATTICE"
                        })
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::PromoteWorkFleet {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            interactive: next_interactive,
                        })
                    }))
                    .into(),
                ]);
            }

            let mut controls = row![wrap_row(left_controls)]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill);
            if !work_id.is_empty() {
                controls = controls.push(
                    button(
                        text("CANCEL WORK")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(perms.can_mutate_work.then(|| {
                        Message::RequestMutation(PendingMutation::CancelWork {
                            work_id: work_id.to_owned(),
                            title: w.title.clone(),
                            reason: DEFAULT_WORK_CANCEL_REASON.to_owned(),
                        })
                    })),
                );
            }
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
                    wrap_row(vec![
                        text(format!("{}#{}", appr.repository, appr.pull_request_number))
                            .font(FONT_MONO_BOLD)
                            .size(13)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::None)
                            .into(),
                        signal_badge(p, status_tone, appr.status.to_uppercase()),
                        text(abbreviate_id(&appr.approval_id, 14))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None)
                            .into(),
                    ])
                    .spacing(8.0),
                    text(detail)
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if is_pending {
                appr_row = appr_row
                    .push(
                        button(
                            text("APPROVE")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(text::Wrapping::None),
                        )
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
                        button(
                            text("REJECT")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(text::Wrapping::None),
                        )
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
