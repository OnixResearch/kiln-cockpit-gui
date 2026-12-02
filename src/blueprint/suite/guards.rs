//! Edge-case tests for mid-wire moves, duplicate edges, slugs, escaping, focus, and deletions.

fn build_all_lattice_kinds_graph() -> (
    super::super::store::GraphEditorState,
    Vec<rat_nodegraph::model::NodeId>,
) {
    let mut ed = super::super::store::GraphEditorState::empty(
        super::super::defs::modes::EditorDomain::Lattice,
        "edge-cases",
    );
    let mut ids = Vec::with_capacity(super::super::defs::ci::LatticeNodeKind::ALL.len());
    for kind in super::super::defs::ci::LatticeNodeKind::ALL {
        let id = ed.add_node(
            super::super::defs::pkg::EditorNodeKind::Lattice(kind),
            format!("Node {}", kind.label()),
            kind.default_detail(),
        );
        ids.push(id);
    }
    (ed, ids)
}

#[test]
fn wiring_move_commit_duplicate_edge_and_slug_validation() -> Result<(), String> {
    let (mut ed, ids) = build_all_lattice_kinds_graph();
    assert_eq!(ids.len(), 7);

    let a = ids
        .first()
        .copied()
        .ok_or_else(|| "missing first node".to_owned())?;
    let b = ids
        .get(1)
        .copied()
        .ok_or_else(|| "missing second node".to_owned())?;
    let a_out = ed
        .graph()
        .node(a)
        .and_then(|n| n.output_ports.first())
        .map(|p| p.id)
        .ok_or_else(|| "missing output port".to_owned())?;
    let b_in = ed
        .graph()
        .node(b)
        .and_then(|n| n.input_ports.first())
        .map(|p| p.id)
        .ok_or_else(|| "missing input port".to_owned())?;

    assert!(ed.start_wiring(a_out).is_ok());
    assert!(ed.move_node_live(b, 500, 320).is_ok());
    let _edge = ed.commit_wiring(b_in).map_err(|e| e.to_string())?;
    assert!(ed.wiring_source().is_none());
    assert_eq!(ed.graph().edge_count(), 1);

    assert!(ed.connect_ports(a_out, b_in).is_ok());
    assert_eq!(ed.graph().edge_count(), 1);
    assert!(
        ed.last_error
            .as_deref()
            .is_some_and(|e| e.contains("already exists"))
    );

    assert!(
        ed.update_node_metadata(b, "bad slug/name", "nix-local", 1_000)
            .is_ok()
    );
    assert!(
        ed.validate()
            .iter()
            .any(|d| d.code == "node.invalid_id" && d.node_id == Some(b))
    );
    assert!(
        ed.update_node_metadata(b, "   ", "nix-local", 1_000)
            .is_ok()
    );
    assert!(
        ed.validate()
            .iter()
            .any(|d| d.code == "node.empty_id" && d.node_id == Some(b))
    );
    Ok(())
}

#[test]
fn nickel_escape_and_focus_center() -> Result<(), String> {
    let (mut ed, ids) = build_all_lattice_kinds_graph();
    let b = ids
        .get(1)
        .copied()
        .ok_or_else(|| "missing second node".to_owned())?;

    assert!(
        ed.update_node_properties(b, "Build %{var}", "echo \"%{HOME}\"")
            .is_ok()
    );
    let ncl = ed.export_lattice_nickel();
    assert!(ncl.contains("\\%{var}"));
    assert!(ncl.contains("\\\"\\%{HOME}\\\""));

    ed.set_zoom(0.5);
    ed.pan_by(-999.0, 777.0);
    assert!(ed.focus_and_center_node(b, 800.0, 500.0));
    assert_eq!(ed.selected_node(), Some(b));
    assert!(ed.zoom >= 0.75);
    let nb = ed
        .graph()
        .node(b)
        .ok_or_else(|| "missing focused node".to_owned())?;
    let (sx, sy) = ed.world_to_screen(
        nb.x as f32 + super::super::defs::limits::NODE_CARD_WIDTH * 0.5,
        nb.y as f32 + super::super::geom::node_card_height(nb) * 0.5,
    );
    assert!((sx - 400.0).abs() < 1.0, "expected x ~400, got {sx}");
    assert!((sy - 250.0).abs() < 1.0, "expected y ~250, got {sy}");
    Ok(())
}

#[test]
fn delete_wiring_source_delete_all_and_undoable_import() -> Result<(), String> {
    let (mut ed, ids) = build_all_lattice_kinds_graph();
    let a = ids
        .first()
        .copied()
        .ok_or_else(|| "missing first node".to_owned())?;
    let a_out = ed
        .graph()
        .node(a)
        .and_then(|n| n.output_ports.first())
        .map(|p| p.id)
        .ok_or_else(|| "missing output port".to_owned())?;

    assert!(ed.start_wiring(a_out).is_ok());
    ed.select_node(a, false);
    assert!(ed.delete_selected());
    assert!(ed.wiring_source().is_none());

    let remaining = ed.graph().node_count();
    for _ in 0..remaining {
        if let Some(nid) = ed.graph().node_ids().first().copied() {
            ed.select_node(nid, false);
            assert!(ed.delete_selected());
        }
    }
    assert_eq!(ed.graph().node_count(), 0);
    assert!(ed.selected_node().is_none());
    assert!(ed.validate().iter().any(|d| d.code == "graph.empty"));
    ed.run_auto_layout();
    ed.fit_to_viewport(800.0, 500.0);
    assert!(ed.export_lattice_json().is_ok());

    let imported = super::super::store::GraphEditorState::new_cairn_template();
    let json = imported.export_cairn_json()?;
    let parsed = super::super::store::GraphEditorState::import_cairn_json(&json)?;
    ed.replace_from_imported(parsed);
    assert_eq!(ed.domain, super::super::defs::modes::EditorDomain::Cairn);
    assert_eq!(ed.graph().node_count(), 8);
    assert!(ed.undo());
    assert_eq!(ed.domain, super::super::defs::modes::EditorDomain::Lattice);
    assert_eq!(ed.graph().node_count(), 0);
    Ok(())
}
