//! Cairn lifecycle changes, dynamic project enrollment, and artifact inspector view.

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, scrollable, text,
    text_editor, text_input,
};
use iced::{Alignment, Element, Length};

use crate::core::{
    ApiTokenAction, CAIRN_PAGE_SIZE, CairnArtifactTab, CairnDagLaunchability, CairnDependInput,
    CairnPromoteInput, CairnStageFilter, DEFAULT_CAIRN_ARCHIVE_REASON,
    DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS, DEFAULT_CAIRN_PROMOTE_PRIORITY,
    MAX_SLURM_DAG_ROOT_CHIPS, MAX_TOP_CAIRN_REPOS, PROJECTS_PREVIEW_LIMIT, PendingMutation,
    SLURM_CAIRN_DAG_AGENTS, SLURM_CAIRN_DAG_PARTITIONS, abbreviate_id, cairn_active_graph,
    cairn_change_tasks_complete, cairn_structural_gates_pass, classify_cairn_stage_tone,
    evaluate_cairn_dag_launchability, filter_cairn_changes, format_viewing_indicator,
    project_has_checkout, project_is_dispatchable, project_matches_filter, prove_cairn_archive,
    prove_cairn_depend, prove_cairn_promote, prove_project_remove,
    slurm_cairn_dag_candidate_changes, slurm_cairn_dag_candidate_repos,
    slurm_cairn_dag_planned_count, summarize_cairn_repos, summarize_cairn_stages,
    viewers_for_cairn_change,
};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::views::{FONT_MONO, FONT_MONO_BOLD, FONT_SANS, panel_header, signal_badge, wrap_row};
use crate::{CockpitApp, Message};

impl CockpitApp {
    pub(crate) fn view_cairn(&self, p: KilnPalette) -> Element<'_, Message> {
        column![
            self.view_cairn_lifecycle_panel(p),
            self.view_cairn_projects_panel(p),
        ]
        .spacing(12)
        .into()
    }

    fn view_cairn_projects_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let auth = self.caller_auth_context();
        let can_manage_projects =
            auth.is_connected() && auth.permits_action(ApiTokenAction::ProjectManage);
        let expected_rv = self.current_expected_rv();
        let total_projects = self.snapshot.projects.len();
        let dispatchable_count = self
            .snapshot
            .projects
            .iter()
            .filter(|proj| proj.mode.eq_ignore_ascii_case("dispatchable"))
            .count();
        let observed_count = total_projects.saturating_sub(dispatchable_count);
        let filtered_projects: Vec<_> = self
            .snapshot
            .projects
            .iter()
            .filter(|proj| project_matches_filter(proj, &self.filter))
            .collect();

        let total_matching_projects = filtered_projects.len();
        let visible_projects: Vec<_> = if self.projects_show_all {
            filtered_projects
        } else {
            filtered_projects
                .into_iter()
                .take(PROJECTS_PREVIEW_LIMIT)
                .collect()
        };

        let subtitle = format!(
            "{total_projects} ENROLLED · {dispatchable_count} DISPATCHABLE · {observed_count} OBSERVED"
        );
        let mut rows = column![
            panel_header(p, "DYNAMIC PROJECTS", subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(
                row![
                    text(format!(
                        "SHOWING {} OF {total_matching_projects} MATCHING ({total_projects} TOTAL)",
                        visible_projects.len()
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                    button(
                        text(if self.project_show_enroll_form {
                            "CLOSE ENROLL"
                        } else {
                            "+ ENROLL PROJECT"
                        })
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                    )
                    .style(theme::action_button_style(
                        p,
                        !self.project_show_enroll_form
                    ))
                    .padding([5, 11])
                    .on_press_maybe(
                        (self.project_show_enroll_form || can_manage_projects)
                            .then_some(Message::ToggleProjectEnrollForm),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .padding([9, 16])
            .width(Length::Fill),
        ];

        if self.project_show_enroll_form {
            let form = &self.project_enroll_form;
            let enroll_form = container(
                column![
                    row![
                        text("ENROLL DYNAMIC PROJECT")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text("POST /v1/projects/enroll")
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text_input("Repository owner/repo", &form.repository)
                            .style(theme::input_style(p))
                            .on_input(Message::ProjectEnrollRepoChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(2)),
                        text_input("Project slug", &form.project)
                            .style(theme::input_style(p))
                            .on_input(Message::ProjectEnrollSlugChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(1)),
                        text_input("Checkout path (optional /abs/path)", &form.checkout)
                            .style(theme::input_style(p))
                            .on_input(Message::ProjectEnrollCheckoutChanged)
                            .padding([6, 9])
                            .size(12)
                            .width(Length::FillPortion(3)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                    row![
                        button(
                            text(if form.dispatchable {
                                "DISPATCHABLE"
                            } else {
                                "OBSERVED"
                            })
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                        )
                        .style(theme::action_button_style(p, form.dispatchable))
                        .padding([6, 10])
                        .on_press(Message::ToggleProjectEnrollMode),
                        horizontal_space(),
                        button(
                            text("ENROLL")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::primary_button_style(p))
                        .padding([6, 14])
                        .on_press_maybe(
                            self.prove_project_enroll_form()
                                .is_ok()
                                .then_some(Message::SubmitProjectEnroll),
                        ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                ]
                .spacing(8),
            )
            .padding([10, 16])
            .width(Length::Fill)
            .style(theme::table_head_style(p));
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(enroll_form);
        }

        if visible_projects.is_empty() {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text("No matching enrolled projects.")
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground),
                    )
                    .padding(14),
                );
        } else {
            for proj in &visible_projects {
                let is_dispatchable = proj.mode.eq_ignore_ascii_case("dispatchable");
                let is_static = proj.source.eq_ignore_ascii_case("static");
                let mode_tone = if is_dispatchable {
                    SignalTone::Success
                } else {
                    SignalTone::Info
                };
                let mode_label = if is_dispatchable {
                    "DISPATCHABLE"
                } else {
                    "OBSERVED"
                };
                let source_label = if is_static { "STATIC" } else { "DYNAMIC" };
                let checkout_label = proj
                    .checkout
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("(no local checkout)");

                let mut header_items: Vec<Element<'_, Message>> = vec![
                    text(abbreviate_id(&proj.repository, 48))
                        .font(FONT_MONO_BOLD)
                        .size(12)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    text(format!("({})", proj.project))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    signal_badge(p, mode_tone, mode_label.to_owned()),
                    signal_badge(p, SignalTone::Queued, source_label.to_owned()),
                ];
                if proj.cairn_detected {
                    header_items.push(signal_badge(p, SignalTone::Success, "CAIRN OK".to_owned()));
                }
                if !proj.enabled {
                    header_items.push(signal_badge(p, SignalTone::Warning, "DISABLED".to_owned()));
                }

                let mut proj_row = row![
                    column![
                        wrap_row(header_items).spacing(6.0).line_spacing(4.0),
                        text(abbreviate_id(checkout_label, 84))
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                if !is_static {
                    let remove_action =
                        prove_project_remove(&auth, &proj.repository, true, is_static)
                            .ok()
                            .map(|witness| {
                                Message::RequestMutation(PendingMutation::RemoveProject {
                                    witness,
                                    cancel_queued_work: false,
                                    expected_rv,
                                })
                            });
                    proj_row = proj_row.push(
                        button(
                            text("REMOVE")
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::danger_button_style(p))
                        .padding([4, 9])
                        .on_press_maybe(remove_action),
                    );
                }

                rows = rows
                    .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                    .push(container(proj_row).padding([9, 16]).width(Length::Fill));
            }
        }

        if total_matching_projects > PROJECTS_PREVIEW_LIMIT {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        row![
                            text(format!(
                                "Showing {} of {total_matching_projects} matching projects",
                                visible_projects.len()
                            ))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .width(Length::Fill),
                            button(
                                text(if self.projects_show_all {
                                    format!("SHOW TOP {PROJECTS_PREVIEW_LIMIT}")
                                } else {
                                    format!("SHOW ALL ({total_matching_projects})")
                                })
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                            )
                            .style(theme::secondary_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::ToggleProjectsShowAll),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    )
                    .padding([8, 16])
                    .width(Length::Fill)
                    .style(theme::table_head_style(p)),
                );
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_cairn_lifecycle_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let auth = self.caller_auth_context();
        let can_write_cairn =
            auth.is_connected() && auth.permits_action(ApiTokenAction::CairnWrite);
        let can_sync_cairns = !self.cairn_sync_inflight && self.prove_sync_all_cairns().is_ok();
        let counts = summarize_cairn_stages(&self.snapshot.cairn_changes);
        let showing_archived = self.cairn_stage_filter == CairnStageFilter::Archived;
        let scope_changes: Vec<_> = self
            .snapshot
            .cairn_changes
            .iter()
            .filter(|c| {
                let is_arch = c.archived || c.stage.eq_ignore_ascii_case("archived");
                if showing_archived { is_arch } else { !is_arch }
            })
            .cloned()
            .collect();
        let top_repos = summarize_cairn_repos(&scope_changes);
        let filtered_all = filter_cairn_changes(
            &self.snapshot.cairn_changes,
            self.cairn_stage_filter,
            self.cairn_repo_filter.as_deref(),
            &self.filter,
        );
        let total_matching = filtered_all.len();
        let display_limit = if self.cairn_show_all {
            total_matching
        } else {
            CAIRN_PAGE_SIZE
        };
        let visible_changes: Vec<_> = filtered_all.into_iter().take(display_limit).collect();

        let archived_pill_label = if self.cairn_archived_loading {
            "ARCHIVED (…)".to_owned()
        } else if self.cairn_archived_loaded || counts.archived > 0 {
            format!("ARCHIVED ({})", counts.archived)
        } else {
            "ARCHIVED (LOAD)".to_owned()
        };
        let stage_pills = [
            (
                CairnStageFilter::All,
                format!("ACTIVE ({})", counts.total_active),
            ),
            (
                CairnStageFilter::Proposal,
                format!("PROPOSAL ({})", counts.proposal),
            ),
            (
                CairnStageFilter::Design,
                format!("DESIGN ({})", counts.design),
            ),
            (CairnStageFilter::Tasks, format!("TASKS ({})", counts.tasks)),
            (CairnStageFilter::Ready, format!("READY ({})", counts.ready)),
            (CairnStageFilter::Archived, archived_pill_label),
        ];

        let mut stage_items: Vec<Element<'_, Message>> = Vec::with_capacity(stage_pills.len());
        for (stage_kind, label) in stage_pills {
            let active = self.cairn_stage_filter == stage_kind;
            stage_items.push(
                button(
                    text(label)
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([5, 9])
                .on_press(Message::SetCairnStageFilter(stage_kind))
                .into(),
            );
        }
        let right_actions: Vec<Element<'_, Message>> = vec![
            button(
                text(if self.cairn_sync_inflight {
                    "SYNCING…"
                } else {
                    "SYNC ALL CAIRNS"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(can_sync_cairns.then_some(Message::SyncAllCairns))
            .into(),
            button(
                text(if self.slurm_cairn_dag_open {
                    "CLOSE SLURM DAG"
                } else {
                    "SLURM AGENT DAG"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, self.slurm_cairn_dag_open))
            .padding([5, 10])
            .on_press(Message::ToggleSlurmCairnDagPanel)
            .into(),
            button(
                text(if self.cairn_show_create_form {
                    "CLOSE NEW CHANGE"
                } else {
                    "+ NEW CAIRN CHANGE"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, !self.cairn_show_create_form))
            .padding([5, 11])
            .on_press_maybe(
                (self.cairn_show_create_form || can_write_cairn)
                    .then_some(Message::ToggleCairnCreateForm),
            )
            .into(),
        ];

        let action_row = column![
            wrap_row(stage_items).spacing(6.0).line_spacing(6.0),
            wrap_row(right_actions).spacing(6.0).line_spacing(6.0),
        ]
        .spacing(6)
        .width(Length::Fill);

        let mut repo_items: Vec<Element<'_, Message>> = vec![
            button(
                text(format!("ALL REPOS ({})", scope_changes.len()))
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(
                p,
                self.cairn_repo_filter.is_none(),
            ))
            .padding([4, 8])
            .on_press(Message::ToggleCairnRepoFilter(None))
            .into(),
        ];
        for (repo, count) in top_repos.into_iter().take(MAX_TOP_CAIRN_REPOS) {
            let active = self.cairn_repo_filter.as_deref() == Some(repo.as_str());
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
                .on_press(Message::ToggleCairnRepoFilter(Some(repo)))
                .into(),
            );
        }

        let archived_subtitle = if self.cairn_archived_loading {
            "LOADING ARCHIVED…".to_owned()
        } else if self.cairn_archived_loaded || counts.archived > 0 {
            format!("{} ARCHIVED", counts.archived)
        } else {
            "ARCHIVED ON DEMAND".to_owned()
        };
        let subtitle = if total_matching > visible_changes.len() {
            format!(
                "SHOWING {} OF {total_matching} · {} ACTIVE · {} READY · {archived_subtitle}",
                visible_changes.len(),
                counts.total_active,
                counts.ready,
            )
        } else {
            format!(
                "{total_matching} MATCHING · {} ACTIVE · {} READY · {archived_subtitle}",
                counts.total_active, counts.ready,
            )
        };
        let mut rows = column![
            panel_header(p, "CAIRN LIFECYCLE", subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![action_row, wrap_row(repo_items)].spacing(8))
                .padding([9, 16])
                .width(Length::Fill),
        ];

        if self.slurm_cairn_dag_open {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(self.view_slurm_cairn_dag_panel(p));
        }

        if self.cairn_show_create_form {
            let form = &self.cairn_create_form;
            let mut create_col = column![
                row![
                    text("SCAFFOLD NEW CAIRN CHANGE")
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .color(p.foreground),
                    horizontal_space(),
                    text("POST /v1/cairn/create")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                ]
                .align_y(Alignment::Center),
                row![
                    text_input("Repository owner/repo", &form.repository)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateRepoChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text_input("Change ID (kebab-case)", &form.change_id)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateIdChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text_input("Domain (optional)", &form.domain)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateDomainChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::FillPortion(1)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text_input("Problem / Request description…", &form.request)
                        .style(theme::input_style(p))
                        .on_input(Message::CairnCreateRequestChanged)
                        .padding([6, 9])
                        .size(12)
                        .width(Length::Fill),
                    button(text("SCAFFOLD CHANGE").font(FONT_MONO_BOLD).size(11))
                        .style(theme::primary_button_style(p))
                        .padding([6, 14])
                        .on_press_maybe(
                            self.prove_cairn_create_form()
                                .is_ok()
                                .then_some(Message::SubmitCairnCreate),
                        ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8);

            if !self.snapshot.projects.is_empty() {
                let mut quick_repo_items: Vec<Element<'_, Message>> = vec![
                    text("REPOS:")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                ];
                for proj in &self.snapshot.projects {
                    quick_repo_items.push(
                        button(
                            text(proj.project.as_str())
                                .font(FONT_MONO)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::ghost_button_style(p))
                        .padding([3, 7])
                        .on_press(Message::CairnCreateRepoChanged(proj.repository.clone()))
                        .into(),
                    );
                }
                create_col =
                    create_col.push(wrap_row(quick_repo_items).spacing(6.0).line_spacing(4.0));
            }

            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(create_col)
                        .padding([10, 16])
                        .width(Length::Fill)
                        .style(theme::table_head_style(p)),
                );
        }

        let inspected_in_visible = self.cairn_inspected.as_ref().is_some_and(|(r, c, _)| {
            visible_changes
                .iter()
                .any(|ch| ch.repository == *r && ch.change_id == *c)
        });
        if !inspected_in_visible && let Some((repo, change_id, _)) = &self.cairn_inspected {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(self.view_cairn_inspector(p, repo, change_id));
        }

        if visible_changes.is_empty() {
            let empty_msg = if showing_archived && self.cairn_archived_loading {
                "Loading archived Cairn changes…"
            } else {
                "No matching Cairn lifecycle changes."
            };
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text(empty_msg)
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground),
                    )
                    .padding(16),
                );
        } else {
            for change in &visible_changes {
                let is_inspected = self
                    .cairn_inspected
                    .as_ref()
                    .is_some_and(|(r, c, _)| r == &change.repository && c == &change.change_id);
                let stage_tone = classify_cairn_stage_tone(&change.stage, change.archived);
                let stage_label = if change.archived {
                    "ARCHIVED".to_owned()
                } else {
                    change.stage.to_uppercase()
                };

                // Visual lifecycle stepper: PROPOSAL -> DESIGN -> TASKS X/Y -> READY
                let proposal_tone = if change.has_proposal {
                    SignalTone::Success
                } else {
                    SignalTone::Queued
                };
                let design_tone = if change.has_design {
                    SignalTone::Success
                } else if change.has_proposal {
                    SignalTone::Warning
                } else {
                    SignalTone::Queued
                };
                let tasks_tone = if change.has_tasks
                    && change.task_total > 0
                    && change.task_done >= change.task_total
                {
                    SignalTone::Success
                } else if change.has_tasks {
                    SignalTone::Info
                } else {
                    SignalTone::Queued
                };
                let ready_tone = if !change.archived && change.stage.eq_ignore_ascii_case("ready") {
                    SignalTone::Success
                } else {
                    SignalTone::Queued
                };

                let mut stepper_items: Vec<Element<'_, Message>> = vec![
                    signal_badge(p, proposal_tone, "PROPOSAL".to_owned()),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    signal_badge(p, design_tone, "DESIGN".to_owned()),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    signal_badge(
                        p,
                        tasks_tone,
                        format!("TASKS {}/{}", change.task_done, change.task_total),
                    ),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    signal_badge(p, ready_tone, "READY".to_owned()),
                ];

                if !change.depends_on.is_empty() {
                    for dep in change.depends_on.iter().take(4) {
                        stepper_items.push(signal_badge(
                            p,
                            SignalTone::Queued,
                            format!("DEP:{dep}"),
                        ));
                    }
                    if change.depends_on.len() > 4 {
                        stepper_items.push(
                            text(format!("+{}", change.depends_on.len().saturating_sub(4)))
                                .font(FONT_MONO)
                                .size(10)
                                .color(p.muted_foreground)
                                .wrapping(text::Wrapping::None)
                                .into(),
                        );
                    }
                }

                let mut title_items: Vec<Element<'_, Message>> = vec![
                    signal_badge(p, stage_tone, stage_label),
                    text(&change.change_id)
                        .font(FONT_MONO_BOLD)
                        .size(13)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .into(),
                    text(&change.repository)
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                ];
                let cairn_viewers = viewers_for_cairn_change(
                    &self.snapshot.presence,
                    &change.repository,
                    &change.change_id,
                    self.snapshot.whoami.as_ref(),
                );
                if let Some(viewing_label) = format_viewing_indicator(&cairn_viewers) {
                    title_items.push(
                        text(viewing_label)
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.info)
                            .wrapping(text::Wrapping::None)
                            .into(),
                    );
                }

                let mut info_col = column![
                    wrap_row(title_items).spacing(8.0).line_spacing(4.0),
                    wrap_row(stepper_items).spacing(5.0).line_spacing(4.0),
                ]
                .spacing(6)
                .width(Length::Fill);

                if !change.summary.is_empty() {
                    info_col = info_col.push(
                        text(abbreviate_id(&change.summary, 140))
                            .font(FONT_SANS)
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    );
                }

                let can_validate = self
                    .prove_cairn_validate_target(
                        &change.repository,
                        &change.change_id,
                        Some(change.archived),
                    )
                    .is_ok();
                let mut card_actions: Vec<Element<'_, Message>> = vec![
                    button(
                        text(if is_inspected { "CLOSE" } else { "INSPECT" })
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::action_button_style(p, is_inspected))
                    .padding([5, 9])
                    .on_press(Message::InspectCairnChange(
                        change.repository.clone(),
                        change.change_id.clone(),
                        change.archived,
                    ))
                    .into(),
                    button(
                        text("VALIDATE")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(can_validate.then(|| {
                        Message::ValidateCairnNow(
                            change.repository.clone(),
                            change.change_id.clone(),
                        )
                    }))
                    .into(),
                ];

                if !change.archived {
                    let tasks_complete = cairn_change_tasks_complete(change);
                    let has_checkout =
                        project_has_checkout(&self.snapshot.projects, &change.repository);
                    let is_dispatchable =
                        project_is_dispatchable(&self.snapshot.projects, &change.repository);
                    let verdict = evaluate_cairn_dag_launchability(
                        &self.snapshot.cairn_changes,
                        &change.repository,
                        Some(&change.change_id),
                    );
                    if verdict.is_launchable() {
                        let can_launch_card = !self.slurm_cairn_dag_inflight
                            && self
                                .prove_slurm_cairn_dag_launch_for(
                                    &change.repository,
                                    Some(&change.change_id),
                                )
                                .is_ok();
                        card_actions.push(
                            button(
                                text("LAUNCH ON SLURM")
                                    .font(FONT_MONO_BOLD)
                                    .size(10)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::primary_button_style(p))
                            .padding([5, 10])
                            .on_press_maybe(can_launch_card.then(|| {
                                Message::RunSlurmCairnDagForChange {
                                    repository: change.repository.clone(),
                                    change_id: change.change_id.clone(),
                                    dry_run: false,
                                }
                            }))
                            .into(),
                        );
                        card_actions.push(
                            button(
                                text("SLURM DAG")
                                    .font(FONT_MONO_BOLD)
                                    .size(10)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::secondary_button_style(p))
                            .padding([5, 9])
                            .on_press(Message::PrepareSlurmCairnDag {
                                repository: change.repository.clone(),
                                change_id: change.change_id.clone(),
                            })
                            .into(),
                        );
                    } else {
                        let tone = match verdict {
                            CairnDagLaunchability::AllTasksCompleted { .. } => SignalTone::Success,
                            CairnDagLaunchability::DependencyCycle => SignalTone::Danger,
                            _ => SignalTone::Warning,
                        };
                        card_actions.push(signal_badge(p, tone, verdict.badge_label().to_owned()));
                    }
                    if !tasks_complete {
                        let validation_passed =
                            cairn_structural_gates_pass(change, &self.snapshot.cairn_changes);
                        let promote_action = prove_cairn_promote(
                            &auth,
                            &CairnPromoteInput {
                                repository: &change.repository,
                                change_id: &change.change_id,
                                project_has_checkout: has_checkout,
                                is_dispatchable,
                                archived: change.archived,
                                validation_passed,
                                task_done: change.task_done,
                                task_total: change.task_total,
                                priority: u16::from(DEFAULT_CAIRN_PROMOTE_PRIORITY),
                                budget_attempts: DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS,
                            },
                        )
                        .ok()
                        .map(|witness| {
                            Message::RequestMutation(PendingMutation::CairnPromote {
                                witness,
                                interactive: true,
                                permitted_paths: Vec::new(),
                            })
                        });
                        card_actions.push(
                            button(
                                text("PROMOTE")
                                    .font(FONT_MONO_BOLD)
                                    .size(10)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::secondary_button_style(p))
                            .padding([5, 9])
                            .on_press_maybe(promote_action)
                            .into(),
                        );
                    }
                    let archive_action = prove_cairn_archive(
                        &auth,
                        &change.repository,
                        &change.change_id,
                        has_checkout,
                        change.archived,
                    )
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::CairnArchive {
                            witness,
                            reason: Some(DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
                        })
                    });
                    card_actions.push(
                        button(
                            text("ARCHIVE")
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(move |t, s| {
                            if tasks_complete {
                                theme::primary_button_style(p)(t, s)
                            } else {
                                theme::danger_button_style(p)(t, s)
                            }
                        })
                        .padding([5, 9])
                        .on_press_maybe(archive_action)
                        .into(),
                    );
                }

                let card_col = column![
                    info_col,
                    wrap_row(card_actions).spacing(6.0).line_spacing(6.0),
                ]
                .spacing(6)
                .width(Length::Fill);

                rows = rows
                    .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                    .push(container(card_col).padding([10, 16]).width(Length::Fill));

                if is_inspected {
                    rows = rows
                        .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                        .push(self.view_cairn_inspector(p, &change.repository, &change.change_id));
                }
            }
        }

        if total_matching > CAIRN_PAGE_SIZE {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        row![
                            text(format!(
                                "Showing {} of {total_matching} matching Cairn changes",
                                visible_changes.len()
                            ))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .width(Length::Fill),
                            button(
                                text(if self.cairn_show_all {
                                    format!("SHOW TOP {CAIRN_PAGE_SIZE}")
                                } else {
                                    format!("SHOW ALL ({total_matching})")
                                })
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                            )
                            .style(theme::secondary_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::ToggleCairnShowAll),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    )
                    .padding([8, 16])
                    .width(Length::Fill)
                    .style(theme::table_head_style(p)),
                );
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn render_slurm_wave_receipt<'a>(
        p: KilnPalette,
        wave: &'a kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
    ) -> Element<'a, Message> {
        let mode_tone = if wave.dry_run {
            SignalTone::Info
        } else {
            SignalTone::Success
        };
        let mode_label = if wave.dry_run { "DRY RUN" } else { "LAUNCHED" };
        let submitted_label = if wave.dry_run {
            format!("PLANNED {}", slurm_cairn_dag_planned_count(wave))
        } else {
            format!("SUBMITTED {}", wave.submitted_count)
        };
        let skipped_tone = if wave.skipped_count > 0 {
            SignalTone::Warning
        } else {
            SignalTone::Queued
        };
        let summary_items: Vec<Element<'a, Message>> = vec![
            signal_badge(p, mode_tone, mode_label.to_owned()),
            text(format!("WAVE {}", wave.wave_id))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(text::Wrapping::None)
                .into(),
            signal_badge(p, SignalTone::Success, submitted_label),
            signal_badge(p, skipped_tone, format!("SKIPPED {}", wave.skipped_count)),
            text(format!(
                "{} · {} · {}",
                wave.repository, wave.agent_kind, wave.partition
            ))
            .font(FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(text::Wrapping::None)
            .into(),
        ];

        let mut receipt_col =
            column![wrap_row(summary_items).spacing(8.0).line_spacing(4.0)].spacing(6);
        if wave.nodes.is_empty() {
            receipt_col = receipt_col.push(
                text("No eligible Cairn nodes in wave.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            );
        } else {
            for (idx, node) in wave.nodes.iter().enumerate() {
                let mut node_items: Vec<Element<'a, Message>> = vec![
                    text(format!("{:02}", idx + 1))
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    signal_badge(
                        p,
                        classify_cairn_stage_tone(&node.stage, false),
                        node.stage.to_uppercase(),
                    ),
                    text(&node.change_id)
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .into(),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                ];

                if let Some(job_id) = node.slurm_job_id.as_deref().filter(|s| !s.is_empty()) {
                    node_items.push(signal_badge(
                        p,
                        SignalTone::Success,
                        format!("JOB {job_id}"),
                    ));
                } else if let Some(reason) =
                    node.skipped_reason.as_deref().filter(|s| !s.is_empty())
                {
                    node_items.push(signal_badge(
                        p,
                        SignalTone::Warning,
                        format!("SKIPPED: {reason}"),
                    ));
                } else if wave.dry_run {
                    node_items.push(signal_badge(
                        p,
                        SignalTone::Info,
                        "DRY-RUN READY".to_owned(),
                    ));
                } else {
                    node_items.push(signal_badge(p, SignalTone::Queued, "PENDING".to_owned()));
                }

                if let Some(dep_expr) = node
                    .dependency_expr
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    node_items.push(signal_badge(p, SignalTone::Info, dep_expr.to_owned()));
                } else if !node.depends_on.is_empty() {
                    node_items.push(
                        text(format!("deps: {}", node.depends_on.join(", ")))
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .into(),
                    );
                }

                receipt_col = receipt_col.push(wrap_row(node_items).spacing(6.0).line_spacing(4.0));
            }
        }
        receipt_col.into()
    }

    fn slurm_partition_choices(&self) -> Vec<String> {
        if let Some(slurm) = &self.snapshot.slurm_status
            && !slurm.allowed_partitions.is_empty()
        {
            return slurm.allowed_partitions.clone();
        }
        let mut partitions: Vec<String> = SLURM_CAIRN_DAG_PARTITIONS
            .iter()
            .map(|part| (*part).to_owned())
            .collect();
        if let Some(slurm) = &self.snapshot.slurm_status {
            for part in &slurm.partitions {
                if !part.state.eq_ignore_ascii_case("down")
                    && !partitions
                        .iter()
                        .any(|existing| existing.eq_ignore_ascii_case(&part.name))
                {
                    partitions.push(part.name.clone());
                }
            }
        }
        partitions
    }

    fn view_slurm_cairn_dag_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let form = &self.slurm_cairn_dag_form;
        let candidate_repos =
            slurm_cairn_dag_candidate_repos(&self.snapshot.projects, &self.snapshot.cairn_changes);
        let candidate_changes =
            slurm_cairn_dag_candidate_changes(&self.snapshot.cairn_changes, form.repository.trim());

        let mut repo_items: Vec<Element<'_, Message>> = Vec::new();
        if candidate_repos.is_empty() {
            repo_items.push(
                text("no enrolled repos")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
            );
        } else {
            for repo in candidate_repos {
                let active = form.repository.trim().eq_ignore_ascii_case(&repo);
                let short_repo = repo.rsplit('/').next().unwrap_or(&repo).to_owned();
                repo_items.push(
                    button(
                        text(short_repo)
                            .font(if active { FONT_MONO_BOLD } else { FONT_MONO })
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::action_button_style(p, active))
                    .padding([4, 8])
                    .on_press(Message::SlurmCairnDagRepoSelected(repo))
                    .into(),
                );
            }
        }

        let total_candidates = candidate_changes.len();
        let mut shown_roots: Vec<String> = Vec::with_capacity(MAX_SLURM_DAG_ROOT_CHIPS);
        if let Some(selected_root) = form
            .root_change_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            shown_roots.push(selected_root.to_owned());
        }
        for cid in candidate_changes {
            if shown_roots.len() >= MAX_SLURM_DAG_ROOT_CHIPS {
                break;
            }
            if !shown_roots.iter().any(|existing| existing == &cid) {
                shown_roots.push(cid);
            }
        }
        let hidden_roots = total_candidates.saturating_sub(shown_roots.len());

        let mut root_items: Vec<Element<'_, Message>> = vec![
            button(
                text("ALL READY")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, form.root_change_id.is_none()))
            .padding([4, 8])
            .on_press(Message::SlurmCairnDagRootSelected(None))
            .into(),
        ];
        for cid in shown_roots {
            let active = form.root_change_id.as_deref() == Some(cid.as_str());
            root_items.push(
                button(
                    text(cid.clone())
                        .font(if active { FONT_MONO_BOLD } else { FONT_MONO })
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::SlurmCairnDagRootSelected(Some(cid)))
                .into(),
            );
        }
        if hidden_roots > 0 {
            root_items.push(
                text(format!(
                    "+{hidden_roots} more (type root ID or click SLURM DAG on card)"
                ))
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::WordOrGlyph)
                .into(),
            );
        }

        let mut config_items: Vec<Element<'_, Message>> = vec![
            text("AGENT:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        ];
        for agent in SLURM_CAIRN_DAG_AGENTS {
            let active = form.agent_kind.trim().eq_ignore_ascii_case(agent);
            config_items.push(
                button(
                    text(agent.to_ascii_uppercase())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 9])
                .on_press(Message::SlurmCairnDagAgentSelected(agent.to_owned()))
                .into(),
            );
        }
        config_items.push(
            text("PARTITION:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        );
        for part in self.slurm_partition_choices() {
            let active = form.partition.trim().eq_ignore_ascii_case(&part);
            config_items.push(
                button(
                    text(part.to_ascii_uppercase())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 9])
                .on_press(Message::SlurmCairnDagPartitionSelected(part))
                .into(),
            );
        }

        let selected_repo = form.repository.trim();
        let selected_root = form
            .root_change_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let slurm_unavailable = self.snapshot.slurm_status.is_none();
        let slurm_disabled = self
            .snapshot
            .slurm_status
            .as_ref()
            .is_some_and(|s| !s.enabled || !s.configured);
        let slurm_at_capacity = self
            .snapshot
            .slurm_status
            .as_ref()
            .is_some_and(|s| s.max_in_flight > 0 && s.active_jobs >= s.max_in_flight);
        let verdict = evaluate_cairn_dag_launchability(
            &self.snapshot.cairn_changes,
            selected_repo,
            selected_root,
        );
        let changes_loaded = !self.snapshot.cairn_changes.is_empty();
        let can_dry_run = !self.slurm_cairn_dag_inflight
            && self
                .prove_slurm_cairn_dag_plan_for(selected_repo, selected_root)
                .is_ok();
        let can_live_launch = !self.slurm_cairn_dag_inflight
            && self
                .prove_slurm_cairn_dag_launch_for(selected_repo, selected_root)
                .is_ok();

        let mut footer_items: Vec<Element<'_, Message>> = vec![
            text("CPUS:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
            text_input("4", &form.cpus)
                .style(theme::input_style(p))
                .on_input(Message::SlurmCairnDagCpusChanged)
                .padding([5, 8])
                .size(11)
                .width(Length::Fixed(56.0))
                .into(),
        ];
        if slurm_unavailable {
            footer_items.push(signal_badge(
                p,
                SignalTone::Warning,
                "SLURM UNAVAILABLE".to_owned(),
            ));
        } else if slurm_disabled {
            footer_items.push(signal_badge(
                p,
                SignalTone::Warning,
                "SLURM DISABLED".to_owned(),
            ));
        } else if slurm_at_capacity {
            footer_items.push(signal_badge(
                p,
                SignalTone::Warning,
                "SLURM AT CAPACITY".to_owned(),
            ));
        } else if changes_loaded && !selected_repo.is_empty() {
            match verdict {
                CairnDagLaunchability::Launchable {
                    launchable_nodes, ..
                } => {
                    footer_items.push(signal_badge(
                        p,
                        SignalTone::Info,
                        format!("{launchable_nodes} LAUNCHABLE"),
                    ));
                }
                CairnDagLaunchability::DependencyCycle => {
                    footer_items.push(signal_badge(
                        p,
                        SignalTone::Danger,
                        verdict.badge_label().to_owned(),
                    ));
                }
                _ => {
                    footer_items.push(signal_badge(
                        p,
                        SignalTone::Warning,
                        format!("0 LAUNCHABLE ({})", verdict.badge_label()),
                    ));
                }
            }
        }
        footer_items.push(
            button(
                text(if self.slurm_cairn_dag_inflight {
                    "PREVIEWING…"
                } else {
                    "PREVIEW DAG (DRY RUN)"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([5, 11])
            .on_press_maybe(can_dry_run.then_some(Message::RunSlurmCairnDag { dry_run: true }))
            .into(),
        );
        footer_items.push(
            button(
                text("LAUNCH ON SLURM")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([5, 12])
            .on_press_maybe(can_live_launch.then_some(Message::RunSlurmCairnDag { dry_run: false }))
            .into(),
        );

        let root_input_val = form.root_change_id.as_deref().unwrap_or("");
        let mut panel_col = column![
            row![
                text("SLURM AGENT DAG LAUNCHER")
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::None),
                horizontal_space(),
                text("POST /v1/slurm/cairn-dag/launch")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
            ]
            .align_y(Alignment::Center),
            row![
                text("REPO:")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                text_input("owner/repo", &form.repository)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCairnDagRepoSelected)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::FillPortion(2)),
                text("ROOT:")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                text_input("all ready (or change-id)", root_input_val)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCairnDagRootInputChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::FillPortion(2)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
            wrap_row(repo_items).spacing(6.0).line_spacing(6.0),
            wrap_row(root_items).spacing(6.0).line_spacing(6.0),
            wrap_row(config_items).spacing(6.0).line_spacing(6.0),
            wrap_row(footer_items).spacing(8.0).line_spacing(6.0),
        ]
        .spacing(8);

        if let Some(wave) = &form.last_wave {
            panel_col = panel_col
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(Self::render_slurm_wave_receipt(p, wave));
        }

        container(panel_col)
            .padding([10, 16])
            .width(Length::Fill)
            .style(theme::table_head_style(p))
            .into()
    }

    fn view_cairn_inspector<'a>(
        &'a self,
        p: KilnPalette,
        repository: &'a str,
        change_id: &'a str,
    ) -> Element<'a, Message> {
        let mut body = column![
            panel_header(
                p,
                "CAIRN INSPECTOR & ARTIFACT EDITOR",
                format!("{repository} · {change_id}"),
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        if self.cairn_detail_loading && self.cairn_detail.is_none() {
            body = body.push(
                container(
                    text("Loading Cairn artifacts and task checklist…")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
            return container(body)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p))
                .into();
        }

        let Some(detail) = &self.cairn_detail else {
            body = body.push(
                container(
                    row![
                        text("Cairn change detail unavailable.")
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground)
                            .width(Length::Fill),
                        button(text("CLOSE").font(FONT_MONO_BOLD).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([4, 9])
                            .on_press(Message::CloseCairnInspector),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(16),
            );
            return container(body)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p))
                .into();
        };

        let auth = self.caller_auth_context();
        let has_checkout = project_has_checkout(&self.snapshot.projects, &detail.repository);
        let stage_tone = classify_cairn_stage_tone(&detail.stage, detail.archived);
        let stage_label = if detail.archived {
            "ARCHIVED".to_owned()
        } else {
            detail.stage.to_uppercase()
        };

        // Top inspector bar: Artifact switcher tabs + stage badge + SAVE + CLOSE.
        let artifact_tabs = [
            CairnArtifactTab::Proposal,
            CairnArtifactTab::Design,
            CairnArtifactTab::Tasks,
        ];
        let mut tab_left_items: Vec<Element<'_, Message>> =
            vec![signal_badge(p, stage_tone, stage_label)];
        for tab_kind in artifact_tabs {
            let active = self.cairn_artifact_tab == tab_kind;
            tab_left_items.push(
                button(
                    text(tab_kind.label())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([5, 10])
                .on_press(Message::SelectCairnArtifactTab(tab_kind))
                .into(),
            );
        }
        let inspector_viewers = viewers_for_cairn_change(
            &self.snapshot.presence,
            &detail.repository,
            &detail.change_id,
            self.snapshot.whoami.as_ref(),
        );
        if let Some(viewing_label) = format_viewing_indicator(&inspector_viewers) {
            tab_left_items.push(
                text(viewing_label)
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.info)
                    .wrapping(text::Wrapping::None)
                    .into(),
            );
        }
        if !detail.specs.is_empty() {
            tab_left_items.push(
                text(format!("SPECS: {}", detail.specs.join(", ")))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
            );
        }
        let tab_bar = row![
            wrap_row(tab_left_items).spacing(6.0).line_spacing(4.0),
            button(
                text("SAVE ARTIFACT")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([5, 12])
            .on_press_maybe(
                self.prove_cairn_artifact_save()
                    .is_ok()
                    .then_some(Message::SaveCairnArtifact),
            ),
            button(
                text("CLOSE")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(Message::CloseCairnInspector),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let editor = text_editor(&self.cairn_artifact_editor)
            .on_action(Message::CairnArtifactEdited)
            .style(theme::editor_style())
            .font(FONT_MONO)
            .height(Length::Fixed(240.0));

        // Task progress checklist preview ([x] / [ ]).
        let mut tasks_items_col = column![].spacing(5).width(Length::Fill);
        if detail.task_items.is_empty() {
            tasks_items_col = tasks_items_col.push(
                text("No task checklist items parsed from tasks.md.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            );
        } else {
            for item in &detail.task_items {
                let mark = if item.done { "[x]" } else { "[ ]" };
                let mark_color = if item.done {
                    p.success
                } else {
                    p.muted_foreground
                };
                tasks_items_col = tasks_items_col.push(
                    row![
                        text(mark)
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(mark_color)
                            .wrapping(text::Wrapping::None),
                        text(&item.text)
                            .font(FONT_SANS)
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Start)
                    .width(Length::Fill),
                );
            }
        }
        let tasks_body: Element<'_, Message> = if detail.task_items.len() > 6 {
            scrollable(
                container(tasks_items_col)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 10.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .width(Length::Fill),
            )
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(5)
                    .scroller_width(5)
                    .spacing(3),
            ))
            .style(theme::scrollable_style(p))
            .width(Length::Fill)
            .height(Length::Fixed(200.0))
            .into()
        } else {
            tasks_items_col.into()
        };
        let tasks_col = column![
            text(format!(
                "TASK PROGRESS CHECKLIST ({} ITEMS)",
                detail.task_items.len()
            ))
            .font(FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground),
            tasks_body,
        ]
        .spacing(6);

        // Dependencies row (depends_on) with + ADD DEP input/button and per-dep × remove button.
        let mut dep_items: Vec<Element<'_, Message>> = vec![
            text("DEPENDENCIES:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        ];
        if detail.depends_on.is_empty() {
            dep_items.push(
                text("none")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
            );
        } else {
            let mut active_graph =
                cairn_active_graph(&self.snapshot.cairn_changes, &detail.repository);
            if !detail.archived {
                active_graph.insert(detail.change_id.clone(), detail.depends_on.clone());
            }
            for dep in &detail.depends_on {
                let remove_dep_action = prove_cairn_depend(
                    &auth,
                    &CairnDependInput {
                        repository: &detail.repository,
                        change_id: &detail.change_id,
                        dependency: dep,
                        add: false,
                        project_has_checkout: has_checkout,
                        archived: detail.archived,
                        active_graph: &active_graph,
                    },
                )
                .ok()
                .map(|witness| Message::RequestMutation(PendingMutation::CairnDepend { witness }));
                dep_items.push(
                    container(
                        row![
                            text(dep)
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .color(p.foreground)
                                .wrapping(text::Wrapping::None),
                            button(
                                text("×")
                                    .font(FONT_MONO_BOLD)
                                    .size(10)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::ghost_button_style(p))
                            .padding([1, 5])
                            .on_press_maybe(remove_dep_action),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([3, 7])
                    .style(theme::table_head_style(p))
                    .into(),
                );
            }
        }
        let can_add_dep = self.prove_cairn_add_dependency().is_ok();
        let deps_row = column![
            wrap_row(dep_items).spacing(6.0).line_spacing(4.0),
            row![
                text_input("dep change-id", &self.cairn_depend_input)
                    .style(theme::input_style(p))
                    .on_input(Message::CairnDependInputChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fill),
                button(
                    text("+ ADD DEP")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press_maybe(can_add_dep.then_some(Message::AddCairnDependency)),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(6)
        .width(Length::Fill);

        // Live Gate Validation box.
        let can_validate_gates = self
            .prove_cairn_validate_target(
                &detail.repository,
                &detail.change_id,
                Some(detail.archived),
            )
            .is_ok();
        let mut validation_col = column![
            row![
                text("GATE VALIDATION")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
                horizontal_space(),
                button(text("VALIDATE GATES").font(FONT_MONO_BOLD).size(10))
                    .style(theme::secondary_button_style(p))
                    .padding([5, 11])
                    .on_press_maybe(can_validate_gates.then(|| {
                        Message::ValidateCairnNow(
                            detail.repository.clone(),
                            detail.change_id.clone(),
                        )
                    })),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        if let Some(val) = self
            .cairn_validation
            .as_ref()
            .filter(|v| v.repository == detail.repository && v.change_id == detail.change_id)
        {
            let (tone, badge) = if val.passed {
                (SignalTone::Success, "GATES PASSED")
            } else {
                (SignalTone::Danger, "GATES FAILED")
            };
            validation_col = validation_col.push(
                row![
                    signal_badge(p, tone, badge.to_owned()),
                    text(format!(
                        "STAGE: {}  ·  TASKS: {}/{}",
                        val.stage.to_uppercase(),
                        val.task_done,
                        val.task_total,
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.foreground),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            for err in &val.errors {
                validation_col = validation_col.push(
                    text(format!("ERR   {err}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.danger),
                );
            }
            for warn in &val.warnings {
                validation_col = validation_col.push(
                    text(format!("WARN  {warn}"))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.warning),
                );
            }
        } else {
            validation_col = validation_col.push(
                text("Click VALIDATE GATES to verify proposal, design, tasks, and spec deltas.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            );
        }

        // Promote controls + Archive button.
        let pform = &self.cairn_promote_form;
        let can_promote_inspector = self.prove_cairn_promote_inspector().is_ok();
        let archive_inspector_action = prove_cairn_archive(
            &auth,
            &detail.repository,
            &detail.change_id,
            has_checkout,
            detail.archived,
        )
        .ok()
        .map(|witness| {
            Message::RequestMutation(PendingMutation::CairnArchive {
                witness,
                reason: Some(DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
            })
        });
        let promote_row = column![
            row![
                text("PRIORITY")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                text_input("1..255", &pform.priority)
                    .style(theme::input_style(p))
                    .on_input(Message::CairnPromotePriorityChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(64.0)),
                text("BUDGET")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                text_input("1..10", &pform.budget_attempts)
                    .style(theme::input_style(p))
                    .on_input(Message::CairnPromoteBudgetChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(56.0)),
                text_input(
                    "Permitted paths (comma-sep, optional)",
                    &pform.permitted_paths
                )
                .style(theme::input_style(p))
                .on_input(Message::CairnPromotePathsChanged)
                .padding([5, 8])
                .size(11)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
            wrap_row(vec![
                button(
                    text(if pform.interactive {
                        "FLEET"
                    } else {
                        "LATTICE"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, pform.interactive))
                .padding([5, 10])
                .on_press(Message::ToggleCairnPromoteInteractive)
                .into(),
                button(
                    text("PROMOTE TO WORK QUEUE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(p))
                .padding([5, 12])
                .on_press_maybe(can_promote_inspector.then_some(Message::SubmitCairnPromote))
                .into(),
                button(
                    text("ARCHIVE CHANGE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::danger_button_style(p))
                .padding([5, 11])
                .on_press_maybe(archive_inspector_action)
                .into(),
            ])
            .spacing(8.0)
            .line_spacing(6.0),
        ]
        .spacing(8)
        .width(Length::Fill);

        // Direct 1-click Slurm Coding Agent Launch panel for this exact Cairn change.
        let slurm_form = &self.slurm_cairn_dag_form;
        let can_preview_slurm = !detail.archived
            && !self.slurm_cairn_dag_inflight
            && self
                .prove_slurm_cairn_dag_plan_for(&detail.repository, Some(&detail.change_id))
                .is_ok();
        let can_launch_slurm = !detail.archived
            && !self.slurm_cairn_dag_inflight
            && self
                .prove_slurm_cairn_dag_launch_for(&detail.repository, Some(&detail.change_id))
                .is_ok();
        let mut launch_opts: Vec<Element<'_, Message>> = vec![
            text("AGENT:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        ];
        for agent in SLURM_CAIRN_DAG_AGENTS {
            let active = slurm_form.agent_kind.trim().eq_ignore_ascii_case(agent);
            launch_opts.push(
                button(
                    text(agent.to_ascii_uppercase())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::SlurmCairnDagAgentSelected(agent.to_owned()))
                .into(),
            );
        }
        launch_opts.push(
            text("PARTITION:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        );
        for part in self.slurm_partition_choices() {
            let active = slurm_form.partition.trim().eq_ignore_ascii_case(&part);
            launch_opts.push(
                button(
                    text(part.to_ascii_uppercase())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::SlurmCairnDagPartitionSelected(part))
                .into(),
            );
        }
        let mut slurm_launch_col = column![
            wrap_row(vec![
                text("LAUNCH CODING AGENT ON SLURM")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
                text(format!("ROOT: {}", detail.change_id))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(8.0)
            .line_spacing(4.0)
            .justify_between(true),
            wrap_row(launch_opts).spacing(6.0).line_spacing(4.0),
            wrap_row(vec![
                text("CPUS:")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
                text_input("4", &slurm_form.cpus)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCairnDagCpusChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(56.0))
                    .into(),
                button(
                    text(if self.slurm_cairn_dag_inflight {
                        "PREVIEWING…"
                    } else {
                        "PREVIEW SLURM DAG"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 11])
                .on_press_maybe(can_preview_slurm.then(|| {
                    Message::RunSlurmCairnDagForChange {
                        repository: detail.repository.clone(),
                        change_id: detail.change_id.clone(),
                        dry_run: true,
                    }
                }))
                .into(),
                button(
                    text("LAUNCH ON SLURM")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(p))
                .padding([5, 12])
                .on_press_maybe(can_launch_slurm.then(|| {
                    Message::RunSlurmCairnDagForChange {
                        repository: detail.repository.clone(),
                        change_id: detail.change_id.clone(),
                        dry_run: false,
                    }
                }))
                .into(),
            ])
            .spacing(8.0)
            .line_spacing(6.0),
        ]
        .spacing(8);

        if let Some(wave) = slurm_form.last_wave.as_ref().filter(|w| {
            w.repository.eq_ignore_ascii_case(&detail.repository)
                && w.nodes
                    .iter()
                    .any(|n| n.change_id.eq_ignore_ascii_case(&detail.change_id))
        }) {
            slurm_launch_col = slurm_launch_col
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(Self::render_slurm_wave_receipt(p, wave));
        }

        let mut inspector_inner = column![
            tab_bar,
            editor,
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            tasks_col,
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            deps_row,
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(validation_col)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
        ]
        .spacing(10);

        if !detail.archived {
            inspector_inner = inspector_inner
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(slurm_launch_col)
                        .padding([10, 12])
                        .width(Length::Fill)
                        .style(theme::table_head_style(p)),
                );
        }

        inspector_inner = inspector_inner
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
            .push(promote_row);

        body = body.push(container(inspector_inner).padding(14).width(Length::Fill));

        container(body)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }
}
