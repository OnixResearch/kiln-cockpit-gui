//! Cairn lifecycle changes, dynamic project enrollment, and artifact inspector view.

use iced::widget::{
    Space, button, column, container, horizontal_rule, horizontal_space, row, text, text_editor,
    text_input,
};
use iced::{Alignment, Element, Length};

use crate::core::{
    CairnArtifactTab, CairnStageFilter, DEFAULT_CAIRN_ARCHIVE_REASON,
    DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS, DEFAULT_CAIRN_PROMOTE_PRIORITY, MAX_TOP_CAIRN_REPOS,
    PendingMutation, SLURM_CAIRN_DAG_AGENTS, SLURM_CAIRN_DAG_PARTITIONS, abbreviate_id,
    classify_cairn_stage_tone, filter_cairn_changes, format_viewing_indicator,
    project_matches_filter, slurm_cairn_dag_candidate_changes, slurm_cairn_dag_candidate_repos,
    slurm_mutation_allowed, summarize_cairn_repos, summarize_cairn_stages,
    viewers_for_cairn_change,
};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::views::{FONT_MONO, FONT_MONO_BOLD, FONT_SANS, chip_strip, panel_header, signal_badge};
use crate::{CockpitApp, Message};

impl CockpitApp {
    pub(crate) fn view_cairn(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut col = column![
            self.view_cairn_projects_panel(p),
            self.view_cairn_lifecycle_panel(p),
        ]
        .spacing(12);

        if let Some((repo, change_id, _)) = &self.cairn_inspected {
            col = col.push(self.view_cairn_inspector(p, repo, change_id));
        }

        col.into()
    }

    fn view_cairn_projects_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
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

        let subtitle = format!(
            "{total_projects} ENROLLED · {dispatchable_count} DISPATCHABLE · {observed_count} OBSERVED"
        );
        let mut rows = column![
            panel_header(p, "DYNAMIC PROJECTS", subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(
                row![
                    text(format!(
                        "SHOWING {} OF {total_projects} PROJECTS",
                        filtered_projects.len()
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                    horizontal_space(),
                    button(
                        text(if self.project_show_enroll_form {
                            "CLOSE ENROLL"
                        } else {
                            "+ ENROLL PROJECT"
                        })
                        .font(FONT_MONO_BOLD)
                        .size(10),
                    )
                    .style(theme::action_button_style(
                        p,
                        !self.project_show_enroll_form
                    ))
                    .padding([5, 11])
                    .on_press_maybe(
                        perms
                            .can_manage_projects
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
                            perms
                                .can_manage_projects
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

        if filtered_projects.is_empty() {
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
            for proj in filtered_projects {
                let is_dispatchable = proj.mode.eq_ignore_ascii_case("dispatchable");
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
                let source_label = if proj.source.eq_ignore_ascii_case("static") {
                    "STATIC"
                } else {
                    "DYNAMIC"
                };
                let checkout_label = proj
                    .checkout
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("(no local checkout)");

                let mut header_strip = row![
                    text(abbreviate_id(&proj.repository, 48))
                        .font(FONT_MONO_BOLD)
                        .size(12)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::None),
                    text(format!("({})", proj.project))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None),
                    signal_badge(p, mode_tone, mode_label.to_owned()),
                    signal_badge(p, SignalTone::Queued, source_label.to_owned()),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                if proj.cairn_detected {
                    header_strip = header_strip.push(signal_badge(
                        p,
                        SignalTone::Success,
                        "CAIRN ✓".to_owned(),
                    ));
                }
                if !proj.enabled {
                    header_strip = header_strip.push(signal_badge(
                        p,
                        SignalTone::Warning,
                        "DISABLED".to_owned(),
                    ));
                }

                let proj_row = row![
                    column![
                        chip_strip(p, header_strip),
                        text(abbreviate_id(checkout_label, 84))
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button(
                        text("REMOVE")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(p))
                    .padding([4, 9])
                    .on_press_maybe(perms.can_manage_projects.then(|| {
                        Message::RequestMutation(PendingMutation::RemoveProject {
                            repository: proj.repository.clone(),
                            cancel_queued_work: false,
                            expected_rv,
                        })
                    })),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                rows = rows
                    .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                    .push(container(proj_row).padding([9, 16]).width(Length::Fill));
            }
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_cairn_lifecycle_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let counts = summarize_cairn_stages(&self.snapshot.cairn_changes);
        let top_repos = summarize_cairn_repos(&self.snapshot.cairn_changes);
        let filtered = filter_cairn_changes(
            &self.snapshot.cairn_changes,
            self.cairn_stage_filter,
            self.cairn_repo_filter.as_deref(),
            &self.filter,
        );

        let stage_pills = [
            (CairnStageFilter::All, format!("ALL ({})", counts.total)),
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
            (
                CairnStageFilter::Archived,
                format!("ARCHIVED ({})", counts.archived),
            ),
        ];

        let mut stage_row = row![].spacing(6).align_y(Alignment::Center);
        for (stage_kind, label) in stage_pills {
            let active = self.cairn_stage_filter == stage_kind;
            stage_row = stage_row.push(
                button(
                    text(label)
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([5, 9])
                .on_press(Message::SetCairnStageFilter(stage_kind)),
            );
        }
        let action_row = row![
            chip_strip(p, stage_row),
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
            .on_press_maybe(
                (perms.can_mutate_work && !self.cairn_sync_inflight)
                    .then_some(Message::SyncAllCairns),
            ),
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
            .on_press(Message::ToggleSlurmCairnDagPanel),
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
                perms
                    .can_write_cairn
                    .then_some(Message::ToggleCairnCreateForm),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut repo_chips = row![
            button(
                text(format!("ALL REPOS ({})", self.snapshot.cairn_changes.len()))
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(
                p,
                self.cairn_repo_filter.is_none()
            ))
            .padding([4, 8])
            .on_press(Message::ToggleCairnRepoFilter(None)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (repo, count) in top_repos.into_iter().take(MAX_TOP_CAIRN_REPOS) {
            let active = self.cairn_repo_filter.as_deref() == Some(repo.as_str());
            let short_repo = repo.rsplit('/').next().unwrap_or(&repo);
            repo_chips = repo_chips.push(
                button(
                    text(format!("{short_repo} ({count})"))
                        .font(FONT_MONO)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::ToggleCairnRepoFilter(Some(repo))),
            );
        }

        let subtitle = format!(
            "{} MATCHING · {} ACTIVE · {} READY · {} ARCHIVED",
            filtered.len(),
            counts.total_active,
            counts.ready,
            counts.archived,
        );
        let mut rows = column![
            panel_header(p, "CAIRN LIFECYCLE", subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![action_row, chip_strip(p, repo_chips)].spacing(8))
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
                            perms.can_write_cairn.then_some(Message::SubmitCairnCreate),
                        ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8);

            if !self.snapshot.projects.is_empty() {
                let mut quick_repo_chips = row![].spacing(6).align_y(Alignment::Center);
                for proj in &self.snapshot.projects {
                    quick_repo_chips = quick_repo_chips.push(
                        button(
                            text(proj.project.as_str())
                                .font(FONT_MONO)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::ghost_button_style(p))
                        .padding([3, 7])
                        .on_press(Message::CairnCreateRepoChanged(proj.repository.clone())),
                    );
                }
                create_col = create_col.push(
                    row![
                        text("REPOS:")
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None),
                        chip_strip(p, quick_repo_chips),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                );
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

        if filtered.is_empty() {
            rows = rows
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text("No matching Cairn lifecycle changes.")
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground),
                    )
                    .padding(16),
                );
        } else {
            for change in filtered {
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

                let mut stepper = row![
                    signal_badge(p, proposal_tone, "PROPOSAL".to_owned()),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                    signal_badge(p, design_tone, "DESIGN".to_owned()),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                    signal_badge(
                        p,
                        tasks_tone,
                        format!("TASKS {}/{}", change.task_done, change.task_total),
                    ),
                    text("->")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                    signal_badge(p, ready_tone, "READY".to_owned()),
                ]
                .spacing(5)
                .align_y(Alignment::Center);

                if !change.depends_on.is_empty() {
                    stepper = stepper.push(Space::with_width(8));
                    for dep in change.depends_on.iter().take(4) {
                        stepper =
                            stepper.push(signal_badge(p, SignalTone::Queued, format!("DEP:{dep}")));
                    }
                    if change.depends_on.len() > 4 {
                        stepper = stepper.push(
                            text(format!("+{}", change.depends_on.len().saturating_sub(4)))
                                .font(FONT_MONO)
                                .size(10)
                                .color(p.muted_foreground),
                        );
                    }
                }

                let mut title_row = row![
                    signal_badge(p, stage_tone, stage_label),
                    text(&change.change_id)
                        .font(FONT_MONO_BOLD)
                        .size(13)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::None),
                    text(&change.repository)
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                let cairn_viewers = viewers_for_cairn_change(
                    &self.snapshot.presence,
                    &change.repository,
                    &change.change_id,
                    self.snapshot.whoami.as_ref(),
                );
                if let Some(viewing_label) = format_viewing_indicator(&cairn_viewers) {
                    title_row = title_row.push(
                        text(viewing_label)
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.info)
                            .wrapping(text::Wrapping::None),
                    );
                }

                let mut info_col = column![chip_strip(p, title_row), chip_strip(p, stepper)]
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

                let inspect_btn = button(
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
                ));

                let validate_btn = button(
                    text("VALIDATE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 9])
                .on_press(Message::ValidateCairnNow(
                    change.repository.clone(),
                    change.change_id.clone(),
                ));

                let promote_btn = button(
                    text("PROMOTE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(p))
                .padding([5, 9])
                .on_press_maybe((!change.archived && perms.can_write_cairn).then(|| {
                    Message::RequestMutation(PendingMutation::CairnPromote {
                        repository: change.repository.clone(),
                        change_id: change.change_id.clone(),
                        priority: DEFAULT_CAIRN_PROMOTE_PRIORITY,
                        interactive: true,
                        permitted_paths: Vec::new(),
                        budget_attempts: DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS,
                    })
                }));

                let archive_btn = button(
                    text("ARCHIVE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::danger_button_style(p))
                .padding([5, 9])
                .on_press_maybe((!change.archived && perms.can_write_cairn).then(|| {
                    Message::RequestMutation(PendingMutation::CairnArchive {
                        repository: change.repository.clone(),
                        change_id: change.change_id.clone(),
                        reason: Some(DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
                    })
                }));

                let card_col = column![
                    info_col,
                    row![
                        horizontal_space(),
                        inspect_btn,
                        validate_btn,
                        promote_btn,
                        archive_btn,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                ]
                .spacing(6)
                .width(Length::Fill);

                rows = rows
                    .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                    .push(container(card_col).padding([10, 16]).width(Length::Fill));
            }
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_slurm_cairn_dag_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let perms = self.caller_permissions();
        let can_launch = slurm_mutation_allowed(perms) && !self.slurm_cairn_dag_inflight;
        let form = &self.slurm_cairn_dag_form;
        let candidate_repos =
            slurm_cairn_dag_candidate_repos(&self.snapshot.projects, &self.snapshot.cairn_changes);
        let candidate_changes =
            slurm_cairn_dag_candidate_changes(&self.snapshot.cairn_changes, form.repository.trim());

        let mut repo_chips = row![].spacing(6).align_y(Alignment::Center);
        if candidate_repos.is_empty() {
            repo_chips = repo_chips.push(
                text("no enrolled repos")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
            );
        } else {
            for repo in candidate_repos {
                let active = form.repository.trim().eq_ignore_ascii_case(&repo);
                let short_repo = repo.rsplit('/').next().unwrap_or(&repo).to_owned();
                repo_chips = repo_chips.push(
                    button(
                        text(short_repo)
                            .font(if active { FONT_MONO_BOLD } else { FONT_MONO })
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::action_button_style(p, active))
                    .padding([4, 8])
                    .on_press(Message::SlurmCairnDagRepoSelected(repo)),
                );
            }
        }

        let mut root_chips = row![
            button(
                text("ALL READY")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, form.root_change_id.is_none()))
            .padding([4, 8])
            .on_press(Message::SlurmCairnDagRootSelected(None)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for cid in candidate_changes {
            let active = form.root_change_id.as_deref() == Some(cid.as_str());
            root_chips = root_chips.push(
                button(
                    text(cid.clone())
                        .font(if active { FONT_MONO_BOLD } else { FONT_MONO })
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 8])
                .on_press(Message::SlurmCairnDagRootSelected(Some(cid))),
            );
        }

        let mut config_chips = row![].spacing(6).align_y(Alignment::Center);
        for agent in SLURM_CAIRN_DAG_AGENTS {
            let active = form.agent_kind.trim().eq_ignore_ascii_case(agent);
            config_chips = config_chips.push(
                button(
                    text(agent.to_ascii_uppercase())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 9])
                .on_press(Message::SlurmCairnDagAgentSelected(agent.to_owned())),
            );
        }
        config_chips = config_chips.push(Space::with_width(8)).push(
            text("PARTITION:")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
        );
        let mut partitions: Vec<String> = SLURM_CAIRN_DAG_PARTITIONS
            .iter()
            .map(|part| (*part).to_owned())
            .collect();
        if let Some(slurm) = &self.snapshot.slurm_status {
            for part in &slurm.partitions {
                if !partitions
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&part.name))
                {
                    partitions.push(part.name.clone());
                }
            }
        }
        for part in partitions {
            let active = form.partition.trim().eq_ignore_ascii_case(&part);
            config_chips = config_chips.push(
                button(
                    text(part.to_ascii_uppercase())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([4, 9])
                .on_press(Message::SlurmCairnDagPartitionSelected(part)),
            );
        }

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
                chip_strip(p, repo_chips),
                text_input("owner/repo", &form.repository)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCairnDagRepoSelected)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(210.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
            row![
                text("ROOT:")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                chip_strip(p, root_chips),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
            row![
                text("AGENT:")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                chip_strip(p, config_chips),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
            row![
                text("CPUS:")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                text_input("4", &form.cpus)
                    .style(theme::input_style(p))
                    .on_input(Message::SlurmCairnDagCpusChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(56.0)),
                button(
                    text(if form.dry_run {
                        "DRY RUN: ON"
                    } else {
                        "DRY RUN: OFF"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, form.dry_run))
                .padding([5, 9])
                .on_press(Message::ToggleSlurmCairnDagDryRun),
                horizontal_space(),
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
                .on_press_maybe(can_launch.then_some(Message::RunSlurmCairnDag { dry_run: true })),
                button(
                    text("LAUNCH ON SLURM")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(p))
                .padding([5, 12])
                .on_press_maybe(
                    can_launch.then_some(Message::RunSlurmCairnDag { dry_run: false }),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(8);

        if let Some(wave) = &form.last_wave {
            let mode_tone = if wave.dry_run {
                SignalTone::Info
            } else {
                SignalTone::Success
            };
            let mode_label = if wave.dry_run { "DRY RUN" } else { "LAUNCHED" };
            let submitted_label = if wave.dry_run {
                format!("PLANNED {}", wave.submitted_count)
            } else {
                format!("SUBMITTED {}", wave.submitted_count)
            };
            let skipped_tone = if wave.skipped_count > 0 {
                SignalTone::Warning
            } else {
                SignalTone::Queued
            };
            let summary_strip = row![
                signal_badge(p, mode_tone, mode_label.to_owned()),
                text(format!("WAVE {}", wave.wave_id))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::None),
                signal_badge(p, SignalTone::Success, submitted_label),
                signal_badge(p, skipped_tone, format!("SKIPPED {}", wave.skipped_count)),
                text(format!(
                    "{} · {} · {}",
                    wave.repository, wave.agent_kind, wave.partition
                ))
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let mut receipt_col = column![chip_strip(p, summary_strip)].spacing(6);
            if wave.nodes.is_empty() {
                receipt_col = receipt_col.push(
                    text("No eligible Cairn nodes in wave.")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                );
            } else {
                for (idx, node) in wave.nodes.iter().enumerate() {
                    let mut node_strip = row![
                        text(format!("{:02}", idx + 1))
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None),
                        signal_badge(
                            p,
                            classify_cairn_stage_tone(&node.stage, false),
                            node.stage.to_uppercase(),
                        ),
                        text(&node.change_id)
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::None),
                        text("->")
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center);

                    if let Some(job_id) = node.slurm_job_id.as_deref().filter(|s| !s.is_empty()) {
                        node_strip = node_strip.push(signal_badge(
                            p,
                            SignalTone::Success,
                            format!("JOB {job_id}"),
                        ));
                    } else if let Some(reason) =
                        node.skipped_reason.as_deref().filter(|s| !s.is_empty())
                    {
                        node_strip = node_strip.push(signal_badge(
                            p,
                            SignalTone::Warning,
                            format!("SKIPPED: {reason}"),
                        ));
                    } else if wave.dry_run {
                        node_strip = node_strip.push(signal_badge(
                            p,
                            SignalTone::Info,
                            "DRY-RUN READY".to_owned(),
                        ));
                    } else {
                        node_strip = node_strip.push(signal_badge(
                            p,
                            SignalTone::Queued,
                            "PENDING".to_owned(),
                        ));
                    }

                    if let Some(dep_expr) = node
                        .dependency_expr
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                    {
                        node_strip =
                            node_strip.push(signal_badge(p, SignalTone::Info, dep_expr.to_owned()));
                    } else if !node.depends_on.is_empty() {
                        node_strip = node_strip.push(
                            text(format!("deps: {}", node.depends_on.join(", ")))
                                .font(FONT_MONO)
                                .size(10)
                                .color(p.muted_foreground)
                                .wrapping(text::Wrapping::None),
                        );
                    }

                    receipt_col = receipt_col.push(chip_strip(p, node_strip));
                }
            }

            panel_col = panel_col
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(receipt_col);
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

        let perms = self.caller_permissions();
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
        let mut tab_left = row![
            signal_badge(p, stage_tone, stage_label),
            Space::with_width(6),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for tab_kind in artifact_tabs {
            let active = self.cairn_artifact_tab == tab_kind;
            tab_left = tab_left.push(
                button(
                    text(tab_kind.label())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active))
                .padding([5, 10])
                .on_press(Message::SelectCairnArtifactTab(tab_kind)),
            );
        }
        let inspector_viewers = viewers_for_cairn_change(
            &self.snapshot.presence,
            &detail.repository,
            &detail.change_id,
            self.snapshot.whoami.as_ref(),
        );
        if let Some(viewing_label) = format_viewing_indicator(&inspector_viewers) {
            tab_left = tab_left.push(
                text(viewing_label)
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.info)
                    .wrapping(text::Wrapping::None),
            );
        }
        if !detail.specs.is_empty() {
            tab_left = tab_left.push(
                text(format!("SPECS: {}", detail.specs.join(", ")))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
            );
        }
        let tab_bar = row![
            chip_strip(p, tab_left),
            button(
                text("SAVE ARTIFACT")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([5, 12])
            .on_press_maybe(
                (!detail.archived && perms.can_write_cairn).then_some(Message::SaveCairnArtifact),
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
        let mut tasks_col = column![
            text(format!(
                "TASK PROGRESS CHECKLIST ({} ITEMS)",
                detail.task_items.len()
            ))
            .font(FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground),
        ]
        .spacing(4);
        if detail.task_items.is_empty() {
            tasks_col = tasks_col.push(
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
                tasks_col = tasks_col.push(
                    row![
                        text(mark).font(FONT_MONO_BOLD).size(11).color(mark_color),
                        text(&item.text)
                            .font(FONT_SANS)
                            .size(12)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
        }

        // Dependencies row (depends_on) with + ADD DEP input/button and per-dep × remove button.
        let mut dep_chips = row![].spacing(6).align_y(Alignment::Center);
        if detail.depends_on.is_empty() {
            dep_chips = dep_chips.push(
                text("none")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
            );
        } else {
            for dep in &detail.depends_on {
                dep_chips = dep_chips.push(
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
                            .on_press_maybe(
                                perms.can_write_cairn.then(|| {
                                    Message::RequestMutation(PendingMutation::CairnDepend {
                                        repository: detail.repository.clone(),
                                        change_id: detail.change_id.clone(),
                                        dependency: dep.clone(),
                                        action: "remove".to_owned(),
                                    })
                                })
                            ),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([3, 7])
                    .style(theme::table_head_style(p)),
                );
            }
        }
        let deps_row = column![
            row![
                text("DEPENDENCIES:")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                chip_strip(p, dep_chips),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill),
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
                .on_press_maybe(perms.can_write_cairn.then_some(Message::AddCairnDependency)),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(6)
        .width(Length::Fill);

        // Live Gate Validation box.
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
                    .on_press(Message::ValidateCairnNow(
                        detail.repository.clone(),
                        detail.change_id.clone(),
                    )),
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
            row![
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
                .on_press(Message::ToggleCairnPromoteInteractive),
                horizontal_space(),
                button(
                    text("PROMOTE TO WORK QUEUE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(p))
                .padding([5, 12])
                .on_press_maybe(
                    (!detail.archived && perms.can_write_cairn)
                        .then_some(Message::SubmitCairnPromote),
                ),
                button(
                    text("ARCHIVE CHANGE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::danger_button_style(p))
                .padding([5, 11])
                .on_press_maybe((!detail.archived && perms.can_write_cairn).then(|| {
                    Message::RequestMutation(PendingMutation::CairnArchive {
                        repository: detail.repository.clone(),
                        change_id: detail.change_id.clone(),
                        reason: Some(DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
                    })
                })),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(8)
        .width(Length::Fill);

        body = body.push(
            container(
                column![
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
                    horizontal_rule(1).style(theme::hairline_rule_style(p)),
                    promote_row,
                ]
                .spacing(10),
            )
            .padding(14)
            .width(Length::Fill),
        );

        container(body)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }
}
