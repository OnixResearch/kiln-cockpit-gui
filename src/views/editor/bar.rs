//! Top controls panel: domain switcher, layout/zoom/history controls, and status banner.

pub(super) fn build_controls_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    err_count: usize,
    warn_count: usize,
) -> iced::Element<'a, crate::shell::Message> {
    let ed = &app.graph_editor;
    let mut left_items = build_domain_and_layout_buttons(ed, p);
    left_items.extend(build_zoom_buttons(ed, p));
    left_items.extend(build_history_buttons(ed, p));
    if let Some(repo) = loadable_cairn_repo(app) {
        let label = format!(
            "LOAD CAIRN PROJECT ({})",
            super::graph::style::clip_text(&repo, 18)
        );
        left_items.push(
            iced::widget::button(mono_label(label, true))
                .style(crate::theme::secondary_button_style(p))
                .padding([6, 10])
                .on_press(crate::shell::Message::EditorLoadCairnProject(repo))
                .into(),
        );
    }

    let top_row = iced::widget::row![
        crate::views::wrap_row(left_items)
            .spacing(6.0)
            .line_spacing(6.0),
        super::palette::build_export_toggles(ed, p),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    let adder_row = super::palette::build_node_adder_strip(ed, p, err_count, warn_count);
    let mut col = iced::widget::column![top_row, adder_row].spacing(8);
    if let Some(notice) = build_status_notice(ed, p) {
        col = col.push(notice);
    }

    iced::widget::container(col)
        .padding([10, 12])
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

pub(super) fn build_preset_buttons<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(4);
    items.push(
        iced::widget::text("PRESETS")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    for preset in crate::blueprint::LatticePreset::ALL {
        let is_active = ed.domain == crate::blueprint::EditorDomain::Lattice
            && ed.workflow_name == preset.workflow_id();
        items.push(
            iced::widget::button(mono_label(preset.button_label(), true))
                .style(crate::theme::action_button_style(p, is_active))
                .padding([5, 8])
                .on_press(crate::shell::Message::EditorLoadCairnProject(
                    preset.loader_key().to_owned(),
                ))
                .into(),
        );
    }
    items
}

fn mono_label<'a>(label: impl Into<String>, is_bold: bool) -> iced::widget::Text<'a> {
    iced::widget::text(label.into())
        .font(if is_bold {
            crate::views::FONT_MONO_BOLD
        } else {
            crate::views::FONT_MONO
        })
        .size(10)
        .wrapping(iced::widget::text::Wrapping::None)
}

fn build_status_notice<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) -> Option<iced::Element<'a, crate::shell::Message>> {
    if let Some(err) = &ed.last_error {
        return Some(
            iced::widget::container(
                iced::widget::text(format!("VALIDATION NOTICE: {err}"))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.danger),
            )
            .padding([5, 10])
            .width(iced::Length::Fill)
            .style(crate::theme::error_banner_style(p))
            .into(),
        );
    }
    ed.last_status.as_ref().map(|status| {
        iced::widget::text(status)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .into()
    })
}

fn build_domain_and_layout_buttons<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    let dir_label = match ed.layout_direction {
        rat_nodegraph::layout::LayoutDirection::LeftToRight => "DIR: L->R",
        rat_nodegraph::layout::LayoutDirection::TopToBottom => "DIR: T->B",
    };
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(12);
    items.extend([
        iced::widget::button(mono_label("LATTICE WORKFLOW", true))
            .style(crate::theme::action_button_style(
                p,
                ed.domain == crate::blueprint::EditorDomain::Lattice,
            ))
            .padding([6, 10])
            .on_press(crate::shell::Message::EditorSwitchDomain(
                crate::blueprint::EditorDomain::Lattice,
            ))
            .into(),
        iced::widget::button(mono_label("CAIRN PACKAGE", true))
            .style(crate::theme::action_button_style(
                p,
                ed.domain == crate::blueprint::EditorDomain::Cairn,
            ))
            .padding([6, 10])
            .on_press(crate::shell::Message::EditorSwitchDomain(
                crate::blueprint::EditorDomain::Cairn,
            ))
            .into(),
        iced::widget::button(mono_label("AUTO-LAYOUT", true))
            .style(crate::theme::primary_button_style(p))
            .padding([6, 10])
            .on_press(crate::shell::Message::EditorAutoLayout)
            .into(),
        iced::widget::button(mono_label(dir_label, false))
            .style(crate::theme::secondary_button_style(p))
            .padding([6, 8])
            .on_press(crate::shell::Message::EditorToggleLayoutDirection)
            .into(),
        iced::widget::button(mono_label("FIT VIEW", true))
            .style(crate::theme::secondary_button_style(p))
            .padding([6, 9])
            .on_press(crate::shell::Message::EditorFitView(
                super::graph::style::DEFAULT_FIT_WIDTH,
                super::graph::style::DEFAULT_FIT_HEIGHT,
            ))
            .into(),
    ]);
    items
}

fn build_zoom_buttons<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) -> [iced::Element<'a, crate::shell::Message>; 3] {
    [
        iced::widget::button(mono_label("-", true))
            .style(crate::theme::ghost_button_style(p))
            .padding([6, 8])
            .on_press(crate::shell::Message::EditorZoomDelta(
                -crate::blueprint::ZOOM_STEP,
            ))
            .into(),
        iced::widget::button(mono_label(format!("{:.0}%", ed.zoom * 100.0), false))
            .style(crate::theme::ghost_button_style(p))
            .padding([6, 7])
            .on_press(crate::shell::Message::EditorZoomSet(1.0))
            .into(),
        iced::widget::button(mono_label("+", true))
            .style(crate::theme::ghost_button_style(p))
            .padding([6, 8])
            .on_press(crate::shell::Message::EditorZoomDelta(
                crate::blueprint::ZOOM_STEP,
            ))
            .into(),
    ]
}

fn build_history_buttons<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) -> [iced::Element<'a, crate::shell::Message>; 3] {
    [
        iced::widget::button(mono_label("UNDO", true))
            .style(crate::theme::secondary_button_style(p))
            .padding([6, 9])
            .on_press_maybe(ed.can_undo().then_some(crate::shell::Message::EditorUndo))
            .into(),
        iced::widget::button(mono_label("REDO", true))
            .style(crate::theme::secondary_button_style(p))
            .padding([6, 9])
            .on_press_maybe(ed.can_redo().then_some(crate::shell::Message::EditorRedo))
            .into(),
        iced::widget::button(mono_label("DELETE", true))
            .style(crate::theme::danger_button_style(p))
            .padding([6, 9])
            .on_press_maybe(
                (ed.selected_node().is_some() || ed.selected_edge().is_some())
                    .then_some(crate::shell::Message::EditorDeleteSelected),
            )
            .into(),
    ]
}

fn loadable_cairn_repo(app: &crate::shell::CockpitApp) -> Option<String> {
    app.cairn_repo_filter
        .clone()
        .or_else(|| {
            app.snapshot
                .projects
                .first()
                .map(|pr| pr.repository.clone())
        })
        .or_else(|| {
            app.snapshot
                .cairn_changes
                .first()
                .map(|ch| ch.repository.clone())
        })
}
