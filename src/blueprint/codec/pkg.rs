//! Deterministic Cairn package DAG JSON export and import.

impl super::super::store::GraphEditorState {
    /// Export the current Cairn DAG as deterministic JSON.
    pub fn export_cairn_json(&self) -> Result<String, String> {
        let id_to_slug: std::collections::BTreeMap<rat_nodegraph::model::NodeId, String> = self
            .graph
            .nodes()
            .map(|node| (node.id, self.node_slug(node.id)))
            .collect();
        let nodes = build_cairn_nodes(self, &id_to_slug);
        let wires = super::build_workflow_wires(&self.graph, &id_to_slug);

        let doc = super::dto::CairnGraphJson {
            schema_version: "cairn.graph.v1".to_owned(),
            package_id: self.workflow_name.clone(),
            nodes,
            wires,
        };
        serde_json::to_string_pretty(&doc).map_err(|e| format!("serialize cairn json: {e}"))
    }

    /// Import a Cairn graph JSON document back into an editable
    /// [`crate::blueprint::GraphEditorState`].
    pub fn import_cairn_json(raw: &str) -> Result<Self, String> {
        let doc: super::dto::CairnGraphJson =
            serde_json::from_str(raw).map_err(|e| format!("invalid cairn JSON: {e}"))?;
        if doc.nodes.is_empty() {
            return Err("cairn graph JSON must contain at least one node".to_owned());
        }
        if doc.nodes.len() > super::super::defs::limits::MAX_IMPORT_NODES {
            return Err(format!(
                "cairn graph exceeds max {} nodes",
                super::super::defs::limits::MAX_IMPORT_NODES
            ));
        }

        let package_name = if doc.package_id.trim().is_empty() {
            "imported-cairn".to_owned()
        } else {
            doc.package_id.clone()
        };
        let mut ed = Self::empty(super::super::defs::modes::EditorDomain::Cairn, package_name);
        let (slug_to_id, is_all_positioned) = insert_cairn_nodes(&mut ed, &doc.nodes)?;
        super::wire_imported_edges(&mut ed, &doc.wires, &slug_to_id)?;

        if !is_all_positioned {
            let cfg = ed.layout_config();
            rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
        }
        ed.sync_interaction();
        if let Some(first) = ed.graph.node_ids().first().copied() {
            ed.select_node(first, false);
        }
        ed.last_status = Some(format!(
            "Imported Cairn package '{}' ({} nodes, {} edges).",
            ed.workflow_name,
            ed.graph.node_count(),
            ed.graph.edge_count()
        ));
        Ok(ed)
    }
}

fn build_cairn_nodes(
    ed: &super::super::store::GraphEditorState,
    id_to_slug: &std::collections::BTreeMap<rat_nodegraph::model::NodeId, String>,
) -> Vec<super::dto::CairnNodeJson> {
    let mut nodes_json = Vec::with_capacity(ed.graph.node_count());
    for node in ed.graph.nodes() {
        let meta = ed.meta.get(&node.id);
        let kind = match meta.map(|m| m.kind) {
            Some(super::super::defs::pkg::EditorNodeKind::Cairn(k)) => k,
            _ => super::super::defs::pkg::CairnNodeKind::Task,
        };
        nodes_json.push(super::dto::CairnNodeJson {
            id: id_to_slug
                .get(&node.id)
                .cloned()
                .unwrap_or_else(|| format!("node-{}", node.id.0)),
            kind: kind.as_str().to_owned(),
            label: node.label.clone(),
            detail: meta.map_or_else(String::new, |m| m.detail.clone()),
            completed: meta.is_some_and(|m| m.completed),
            position: Some([node.x, node.y]),
        });
    }
    nodes_json
}

fn insert_cairn_nodes(
    ed: &mut super::super::store::GraphEditorState,
    entries: &[super::dto::CairnNodeJson],
) -> Result<
    (
        std::collections::BTreeMap<String, rat_nodegraph::model::NodeId>,
        bool,
    ),
    String,
> {
    let cap = entries
        .len()
        .min(super::super::defs::limits::MAX_IMPORT_NODES);
    let mut slug_to_id: std::collections::BTreeMap<String, rat_nodegraph::model::NodeId> =
        std::collections::BTreeMap::new();
    let mut is_all_positioned = true;
    for entry in entries {
        let trimmed_id = entry.id.trim();
        if trimmed_id.is_empty() {
            return Err("cairn node id cannot be empty".to_owned());
        }
        if slug_to_id.contains_key(trimmed_id) {
            return Err(format!("duplicate cairn node id '{trimmed_id}'"));
        }
        let kind = super::super::defs::pkg::CairnNodeKind::parse(&entry.kind)?;
        let nid = ed.insert_node_raw(super::super::store::NodeInsertSpec {
            slug: trimmed_id,
            kind: super::super::defs::pkg::EditorNodeKind::Cairn(kind),
            label: &entry.label,
            detail: &entry.detail,
            profile: "cairn-lifecycle",
            timeout_ms: 0,
            completed: entry.completed,
        });
        if let Some([x, y]) = entry.position {
            if let Some(node) = ed.graph.node_mut(nid) {
                node.x = x;
                node.y = y;
            }
        } else {
            is_all_positioned = false;
        }
        if slug_to_id.len() < cap {
            slug_to_id.insert(trimmed_id.to_owned(), nid);
        }
    }
    Ok((slug_to_id, is_all_positioned))
}
