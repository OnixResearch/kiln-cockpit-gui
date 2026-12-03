//! Cairn project loader tests across empty, single, cyclic, duplicate, and large repos.

#[test]
fn cairn_project_loader_handles_zero_and_one_change_repos() {
    let empty_summary = super::super::defs::records::CairnProjectSummary {
        repository: "OnixResearch/empty".to_owned(),
        project: "empty".to_owned(),
        changes: Vec::new(),
        detail: None,
    };
    let mut empty_ed =
        super::super::store::GraphEditorState::load_from_cairn_project(&empty_summary);
    assert_eq!(empty_ed.graph().node_count(), 1);
    empty_ed.fit_to_viewport(820.0, 520.0);
    assert!(empty_ed.zoom.is_finite());
    assert!(empty_ed.pan_x.is_finite());

    let one_summary = super::super::defs::records::CairnProjectSummary {
        repository: "OnixResearch/one".to_owned(),
        project: "one".to_owned(),
        changes: vec![super::make_change_summary("single-change", &[], false)],
        detail: None,
    };
    let one_ed = super::super::store::GraphEditorState::load_from_cairn_project(&one_summary);
    assert!(one_ed.graph().node_count() >= 4);
    assert!(one_ed.validate().is_empty());
}

#[test]
fn cairn_project_loader_handles_cyclic_duplicate_and_large_repos() {
    let cyclic_summary = super::super::defs::records::CairnProjectSummary {
        repository: "OnixResearch/kiln".to_owned(),
        project: "kiln".to_owned(),
        changes: vec![
            super::make_change_summary("foo_bar", &["foo-bar", "foo_bar"], false),
            super::make_change_summary("foo-bar", &["foo_bar"], false),
            super::make_change_summary("downstream", &["foo_bar", "foo_bar"], false),
        ],
        detail: None,
    };
    let cyclic_ed = super::super::store::GraphEditorState::load_from_cairn_project(&cyclic_summary);
    let diags = cyclic_ed.validate();
    assert!(
        !diags
            .iter()
            .any(|d| d.code == "graph.cycle" || d.code == "node.duplicate_id"),
        "cyclic/colliding Cairn project must stay acyclic and slug-unique: {diags:?}"
    );
    assert!(
        cyclic_ed
            .last_status
            .as_deref()
            .is_some_and(|s| s.contains("cyclic"))
    );

    let mut many = Vec::with_capacity(100);
    for i in 0..50 {
        many.push(super::make_change_summary(
            &format!("active-{i:03}"),
            &[],
            false,
        ));
        many.push(super::make_change_summary(
            &format!("arch-{i:03}"),
            &[],
            true,
        ));
    }
    let large_summary = super::super::defs::records::CairnProjectSummary {
        repository: "OnixResearch/kiln".to_owned(),
        project: "kiln".to_owned(),
        changes: many,
        detail: None,
    };
    let mut large_ed =
        super::super::store::GraphEditorState::load_from_cairn_project(&large_summary);
    assert!(
        large_ed.graph().node_count()
            <= super::super::defs::limits::MAX_PROJECTED_CAIRN_CHANGES * 5
    );
    assert!(large_ed.selected_node().is_some());
    large_ed.fit_to_viewport(820.0, 520.0);
    assert!(large_ed.zoom >= super::super::defs::limits::MIN_ZOOM);
    assert!(large_ed.zoom <= super::super::defs::limits::MAX_ZOOM);
    let visible_nodes = large_ed
        .graph()
        .nodes()
        .filter(|node| {
            let (sx, sy) = large_ed.world_to_screen(node.x as f32, node.y as f32);
            let w = super::super::defs::limits::NODE_CARD_WIDTH * large_ed.zoom;
            let h = super::super::geom::node_card_height(node) * large_ed.zoom;
            sx + w > 0.0 && sx < 820.0 && sy + h > 0.0 && sy < 520.0
        })
        .count();
    assert!(
        visible_nodes > 0,
        "large Cairn project must keep nodes visible in viewport after fit_to_viewport (pan=({}, {}), zoom={})",
        large_ed.pan_x,
        large_ed.pan_y,
        large_ed.zoom
    );

    let starter = super::super::store::GraphEditorState::new_lattice_template();
    for node in starter.graph().nodes() {
        let (sx, sy) = starter.world_to_screen(node.x as f32, node.y as f32);
        let w = super::super::defs::limits::NODE_CARD_WIDTH * starter.zoom;
        let h = super::super::geom::node_card_height(node) * starter.zoom;
        assert!(
            sx >= -1.0 && sx + w <= crate::views::editor::DEFAULT_FIT_WIDTH + 1.0,
            "starter node '{}' horizontally clipped at [{sx}..{}]",
            node.label,
            sx + w
        );
        assert!(
            sy >= -1.0 && sy + h <= crate::views::editor::DEFAULT_FIT_HEIGHT + 1.0,
            "starter node '{}' vertically clipped at [{sy}..{}]",
            node.label,
            sy + h
        );
    }
}
