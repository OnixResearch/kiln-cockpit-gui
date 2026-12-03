//! Inspector artifact tab switcher, presence indicator, save/close controls, and editor.

fn tab_chips<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> iced::Element<'a, crate::shell::Message> {
    let stage_tone = crate::core::classify_cairn_stage_tone(&detail.stage, detail.archived);
    let stage_label = if detail.archived {
        "ARCHIVED".to_owned()
    } else {
        detail.stage.to_uppercase()
    };
    let artifact_tabs = [
        crate::core::CairnArtifactTab::Proposal,
        crate::core::CairnArtifactTab::Design,
        crate::core::CairnArtifactTab::Tasks,
    ];
    let mut left_items: Vec<iced::Element<'a, crate::shell::Message>> =
        Vec::with_capacity(artifact_tabs.len() + 4);
    left_items.push(crate::views::chrome::copy_chip(
        p,
        detail.change_id.clone(),
        detail.change_id.clone(),
    ));
    left_items.push(crate::views::signal_badge(p, stage_tone, stage_label));
    for tab_kind in artifact_tabs {
        let is_active = app.cairn_artifact_tab == tab_kind;
        left_items.push(
            iced::widget::button(
                iced::widget::text(tab_kind.label())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([5, 10])
            .on_press(crate::shell::Message::SelectCairnArtifactTab(tab_kind))
            .into(),
        );
    }
    let viewers = crate::core::viewers_for_cairn_change(
        &app.snapshot.presence,
        &detail.repository,
        &detail.change_id,
        app.snapshot.whoami.as_ref(),
    );
    if let Some(viewing_label) = crate::core::format_viewing_indicator(&viewers) {
        left_items.push(
            iced::widget::text(viewing_label)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.info)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
    }
    if !detail.specs.is_empty() {
        left_items.push(
            iced::widget::text(format!("SPECS: {}", detail.specs.join(", ")))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into(),
        );
    }
    crate::views::wrap_row(left_items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

pub(super) fn render_header<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> iced::Element<'a, crate::shell::Message> {
    let can_save = app.prove_cairn_artifact_save().is_ok();
    let actions = iced::widget::row![
        iced::widget::button(
            iced::widget::text("SAVE ARTIFACT")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 12])
        .on_press_maybe(can_save.then_some(crate::shell::Message::SaveCairnArtifact)),
        iced::widget::button(
            iced::widget::text("CLOSE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 10])
        .on_press(crate::shell::Message::CloseCairnInspector),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    crate::views::wrap_row(vec![tab_chips(app, p, detail), actions.into()])
        .spacing(8.0)
        .line_spacing(6.0)
        .justify_between(true)
        .into()
}

pub(super) fn artifact_editor(
    app: &crate::shell::CockpitApp,
) -> iced::Element<'_, crate::shell::Message> {
    iced::widget::text_editor(&app.cairn_artifact_editor)
        .on_action(crate::shell::Message::CairnArtifactEdited)
        .style(crate::theme::editor_style())
        .font(crate::views::FONT_MONO)
        .height(iced::Length::Fixed(240.0))
        .into()
}
