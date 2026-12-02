//! Deterministic Lattice & Cairn export/import serializers and preview dispatch.

mod ci;
mod dto;
mod pkg;
mod text;

impl super::store::GraphEditorState {
    /// Render the live export preview string for the current domain and selected
    /// [`crate::blueprint::ExportFormat`].
    #[must_use]
    pub fn render_export_preview(&self) -> String {
        match (self.domain, self.export_format) {
            (super::defs::modes::EditorDomain::Lattice, super::defs::modes::ExportFormat::Json) => {
                self.export_lattice_json()
                    .unwrap_or_else(|e| format!("// export error: {e}"))
            }
            (
                super::defs::modes::EditorDomain::Lattice,
                super::defs::modes::ExportFormat::Nickel
                | super::defs::modes::ExportFormat::Markdown,
            ) => self.export_lattice_nickel(),
            (super::defs::modes::EditorDomain::Cairn, super::defs::modes::ExportFormat::Json) => {
                self.export_cairn_json()
                    .unwrap_or_else(|e| format!("// export error: {e}"))
            }
            (
                super::defs::modes::EditorDomain::Cairn,
                super::defs::modes::ExportFormat::Markdown
                | super::defs::modes::ExportFormat::Nickel,
            ) => self.export_cairn_markdown(),
        }
    }
}

pub(self) fn build_workflow_wires(
    graph: &rat_nodegraph::model::Graph,
    id_to_slug: &std::collections::BTreeMap<rat_nodegraph::model::NodeId, String>,
) -> Vec<dto::WorkflowWireJson> {
    let mut wires = Vec::with_capacity(graph.edge_count());
    for edge in graph.edges() {
        if let (Some(src_node), Some(tgt_node), Some(src_port), Some(tgt_port)) = (
            graph.port_owner(edge.source),
            graph.port_owner(edge.target),
            graph.port(edge.source),
            graph.port(edge.target),
        ) && let (Some(from_step), Some(to_step)) =
            (id_to_slug.get(&src_node), id_to_slug.get(&tgt_node))
        {
            wires.push(dto::WorkflowWireJson {
                from_step: from_step.clone(),
                from_port: src_port.label.clone(),
                to_step: to_step.clone(),
                to_port: tgt_port.label.clone(),
            });
        }
    }
    wires
}

pub(self) fn wire_imported_edges(
    ed: &mut super::store::GraphEditorState,
    wires: &[dto::WorkflowWireJson],
    slug_to_id: &std::collections::BTreeMap<String, rat_nodegraph::model::NodeId>,
) -> Result<(), String> {
    for wire in wires {
        let Some(&src) = slug_to_id.get(&wire.from_step) else {
            return Err(format!(
                "wire references unknown source '{}'",
                wire.from_step
            ));
        };
        let Some(&tgt) = slug_to_id.get(&wire.to_step) else {
            return Err(format!("wire references unknown target '{}'", wire.to_step));
        };
        ed.wire_by_label(src, &wire.from_port, tgt, &wire.to_port)
            .map_err(|e| {
                format!(
                    "wire {}.{} -> {}.{}: {e}",
                    wire.from_step, wire.from_port, wire.to_step, wire.to_port
                )
            })?;
    }
    Ok(())
}
