//! Project-level Cairn change list projection and cross-change dependency wiring.

pub(super) fn project_change_list(
    ed: &mut super::super::GraphEditorState,
    summary: &super::super::super::defs::records::CairnProjectSummary,
) {
    let active_changes: Vec<&crate::core::CairnChangeSummaryView> =
        summary.changes.iter().filter(|c| !c.archived).collect();
    let source_changes: Vec<&crate::core::CairnChangeSummaryView> = if active_changes.is_empty() {
        summary.changes.iter().collect()
    } else {
        active_changes
    };
    let total_candidates = source_changes.len();
    let cap = crate::blueprint::MAX_PROJECTED_CAIRN_CHANGES;
    let projected: Vec<&crate::core::CairnChangeSummaryView> =
        source_changes.into_iter().take(cap).collect();

    let mut change_primary_node: std::collections::BTreeMap<String, rat_nodegraph::model::NodeId> =
        std::collections::BTreeMap::new();
    let mut used_bases: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    for (idx, change) in projected.iter().enumerate() {
        let base = unique_change_base(&mut used_bases, &change.change_id, idx, cap);
        let req = project_single_change(ed, change, &base);
        if change_primary_node.len() < cap {
            change_primary_node.insert(change.change_id.clone(), req);
        }
    }

    let skipped_cyclic = wire_cross_change_deps(ed, &projected, &change_primary_node);
    let cfg = ed.layout_config();
    rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
    ed.sync_interaction();
    if let Some(first) = ed.graph.node_ids().first().copied() {
        ed.select_node(first, false);
    }
    ed.last_status = Some(format_projection_status(
        &summary.repository,
        projected.len(),
        total_candidates,
        ed.graph.node_count(),
        skipped_cyclic,
    ));
}

fn unique_change_base(
    used_bases: &mut std::collections::BTreeSet<String>,
    change_id: &str,
    idx: usize,
    cap: usize,
) -> String {
    let raw_base = super::super::super::geom::slugify(change_id);
    if used_bases.len() < cap && used_bases.insert(raw_base.clone()) {
        return raw_base;
    }
    let mut suffix = idx.saturating_add(1);
    for _ in 0..super::super::super::defs::limits::MAX_SLUG_ATTEMPTS {
        let candidate = format!("{raw_base}-{suffix}");
        if used_bases.len() < cap && used_bases.insert(candidate.clone()) {
            return candidate;
        }
        suffix = suffix.saturating_add(1);
    }
    format!("{raw_base}-{suffix}")
}

fn project_single_change(
    ed: &mut super::super::GraphEditorState,
    change: &crate::core::CairnChangeSummaryView,
    base: &str,
) -> rat_nodegraph::model::NodeId {
    let summary_text = if change.summary.trim().is_empty() {
        format!(
            "stage={} tasks={}/{}",
            change.stage, change.task_done, change.task_total
        )
    } else {
        change.summary.clone()
    };
    let proposal_label = super::super::super::geom::truncate_label(&change.change_id, 24);
    let proposal = ed.insert_node_raw(super::super::NodeInsertSpec {
        slug: &format!("{base}-proposal"),
        kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::super::defs::pkg::CairnNodeKind::Proposal,
        ),
        label: &proposal_label,
        detail: &summary_text,
        profile: "cairn-live",
        timeout_ms: 0,
        completed: change.has_proposal,
    });
    let mut tail = proposal;
    if change.has_design {
        let short_id = super::super::super::geom::truncate_label(&change.change_id, 16);
        let design = ed.insert_node_raw(super::super::NodeInsertSpec {
            slug: &format!("{base}-design"),
            kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
                super::super::super::defs::pkg::CairnNodeKind::Design,
            ),
            label: &format!("Design · {short_id}"),
            detail: &format!("Design artifact ({})", change.stage),
            profile: "cairn-live",
            timeout_ms: 0,
            completed: true,
        });
        ed.wire_best_effort(proposal, "rationale", design, "rationale");
        tail = design;
    }
    let req = ed.insert_node_raw(super::super::NodeInsertSpec {
        slug: &format!("{base}-spec"),
        kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::super::defs::pkg::CairnNodeKind::SpecReq,
        ),
        label: &format!("r[{base}]"),
        detail: &summary_text,
        profile: "cairn-live",
        timeout_ms: 0,
        completed: change.has_design,
    });
    let req_port = if change.has_design {
        "spec"
    } else {
        "rationale"
    };
    ed.wire_best_effort(tail, req_port, req, req_port);
    project_change_tail(ed, change, base, req);
    req
}

fn project_change_tail(
    ed: &mut super::super::GraphEditorState,
    change: &crate::core::CairnChangeSummaryView,
    base: &str,
    req: rat_nodegraph::model::NodeId,
) {
    let mut tail = req;
    if change.has_tasks || change.task_total > 0 {
        let task = ed.insert_node_raw(super::super::NodeInsertSpec {
            slug: &format!("{base}-tasks"),
            kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
                super::super::super::defs::pkg::CairnNodeKind::Task,
            ),
            label: &format!("Tasks ({}/{})", change.task_done, change.task_total),
            detail: &format!("Checklist progress for {}", change.change_id),
            profile: "cairn-live",
            timeout_ms: 0,
            completed: change.task_total > 0 && change.task_done >= change.task_total,
        });
        ed.wire_best_effort(req, "spec", task, "spec");
        tail = task;
    }
    let verify = ed.insert_node_raw(super::super::NodeInsertSpec {
        slug: &format!("{base}-gate"),
        kind: super::super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::super::defs::pkg::CairnNodeKind::VerifyGate,
        ),
        label: &format!("Gate · {}", change.stage.to_uppercase()),
        detail: &format!("Validation gate for {}", change.change_id),
        profile: "cairn-live",
        timeout_ms: 0,
        completed: change.stage.eq_ignore_ascii_case("ready") || change.archived,
    });
    ed.wire_best_effort(req, "spec", verify, "spec");
    if tail != req {
        ed.wire_best_effort(tail, "evidence", verify, "evidence");
    }
}

fn wire_cross_change_deps(
    ed: &mut super::super::GraphEditorState,
    projected: &[&crate::core::CairnChangeSummaryView],
    change_primary_node: &std::collections::BTreeMap<String, rat_nodegraph::model::NodeId>,
) -> usize {
    let mut skipped_cyclic_deps = 0usize;
    for change in projected {
        let Some(&target_req) = change_primary_node.get(&change.change_id) else {
            continue;
        };
        for dep_id in &change.depends_on {
            let Some(&source_req) = change_primary_node.get(dep_id) else {
                continue;
            };
            if let Err(
                rat_nodegraph::model::GraphError::WouldCycle
                | rat_nodegraph::model::GraphError::SelfLoop,
            ) = ed.wire_by_label(source_req, "spec", target_req, "spec")
            {
                skipped_cyclic_deps = skipped_cyclic_deps.saturating_add(1);
            }
        }
    }
    skipped_cyclic_deps
}

fn format_projection_status(
    repository: &str,
    projected_count: usize,
    total_candidates: usize,
    node_count: usize,
    skipped_cyclic: usize,
) -> String {
    let mut status = if total_candidates > projected_count {
        format!(
            "Projected Cairn project '{repository}' ({projected_count}/{total_candidates} changes -> {node_count} nodes)."
        )
    } else {
        format!(
            "Projected Cairn project '{repository}' ({projected_count} changes -> {node_count} nodes)."
        )
    };
    if skipped_cyclic > 0 {
        status.push_str(&format!(
            " Skipped {skipped_cyclic} cyclic depends_on edge(s)."
        ));
    }
    status
}
