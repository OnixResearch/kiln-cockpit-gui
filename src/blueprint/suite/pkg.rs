//! Cairn template, markdown/JSON export, detail projection, and traceability tests.

#[test]
fn cairn_template_markdown_and_json_round_trip() -> Result<(), String> {
    let ed = super::super::store::GraphEditorState::new_cairn_template();
    assert_eq!(ed.domain, super::super::defs::modes::EditorDomain::Cairn);
    assert_eq!(ed.graph().node_count(), 8);
    assert!(ed.validate().is_empty());

    let md = ed.export_cairn_markdown();
    assert!(md.contains("## proposal.md"));
    assert!(md.contains("## tasks.md"));
    assert!(md.contains("r[editor.dag.acyclic]"));

    let cairn_json = ed.export_cairn_json()?;
    let cairn_back = super::super::store::GraphEditorState::import_cairn_json(&cairn_json)?;
    assert_eq!(cairn_back.graph().node_count(), ed.graph().node_count());
    assert_eq!(cairn_back.graph().edge_count(), ed.graph().edge_count());
    Ok(())
}

#[test]
fn cairn_live_project_detail_projection_is_traceable() {
    let summary = super::super::defs::records::CairnProjectSummary {
        repository: "OnixResearch/kiln".to_owned(),
        project: "kiln".to_owned(),
        changes: vec![crate::core::CairnChangeSummaryView {
            repository: "OnixResearch/kiln".to_owned(),
            change_id: "add-visual-editor".to_owned(),
            stage: "tasks".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 1,
            task_total: 2,
            depends_on: Vec::new(),
            summary: "Add Cairn & Lattice visual editor".to_owned(),
            updated_ms: 1_700_000_000_000,
        }],
        detail: Some(crate::core::CairnChangeDetailView {
            repository: "OnixResearch/kiln".to_owned(),
            change_id: "add-visual-editor".to_owned(),
            stage: "tasks".to_owned(),
            archived: false,
            proposal: "# Proposal\nBuild visual graph editor.".to_owned(),
            design: "# Design\nUse pure rat-nodegraph.".to_owned(),
            tasks: "- [x] Vendor crate\n- [ ] Build UI".to_owned(),
            proposal_blake3: None,
            design_blake3: None,
            tasks_blake3: None,
            task_items: vec![
                crate::core::CairnTaskItemView {
                    index: 0,
                    done: true,
                    text: "Vendor pure rat-nodegraph".to_owned(),
                },
                crate::core::CairnTaskItemView {
                    index: 1,
                    done: false,
                    text: "Build iced canvas view".to_owned(),
                },
            ],
            depends_on: Vec::new(),
            specs: vec!["editor.dag".to_owned(), "editor.export".to_owned()],
        }),
    };
    let projected = super::super::store::GraphEditorState::load_from_cairn_project(&summary);
    assert_eq!(
        projected.domain,
        super::super::defs::modes::EditorDomain::Cairn
    );
    assert!(projected.graph().node_count() >= 6);
    assert!(
        projected.validate().is_empty(),
        "live projected Cairn DAG should be fully traceable: {:?}",
        projected.validate()
    );
}

#[test]
fn cairn_traceability_flags_orphan_task_and_unverified_spec() {
    let mut broken = super::super::store::GraphEditorState::empty(
        super::super::defs::modes::EditorDomain::Cairn,
        "broken-cairn",
    );
    let spec = broken.add_node(
        super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::defs::pkg::CairnNodeKind::SpecReq,
        ),
        "r[unverified.req]",
        "Requirement without verification gate.",
    );
    let orphan_task = broken.add_node(
        super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::defs::pkg::CairnNodeKind::Task,
        ),
        "Orphan Task",
        "Task not linked to any SpecReq.",
    );
    let diags = broken.validate();
    assert!(
        diags
            .iter()
            .any(|d| d.code == "cairn.unverified_spec" && d.node_id == Some(spec))
    );
    assert!(
        diags
            .iter()
            .any(|d| d.code == "cairn.orphan_task" && d.node_id == Some(orphan_task))
    );
}
