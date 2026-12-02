//! Direct 1-click Slurm coding agent dispatch panel inside the Cairn inspector.

fn option_chips(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let slurm_form = &app.slurm_cairn_dag_form;
    let partitions = super::super::launch::selectors::partition_choices(app);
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
        let is_active = slurm_form.agent_kind.trim().eq_ignore_ascii_case(agent);
        items.push(
            iced::widget::button(
                iced::widget::text(agent.to_ascii_uppercase())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([4, 8])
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
        let is_active = slurm_form.partition.trim().eq_ignore_ascii_case(&part);
        items.push(
            iced::widget::button(
                iced::widget::text(part.to_ascii_uppercase())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([4, 8])
            .on_press(crate::shell::Message::SlurmCairnDagPartitionSelected(part))
            .into(),
        );
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn dispatch_buttons<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> [iced::Element<'a, crate::shell::Message>; 2] {
    let can_preview = !detail.archived
        && !app.slurm_cairn_dag_inflight
        && app
            .prove_slurm_cairn_dag_plan_for(&detail.repository, Some(&detail.change_id))
            .is_ok();
    let can_launch = !detail.archived
        && !app.slurm_cairn_dag_inflight
        && app
            .prove_slurm_cairn_dag_launch_for(&detail.repository, Some(&detail.change_id))
            .is_ok();
    let preview_label = if app.slurm_cairn_dag_inflight {
        "PREVIEWING…"
    } else {
        "PREVIEW SLURM DAG"
    };
    [
        iced::widget::button(
            iced::widget::text(preview_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 11])
        .on_press_maybe(
            can_preview.then(|| crate::shell::Message::RunSlurmCairnDagForChange {
                repository: detail.repository.clone(),
                change_id: detail.change_id.clone(),
                dry_run: true,
            }),
        )
        .into(),
        iced::widget::button(
            iced::widget::text("LAUNCH ON SLURM")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 12])
        .on_press_maybe(
            can_launch.then(|| crate::shell::Message::RunSlurmCairnDagForChange {
                repository: detail.repository.clone(),
                change_id: detail.change_id.clone(),
                dry_run: false,
            }),
        )
        .into(),
    ]
}

fn action_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> iced::Element<'a, crate::shell::Message> {
    let [preview_btn, launch_btn] = dispatch_buttons(app, p, detail);
    crate::views::wrap_row(vec![
        iced::widget::text("CPUS:")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
        iced::widget::text_input("4", &app.slurm_cairn_dag_form.cpus)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::SlurmCairnDagCpusChanged)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::Fixed(56.0))
            .into(),
        preview_btn,
        launch_btn,
    ])
    .spacing(8.0)
    .line_spacing(6.0)
    .into()
}

pub(super) fn render_section<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> iced::Element<'a, crate::shell::Message> {
    let mut section_col = iced::widget::column![
        crate::views::wrap_row(vec![
            iced::widget::text("LAUNCH CODING AGENT ON SLURM")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
            iced::widget::text(format!("ROOT: {}", detail.change_id))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(8.0)
        .line_spacing(4.0)
        .justify_between(true),
        option_chips(app, p),
        action_row(app, p, detail),
    ]
    .spacing(8);

    if let Some(wave) = app.slurm_cairn_dag_form.last_wave.as_ref().filter(|w| {
        w.repository.eq_ignore_ascii_case(&detail.repository)
            && w.nodes
                .iter()
                .any(|n| n.change_id.eq_ignore_ascii_case(&detail.change_id))
    }) {
        section_col = section_col
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(super::super::launch::receipt::render_wave(p, wave));
    }

    iced::widget::container(section_col)
        .padding([10, 12])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}
