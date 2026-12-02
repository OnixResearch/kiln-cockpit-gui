//! Selected node metadata inputs, quick port wiring chips, and incident edge list.

pub(super) fn build_node_section<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let ed = &app.graph_editor;
    let mut node_sec = iced::widget::column![
        crate::views::panel_header(
            p,
            "NODE INSPECTOR",
            ed.selected_node()
                .map_or_else(|| "NONE SELECTED".to_owned(), |id| id.to_string()),
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ]
    .width(iced::Length::Fill);

    if let Some(node_id) = ed.selected_node()
        && let Some(node) = ed.graph().node(node_id)
    {
        let mut content = build_metadata_fields(ed, p, node_id, node);
        if ed.domain == crate::blueprint::EditorDomain::Lattice {
            content = content.push(build_lattice_fields(ed, p, node_id));
        }
        if !node.output_ports.is_empty() || !node.input_ports.is_empty() {
            content = content
                .push(
                    iced::widget::text("PORTS (CLICK OUT THEN IN TO WIRE)")
                        .font(crate::views::FONT_MONO)
                        .size(9)
                        .color(p.muted_foreground),
                )
                .push(build_port_wiring_chips(ed, p, node));
        }
        content = content.push(build_incident_edges(ed, p, node_id));
        node_sec = node_sec.push(iced::widget::container(content).padding([10, 12]));
    } else {
        node_sec = node_sec.push(
            iced::widget::container(
                iced::widget::text(
                    "Click any node on the canvas to inspect or edit its title, command/spec, and wires.",
                )
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            )
            .padding([10, 12]),
        );
    }

    node_sec.into()
}

fn build_node_header_actions<'a>(
    p: crate::theme::KilnPalette,
    badge_label: &str,
    kind_label: &str,
) -> iced::Element<'a, crate::shell::Message> {
    crate::views::wrap_row(vec![
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            format!("{badge_label} · {kind_label}"),
        ),
        iced::widget::button(
            iced::widget::text("SNAP")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 7])
        .on_press(crate::shell::Message::EditorSnapSelectedNode)
        .into(),
        iced::widget::button(
            iced::widget::text("DELETE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::danger_button_style(p))
        .padding([4, 8])
        .on_press(crate::shell::Message::EditorDeleteSelected)
        .into(),
    ])
    .spacing(6.0)
    .line_spacing(4.0)
    .into()
}

fn build_metadata_fields<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
    node_id: rat_nodegraph::model::NodeId,
    node: &'a rat_nodegraph::model::Node,
) -> iced::widget::Column<'a, crate::shell::Message> {
    let meta = ed.meta(node_id);
    let kind_label = meta.map_or("Node", |m| m.kind.label());
    let badge_label = meta.map_or("NOD", |m| m.kind.badge());
    let slug_val = meta.map_or("", |m| m.slug.as_str());
    let detail_val = meta.map_or("", |m| m.detail.as_str());
    let detail_heading = if ed.domain == crate::blueprint::EditorDomain::Lattice {
        "COMMAND / SPEC BODY"
    } else {
        "SPECIFICATION / TASK BODY"
    };

    iced::widget::column![
        build_node_header_actions(p, badge_label, kind_label),
        iced::widget::text("TITLE")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
        iced::widget::text_input("Node title…", &node.label)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::EditorSelectedTitleChanged)
            .padding([5, 8])
            .size(11),
        iced::widget::text("DETERMINISTIC ID (SLUG)")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
        iced::widget::text_input("step-id…", slug_val)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::EditorSelectedSlugChanged)
            .padding([5, 8])
            .size(11),
        iced::widget::text(detail_heading)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
        iced::widget::text_input("Command or specification…", detail_val)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::EditorSelectedDetailChanged)
            .padding([5, 8])
            .size(11),
    ]
    .spacing(5)
}

fn build_lattice_fields<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
    node_id: rat_nodegraph::model::NodeId,
) -> iced::Element<'a, crate::shell::Message> {
    let meta = ed.meta(node_id);
    let profile_val = meta.map_or("", |m| m.profile.as_str());
    let timeout_str = meta
        .filter(|m| m.timeout_ms > 0)
        .map_or_else(String::new, |m| m.timeout_ms.to_string());

    iced::widget::row![
        iced::widget::column![
            iced::widget::text("PROFILE")
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground),
            iced::widget::text_input("profile", profile_val)
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::EditorSelectedProfileChanged)
                .padding([4, 7])
                .size(11),
        ]
        .spacing(3)
        .width(iced::Length::FillPortion(1)),
        iced::widget::column![
            iced::widget::text("TIMEOUT (MS)")
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground),
            iced::widget::text_input("300000", &timeout_str)
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::EditorSelectedTimeoutChanged)
                .padding([4, 7])
                .size(11),
        ]
        .spacing(3)
        .width(iced::Length::FillPortion(1)),
    ]
    .spacing(6)
    .into()
}

fn build_port_wiring_chips<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
    node: &'a rat_nodegraph::model::Node,
) -> iced::Element<'a, crate::shell::Message> {
    let cap = node.output_ports.len() + node.input_ports.len() + 1;
    let mut port_items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(cap);
    for port in &node.output_ports {
        let is_active = ed.wiring_source() == Some(port.id);
        port_items.push(
            iced::widget::button(
                iced::widget::text(format!("OUT:{}", port.label))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([3, 6])
            .on_press(crate::shell::Message::EditorStartWiring(port.id))
            .into(),
        );
    }
    if ed.wiring_source().is_some() {
        for port in &node.input_ports {
            port_items.push(
                iced::widget::button(
                    iced::widget::text(format!("->IN:{}", port.label))
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(9)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::primary_button_style(p))
                .padding([3, 6])
                .on_press(crate::shell::Message::EditorCommitWiring(port.id))
                .into(),
            );
        }
        port_items.push(
            iced::widget::button(
                iced::widget::text("CANCEL WIRE")
                    .font(crate::views::FONT_MONO)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::ghost_button_style(p))
            .padding([3, 6])
            .on_press(crate::shell::Message::EditorCancelWiring)
            .into(),
        );
    }
    crate::views::wrap_row(port_items)
        .spacing(4.0)
        .line_spacing(4.0)
        .into()
}

fn build_incident_edges<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
    node_id: rat_nodegraph::model::NodeId,
) -> iced::Element<'a, crate::shell::Message> {
    let incident = crate::blueprint::describe_incident_edges(ed.graph(), node_id);
    let mut edge_col = iced::widget::column![
        iced::widget::text(format!("EDGES ({})", incident.len()))
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground),
    ]
    .spacing(5);

    if incident.is_empty() {
        edge_col = edge_col.push(
            iced::widget::text("No incoming or outgoing wires.")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
        );
        return edge_col.into();
    }

    for (is_out, edge_id, peer_label, port_desc) in incident {
        let dir_tag = if is_out { "OUT ->" } else { "IN <-" };
        edge_col = edge_col.push(
            iced::widget::row![
                iced::widget::text(format!("{dir_tag} {peer_label} ({port_desc})"))
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
                iced::widget::button(
                    iced::widget::text("UNWIRE")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(9)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::danger_button_style(p))
                .padding([2, 6])
                .on_press(crate::shell::Message::EditorDisconnectEdge(edge_id)),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .width(iced::Length::Fill),
        );
    }
    edge_col.into()
}
