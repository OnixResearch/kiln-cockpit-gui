//! Single Cairn change detail projection (Proposal -> Design -> Specs -> Tasks -> Gate).

pub(super) fn project_change_detail(
    ed: &mut super::super::GraphEditorState,
    detail: &crate::core::CairnChangeDetailView,
) {
    let base = super::super::super::geom::slugify(&detail.change_id);
    let (proposal, design) = insert_detail_header_nodes(ed, detail, &base);
    let is_verified = detail.stage.eq_ignore_ascii_case("ready") || detail.archived;
    let verify = ed.insert_node_raw(super::super::NodeInsertSpec {
        slug: &format!("{base}-verify"),
        kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::super::defs::pkg::CairnNodeKind::VerifyGate,
        ),
        label: &format!("VerifyGate · {}", detail.stage.to_uppercase()),
        detail: &format!(
            "cairn validate {} ({})",
            detail.change_id, detail.repository
        ),
        profile: "cairn-live",
        timeout_ms: 0,
        completed: is_verified,
    });

    let primary_spec = project_detail_specs(ed, detail, &base, design, verify);
    project_detail_tasks(ed, detail, &base, primary_spec, verify);
    if is_verified {
        let ev = ed.insert_node_raw(super::super::NodeInsertSpec {
            slug: &format!("{base}-evidence"),
            kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
                super::super::super::defs::pkg::CairnNodeKind::Evidence,
            ),
            label: "Evidence · Verified",
            detail: &format!("Stage={} archived={}", detail.stage, detail.archived),
            profile: "cairn-live",
            timeout_ms: 0,
            completed: true,
        });
        ed.wire_best_effort(verify, "evidence", ev, "evidence");
    }

    let cfg = ed.layout_config();
    rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
    ed.sync_interaction();
    ed.select_node(proposal, false);
    ed.last_status = Some(format!(
        "Projected Cairn change '{}/{}' ({} nodes).",
        detail.repository,
        detail.change_id,
        ed.graph.node_count()
    ));
}

fn insert_detail_header_nodes(
    ed: &mut super::super::GraphEditorState,
    detail: &crate::core::CairnChangeDetailView,
    base: &str,
) -> (rat_nodegraph::model::NodeId, rat_nodegraph::model::NodeId) {
    let proposal = ed.insert_node_raw(super::super::NodeInsertSpec {
        slug: &format!("{base}-proposal"),
        kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::super::defs::pkg::CairnNodeKind::Proposal,
        ),
        label: &format!("Proposal · {}", detail.change_id),
        detail: super::super::super::geom::first_meaningful_line(
            &detail.proposal,
            "Proposal artifact",
        ),
        profile: "cairn-live",
        timeout_ms: 0,
        completed: !detail.proposal.trim().is_empty(),
    });
    let design = ed.insert_node_raw(super::super::NodeInsertSpec {
        slug: &format!("{base}-design"),
        kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::super::defs::pkg::CairnNodeKind::Design,
        ),
        label: &format!("Design · {}", detail.change_id),
        detail: super::super::super::geom::first_meaningful_line(&detail.design, "Design artifact"),
        profile: "cairn-live",
        timeout_ms: 0,
        completed: !detail.design.trim().is_empty(),
    });
    ed.wire_best_effort(proposal, "rationale", design, "rationale");
    (proposal, design)
}

fn project_detail_specs(
    ed: &mut super::super::GraphEditorState,
    detail: &crate::core::CairnChangeDetailView,
    base: &str,
    design: rat_nodegraph::model::NodeId,
    verify: rat_nodegraph::model::NodeId,
) -> Option<rat_nodegraph::model::NodeId> {
    if detail.specs.is_empty() {
        let req = ed.insert_node_raw(super::super::NodeInsertSpec {
            slug: &format!("{base}-req-core"),
            kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
                super::super::super::defs::pkg::CairnNodeKind::SpecReq,
            ),
            label: &format!("r[{base}.core]"),
            detail: "Derived requirement from Cairn change package.",
            profile: "cairn-live",
            timeout_ms: 0,
            completed: true,
        });
        ed.wire_best_effort(design, "spec", req, "spec");
        ed.wire_best_effort(req, "spec", verify, "spec");
        return Some(req);
    }

    let mut primary_spec = None;
    for (idx, spec_name) in detail.specs.iter().enumerate() {
        let req = ed.insert_node_raw(super::super::NodeInsertSpec {
            slug: &format!("{base}-req-{idx}"),
            kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
                super::super::super::defs::pkg::CairnNodeKind::SpecReq,
            ),
            label: &format!("r[{spec_name}]"),
            detail: &format!("Spec requirement from {}/{spec_name}", detail.change_id),
            profile: "cairn-live",
            timeout_ms: 0,
            completed: true,
        });
        ed.wire_best_effort(design, "spec", req, "spec");
        ed.wire_best_effort(req, "spec", verify, "spec");
        if primary_spec.is_none() {
            primary_spec = Some(req);
        }
    }
    primary_spec
}

fn project_detail_tasks(
    ed: &mut super::super::GraphEditorState,
    detail: &crate::core::CairnChangeDetailView,
    base: &str,
    primary_spec: Option<rat_nodegraph::model::NodeId>,
    verify: rat_nodegraph::model::NodeId,
) {
    if detail.task_items.is_empty() {
        let task = ed.insert_node_raw(super::super::NodeInsertSpec {
            slug: &format!("{base}-task-0"),
            kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
                super::super::super::defs::pkg::CairnNodeKind::Task,
            ),
            label: &format!("Tasks · {}", detail.change_id),
            detail: super::super::super::geom::first_meaningful_line(
                &detail.tasks,
                "Checklist tasks",
            ),
            profile: "cairn-live",
            timeout_ms: 0,
            completed: false,
        });
        if let Some(req) = primary_spec {
            ed.wire_best_effort(req, "spec", task, "spec");
        }
        ed.wire_best_effort(task, "evidence", verify, "evidence");
        return;
    }

    for item in detail
        .task_items
        .iter()
        .take(super::super::super::defs::limits::MAX_DETAIL_TASKS)
    {
        let label = super::super::super::geom::truncate_label(&item.text, 26);
        let task = ed.insert_node_raw(super::super::NodeInsertSpec {
            slug: &format!("{base}-task-{}", item.index),
            kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
                super::super::super::defs::pkg::CairnNodeKind::Task,
            ),
            label: &label,
            detail: &item.text,
            profile: "cairn-live",
            timeout_ms: 0,
            completed: item.done,
        });
        if let Some(req) = primary_spec {
            ed.wire_best_effort(req, "spec", task, "spec");
        }
        ed.wire_best_effort(task, "evidence", verify, "evidence");
    }
}
