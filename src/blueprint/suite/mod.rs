//! Unit test suite for the pure Cairn & Lattice visual editor domain model.

mod ci;
mod guards;
mod history;
mod intake;
mod pkg;

pub(self) fn find_output_port(
    ed: &super::store::GraphEditorState,
    node_id: rat_nodegraph::model::NodeId,
    label: &str,
) -> Result<rat_nodegraph::model::PortId, String> {
    ed.graph()
        .node(node_id)
        .and_then(|n| n.output_ports.iter().find(|p| p.label == label))
        .map(|p| p.id)
        .ok_or_else(|| format!("missing output port '{label}' on node {node_id}"))
}

pub(self) fn find_input_port(
    ed: &super::store::GraphEditorState,
    node_id: rat_nodegraph::model::NodeId,
    label: &str,
) -> Result<rat_nodegraph::model::PortId, String> {
    ed.graph()
        .node(node_id)
        .and_then(|n| n.input_ports.iter().find(|p| p.label == label))
        .map(|p| p.id)
        .ok_or_else(|| format!("missing input port '{label}' on node {node_id}"))
}

pub(self) fn make_change_summary(
    id: &str,
    deps: &[&str],
    is_archived: bool,
) -> crate::core::CairnChangeSummaryView {
    crate::core::CairnChangeSummaryView {
        repository: "OnixResearch/kiln".to_owned(),
        change_id: id.to_owned(),
        stage: "tasks".to_owned(),
        archived: is_archived,
        has_proposal: true,
        has_design: true,
        has_tasks: true,
        task_done: 1,
        task_total: 2,
        depends_on: deps.iter().copied().map(str::to_owned).collect(),
        summary: format!("Summary for {id}"),
        updated_ms: 1_700_000_000_000,
    }
}
