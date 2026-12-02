//! Live Cairn project snapshot projection into editable visual DAGs.

mod many;
mod one;

impl super::GraphEditorState {
    /// Project a live [`crate::blueprint::CairnProjectSummary`] fetched from `kiln-fleet`
    /// into an editable Cairn DAG.
    #[must_use]
    pub fn load_from_cairn_project(
        summary: &super::super::defs::records::CairnProjectSummary,
    ) -> Self {
        let title = if summary.project.trim().is_empty() {
            summary.repository.clone()
        } else {
            summary.project.clone()
        };
        let workflow_name = if title.trim().is_empty() {
            "cairn-project".to_owned()
        } else {
            super::super::geom::slugify(&title)
        };
        let mut ed = Self::empty(
            super::super::defs::modes::EditorDomain::Cairn,
            workflow_name,
        );
        if let Some(detail) = &summary.detail {
            one::project_change_detail(&mut ed, detail);
            return ed;
        }
        if summary.changes.is_empty() {
            project_empty_summary(&mut ed, summary, &title);
            return ed;
        }
        many::project_change_list(&mut ed, summary);
        ed
    }
}

fn project_empty_summary(
    ed: &mut super::GraphEditorState,
    summary: &super::super::defs::records::CairnProjectSummary,
    title: &str,
) {
    let root = ed.insert_node_raw(super::NodeInsertSpec {
        slug: &format!("{}-proposal", super::super::geom::slugify(title)),
        kind: super::super::defs::pkg::EditorNodeKind::Cairn(
            super::super::defs::pkg::CairnNodeKind::Proposal,
        ),
        label: &format!("Project · {title}"),
        detail: &format!("No active Cairn changes yet for {}", summary.repository),
        profile: "cairn-live",
        timeout_ms: 0,
        completed: false,
    });
    let cfg = ed.layout_config();
    rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
    ed.sync_interaction();
    ed.select_node(root, false);
    ed.last_status = Some(format!(
        "Projected empty Cairn project '{}' — add nodes to scaffold.",
        summary.repository
    ));
}
