//! Undo/redo bounded stack, wiring session, layout toggle, and domain switch tests.

#[test]
fn undo_redo_bounded_stack_and_editing_operations() {
    let mut ed = super::super::store::GraphEditorState::new_cairn_template();
    let initial_nodes = ed.graph().node_count();
    assert!(!ed.can_undo());
    assert!(!ed.can_redo());

    let added = ed.add_node(
        super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::defs::pkg::CairnNodeKind::Task,
        ),
        "Extra Task",
        "Do extra verification",
    );
    assert_eq!(ed.graph().node_count(), initial_nodes + 1);
    assert!(ed.can_undo());

    assert!(
        ed.update_node_properties(added, "Renamed Task", "Updated detail")
            .is_ok()
    );
    assert_eq!(
        ed.graph().node(added).map(|n| n.label.as_str()),
        Some("Renamed Task")
    );

    assert!(ed.move_node(added, 420, 260).is_ok());
    assert_eq!(ed.graph().node(added).map(|n| (n.x, n.y)), Some((420, 260)));

    assert!(ed.undo());
    assert_ne!(ed.graph().node(added).map(|n| (n.x, n.y)), Some((420, 260)));
    assert!(ed.undo());
    assert_eq!(
        ed.graph().node(added).map(|n| n.label.as_str()),
        Some("Extra Task")
    );
    assert!(ed.undo());
    assert_eq!(ed.graph().node_count(), initial_nodes);
    assert!(!ed.can_undo());

    assert!(ed.redo());
    assert!(ed.redo());
    assert!(ed.redo());
    assert_eq!(ed.graph().node(added).map(|n| (n.x, n.y)), Some((420, 260)));
    assert!(!ed.can_redo());

    for i in 0..(super::super::defs::limits::MAX_UNDO_DEPTH + 10) {
        assert!(ed.move_node(added, i as i32 * 10, 100).is_ok());
    }
    assert_eq!(ed.undo_depth(), super::super::defs::limits::MAX_UNDO_DEPTH);
}

#[test]
fn semantic_wiring_session_and_delete_selected_and_disconnect() -> Result<(), String> {
    let mut ed = super::super::store::GraphEditorState::empty(
        super::super::defs::modes::EditorDomain::Cairn,
        "wire-session",
    );
    let prop = ed.add_node(
        super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::defs::pkg::CairnNodeKind::Proposal,
        ),
        "Proposal",
        "Why",
    );
    let design = ed.add_node(
        super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::defs::pkg::CairnNodeKind::Design,
        ),
        "Design",
        "How",
    );
    let src = ed
        .graph()
        .node(prop)
        .and_then(|n| n.output_ports.first())
        .map(|p| p.id)
        .ok_or_else(|| "missing proposal output port".to_owned())?;
    let tgt = ed
        .graph()
        .node(design)
        .and_then(|n| n.input_ports.first())
        .map(|p| p.id)
        .ok_or_else(|| "missing design input port".to_owned())?;

    assert!(ed.start_wiring(tgt).is_err());
    assert!(ed.wiring_source().is_none());

    assert!(ed.start_wiring(src).is_ok());
    assert_eq!(ed.wiring_source(), Some(src));
    let edge_id = ed.commit_wiring(tgt).map_err(|e| e.to_string())?;
    assert!(ed.wiring_source().is_none());
    assert_eq!(ed.graph().edge_count(), 1);

    assert!(ed.disconnect_edge(edge_id).is_ok());
    assert_eq!(ed.graph().edge_count(), 0);

    ed.select_node(design, false);
    assert!(ed.delete_selected());
    assert_eq!(ed.graph().node_count(), 1);
    Ok(())
}

#[test]
fn toggle_layout_direction_undo_restores_previous_direction_and_domain_export_formats() {
    let mut ed = super::super::store::GraphEditorState::new(
        super::super::defs::modes::EditorDomain::Lattice,
    );
    assert_eq!(
        ed.layout_direction,
        rat_nodegraph::layout::LayoutDirection::LeftToRight
    );
    ed.toggle_layout_direction();
    assert_eq!(
        ed.layout_direction,
        rat_nodegraph::layout::LayoutDirection::TopToBottom
    );
    let visible_tb = ed
        .graph()
        .nodes()
        .filter(|node| {
            let (sx, sy) = ed.world_to_screen(node.x as f32, node.y as f32);
            let w = super::super::defs::limits::NODE_CARD_WIDTH * ed.zoom;
            let h = super::super::geom::node_card_height(node) * ed.zoom;
            sx >= -1.0
                && sx + w <= crate::views::editor::DEFAULT_FIT_WIDTH + 1.0
                && sy >= -1.0
                && sy + h <= crate::views::editor::DEFAULT_FIT_HEIGHT + 1.0
        })
        .count();
    assert_eq!(
        visible_tb,
        ed.graph().node_count(),
        "TopToBottom toggle_layout_direction must refit all starter nodes inside DEFAULT_FIT viewport"
    );
    assert!(ed.undo());
    assert_eq!(
        ed.layout_direction,
        rat_nodegraph::layout::LayoutDirection::LeftToRight
    );
    assert!(ed.redo());
    assert_eq!(
        ed.layout_direction,
        rat_nodegraph::layout::LayoutDirection::TopToBottom
    );

    assert_eq!(
        super::super::defs::modes::ExportFormat::for_domain(
            super::super::defs::modes::EditorDomain::Lattice
        ),
        [
            super::super::defs::modes::ExportFormat::Json,
            super::super::defs::modes::ExportFormat::Nickel
        ]
    );
    assert_eq!(
        super::super::defs::modes::ExportFormat::for_domain(
            super::super::defs::modes::EditorDomain::Cairn
        ),
        [
            super::super::defs::modes::ExportFormat::Json,
            super::super::defs::modes::ExportFormat::Markdown
        ]
    );
    assert_eq!(
        super::super::defs::modes::ExportFormat::Markdown
            .normalize_for_domain(super::super::defs::modes::EditorDomain::Lattice),
        super::super::defs::modes::ExportFormat::Nickel
    );
    assert_eq!(
        super::super::defs::modes::ExportFormat::Nickel
            .normalize_for_domain(super::super::defs::modes::EditorDomain::Cairn),
        super::super::defs::modes::ExportFormat::Markdown
    );
}

#[test]
fn domain_switch_cancels_wiring_and_undo_restores_export_format() -> Result<(), String> {
    let mut ed = super::super::store::GraphEditorState::new(
        super::super::defs::modes::EditorDomain::Lattice,
    );
    ed.export_format = super::super::defs::modes::ExportFormat::Nickel;
    let first_out = ed
        .graph()
        .nodes()
        .find_map(|n| n.output_ports.first().map(|p| p.id))
        .ok_or_else(|| "missing output port in lattice template".to_owned())?;
    assert!(ed.start_wiring(first_out).is_ok());
    assert_eq!(ed.wiring_source(), Some(first_out));

    ed.switch_domain(super::super::defs::modes::EditorDomain::Cairn);
    assert_eq!(ed.domain, super::super::defs::modes::EditorDomain::Cairn);
    assert_eq!(
        ed.export_format,
        super::super::defs::modes::ExportFormat::Markdown
    );
    assert!(ed.wiring_source().is_none());

    assert!(ed.undo());
    assert_eq!(ed.domain, super::super::defs::modes::EditorDomain::Lattice);
    assert_eq!(
        ed.export_format,
        super::super::defs::modes::ExportFormat::Nickel
    );
    assert!(ed.wiring_source().is_none());

    assert!(ed.redo());
    assert_eq!(ed.domain, super::super::defs::modes::EditorDomain::Cairn);
    assert_eq!(
        ed.export_format,
        super::super::defs::modes::ExportFormat::Markdown
    );
    Ok(())
}
