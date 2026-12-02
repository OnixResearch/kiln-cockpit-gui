//! Partition, repository, root-change, and agent chip rows for Slurm DAG dispatch.

pub(in crate::views::cairn) fn partition_choices(app: &crate::shell::CockpitApp) -> Vec<String> {
    if let Some(slurm) = &app.snapshot.slurm_status
        && !slurm.allowed_partitions.is_empty()
    {
        return slurm.allowed_partitions.clone();
    }
    let extra_len = app
        .snapshot
        .slurm_status
        .as_ref()
        .map_or(0, |s| s.partitions.len());
    let mut partitions: Vec<String> =
        Vec::with_capacity(crate::core::SLURM_CAIRN_DAG_PARTITIONS.len() + extra_len);
    for part in crate::core::SLURM_CAIRN_DAG_PARTITIONS {
        partitions.push((*part).to_owned());
    }
    if let Some(slurm) = &app.snapshot.slurm_status {
        for part in &slurm.partitions {
            let is_down = part.state.eq_ignore_ascii_case("down");
            let is_present = partitions
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&part.name));
            if !is_down && !is_present {
                partitions.push(part.name.clone());
            }
        }
    }
    partitions
}

pub(super) fn repo_chips(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.slurm_cairn_dag_form;
    let candidate_repos = crate::core::slurm_cairn_dag_candidate_repos(
        &app.snapshot.projects,
        &app.snapshot.cairn_changes,
    );
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(candidate_repos.len().max(1));
    if candidate_repos.is_empty() {
        items.push(
            iced::widget::text("no enrolled repos")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
    } else {
        for repo in candidate_repos {
            let is_active = form.repository.trim().eq_ignore_ascii_case(&repo);
            let short_repo = repo.rsplit('/').next().unwrap_or(&repo).to_owned();
            let font = if is_active {
                crate::views::FONT_MONO_BOLD
            } else {
                crate::views::FONT_MONO
            };
            items.push(
                iced::widget::button(
                    iced::widget::text(short_repo)
                        .font(font)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::action_button_style(p, is_active))
                .padding([4, 8])
                .on_press(crate::shell::Message::SlurmCairnDagRepoSelected(repo))
                .into(),
            );
        }
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}

fn collect_shown_roots(app: &crate::shell::CockpitApp) -> (Vec<String>, usize) {
    let form = &app.slurm_cairn_dag_form;
    let candidates = crate::core::slurm_cairn_dag_candidate_changes(
        &app.snapshot.cairn_changes,
        form.repository.trim(),
    );
    let total = candidates.len();
    let max_chips = crate::core::MAX_SLURM_DAG_ROOT_CHIPS;
    let mut shown: Vec<String> = Vec::with_capacity(max_chips);
    if let Some(selected) = form
        .root_change_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        shown.push(selected.to_owned());
    }
    for cid in candidates {
        if shown.len() >= max_chips {
            break;
        }
        if !shown.iter().any(|existing| existing == &cid) {
            shown.push(cid);
        }
    }
    let hidden = total.saturating_sub(shown.len());
    (shown, hidden)
}

pub(super) fn root_chips(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.slurm_cairn_dag_form;
    let (shown_roots, hidden_roots) = collect_shown_roots(app);
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(shown_roots.len() + 2);
    items.push(
        iced::widget::button(
            iced::widget::text("ALL READY")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            form.root_change_id.is_none(),
        ))
        .padding([4, 8])
        .on_press(crate::shell::Message::SlurmCairnDagRootSelected(None))
        .into(),
    );
    for cid in shown_roots {
        let is_active = form.root_change_id.as_deref() == Some(cid.as_str());
        let font = if is_active {
            crate::views::FONT_MONO_BOLD
        } else {
            crate::views::FONT_MONO
        };
        items.push(
            iced::widget::button(
                iced::widget::text(cid.clone())
                    .font(font)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([4, 8])
            .on_press(crate::shell::Message::SlurmCairnDagRootSelected(Some(cid)))
            .into(),
        );
    }
    if hidden_roots > 0 {
        items.push(
            iced::widget::text(format!(
                "+{hidden_roots} more (type root ID or click SLURM DAG on card)"
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
        );
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}

pub(super) fn config_chips(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.slurm_cairn_dag_form;
    let partitions = partition_choices(app);
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> =
        Vec::with_capacity(crate::core::SLURM_CAIRN_DAG_AGENTS.len() + partitions.len() + 2);
    items.push(
        iced::widget::text("AGENT:")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    for agent in crate::core::SLURM_CAIRN_DAG_AGENTS {
        let is_active = form.agent_kind.trim().eq_ignore_ascii_case(agent);
        items.push(
            iced::widget::button(
                iced::widget::text(agent.to_ascii_uppercase())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([4, 9])
            .on_press(crate::shell::Message::SlurmCairnDagAgentSelected(
                (*agent).to_owned(),
            ))
            .into(),
        );
    }
    items.push(
        iced::widget::text("PARTITION:")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    for part in partitions {
        let is_active = form.partition.trim().eq_ignore_ascii_case(&part);
        items.push(
            iced::widget::button(
                iced::widget::text(part.to_ascii_uppercase())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([4, 9])
            .on_press(crate::shell::Message::SlurmCairnDagPartitionSelected(part))
            .into(),
        );
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}
