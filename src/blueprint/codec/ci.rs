//! Deterministic Lattice workflow JSON export and import.

impl super::super::store::GraphEditorState {
    /// Export the current Lattice graph as deterministic, content-addressed Lattice workflow JSON.
    pub fn export_lattice_json(&self) -> Result<String, String> {
        let id_to_slug: std::collections::BTreeMap<rat_nodegraph::model::NodeId, String> = self
            .graph
            .nodes()
            .map(|node| (node.id, self.node_slug(node.id)))
            .collect();
        let (_, reverse) = self.node_adjacency();
        let steps = build_lattice_steps(self, &id_to_slug, &reverse);
        let wires = super::build_workflow_wires(&self.graph, &id_to_slug);

        let canonical_body = serde_json::to_string(&(&self.workflow_name, &steps, &wires))
            .map_err(|e| format!("serialize lattice canonical body: {e}"))?;
        let digest = blake3::hash(canonical_body.as_bytes()).to_hex().to_string();

        let doc = super::dto::LatticeWorkflowJson {
            schema_version: "lattice.workflow.v1".to_owned(),
            workflow_id: self.workflow_name.clone(),
            content_blake3: digest,
            steps,
            wires,
        };
        serde_json::to_string_pretty(&doc).map_err(|e| format!("serialize lattice json: {e}"))
    }

    /// Import a Lattice workflow JSON document back into an editable
    /// [`crate::blueprint::GraphEditorState`].
    pub fn import_lattice_json(raw: &str) -> Result<Self, String> {
        let doc: super::dto::LatticeWorkflowJson =
            serde_json::from_str(raw).map_err(|e| format!("invalid lattice JSON: {e}"))?;
        if doc.steps.is_empty() {
            return Err("lattice workflow JSON must contain at least one step".to_owned());
        }
        if doc.steps.len() > super::super::defs::limits::MAX_IMPORT_NODES {
            return Err(format!(
                "lattice workflow exceeds max {} steps",
                super::super::defs::limits::MAX_IMPORT_NODES
            ));
        }

        let workflow_name = if doc.workflow_id.trim().is_empty() {
            "imported-lattice".to_owned()
        } else {
            doc.workflow_id.clone()
        };
        let mut ed = Self::empty(
            super::super::defs::modes::EditorDomain::Lattice,
            workflow_name,
        );
        let (slug_to_id, is_all_positioned) = insert_lattice_steps(&mut ed, &doc.steps)?;

        if !doc.wires.is_empty() {
            super::wire_imported_edges(&mut ed, &doc.wires, &slug_to_id)?;
        } else {
            wire_lattice_deps(&mut ed, &doc.steps, &slug_to_id)?;
        }

        if !is_all_positioned {
            let cfg = ed.layout_config();
            rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
        }
        ed.sync_interaction();
        if let Some(first) = ed.graph.node_ids().first().copied() {
            ed.select_node(first, false);
        }
        ed.last_status = Some(format!(
            "Imported Lattice workflow '{}' ({} steps, {} edges).",
            ed.workflow_name,
            ed.graph.node_count(),
            ed.graph.edge_count()
        ));
        Ok(ed)
    }
}

fn build_lattice_steps(
    ed: &super::super::store::GraphEditorState,
    id_to_slug: &std::collections::BTreeMap<rat_nodegraph::model::NodeId, String>,
    reverse: &std::collections::BTreeMap<
        rat_nodegraph::model::NodeId,
        Vec<rat_nodegraph::model::NodeId>,
    >,
) -> Vec<super::dto::LatticeStepJson> {
    let mut steps = Vec::with_capacity(ed.graph.node_count());
    for node in ed.graph.nodes() {
        let meta = ed.meta.get(&node.id);
        let kind = match meta.map(|m| m.kind) {
            Some(super::super::defs::pkg::EditorNodeKind::Lattice(k)) => k,
            _ => super::super::defs::ci::LatticeNodeKind::Build,
        };
        let mut deps: Vec<String> = reverse
            .get(&node.id)
            .into_iter()
            .flatten()
            .filter_map(|pred| id_to_slug.get(pred).cloned())
            .collect();
        deps.sort();
        deps.dedup();
        steps.push(super::dto::LatticeStepJson {
            id: id_to_slug
                .get(&node.id)
                .cloned()
                .unwrap_or_else(|| format!("node-{}", node.id.0)),
            kind: kind.as_str().to_owned(),
            label: node.label.clone(),
            command: meta.map_or_else(String::new, |m| m.detail.clone()),
            profile: meta.map_or_else(|| kind.default_profile().to_owned(), |m| m.profile.clone()),
            timeout_ms: meta.map_or(
                super::super::defs::limits::DEFAULT_LATTICE_TIMEOUT_MS,
                |m| m.timeout_ms,
            ),
            depends_on: deps,
            position: Some([node.x, node.y]),
        });
    }
    steps
}

fn insert_lattice_steps(
    ed: &mut super::super::store::GraphEditorState,
    steps: &[super::dto::LatticeStepJson],
) -> Result<
    (
        std::collections::BTreeMap<String, rat_nodegraph::model::NodeId>,
        bool,
    ),
    String,
> {
    let cap = steps
        .len()
        .min(super::super::defs::limits::MAX_IMPORT_NODES);
    let mut slug_to_id: std::collections::BTreeMap<String, rat_nodegraph::model::NodeId> =
        std::collections::BTreeMap::new();
    let mut is_all_positioned = true;
    for step in steps {
        let trimmed_id = step.id.trim();
        if trimmed_id.is_empty() {
            return Err("lattice step id cannot be empty".to_owned());
        }
        if slug_to_id.contains_key(trimmed_id) {
            return Err(format!("duplicate lattice step id '{trimmed_id}'"));
        }
        let kind = super::super::defs::ci::LatticeNodeKind::parse(&step.kind)?;
        let label = if step.label.trim().is_empty() {
            trimmed_id
        } else {
            step.label.as_str()
        };
        let profile = if step.profile.trim().is_empty() {
            kind.default_profile()
        } else {
            step.profile.as_str()
        };
        let nid = ed.insert_node_raw(super::super::store::NodeInsertSpec {
            slug: trimmed_id,
            kind: super::super::defs::pkg::EditorNodeKind::Lattice(kind),
            label,
            detail: &step.command,
            profile,
            timeout_ms: step.timeout_ms,
            completed: false,
        });
        if let Some([x, y]) = step.position {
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

fn wire_lattice_deps(
    ed: &mut super::super::store::GraphEditorState,
    steps: &[super::dto::LatticeStepJson],
    slug_to_id: &std::collections::BTreeMap<String, rat_nodegraph::model::NodeId>,
) -> Result<(), String> {
    for step in steps {
        let Some(&tgt) = slug_to_id.get(step.id.trim()) else {
            continue;
        };
        for dep in &step.depends_on {
            let Some(&src) = slug_to_id.get(dep.trim()) else {
                return Err(format!(
                    "step '{}' depends_on unknown step '{dep}'",
                    step.id
                ));
            };
            ed.wire_first_compatible(src, tgt)
                .map_err(|e| format!("dependency {dep} -> {}: {e}", step.id))?;
        }
    }
    Ok(())
}
