//! Internal graph mutation, wiring, interaction sync, and topology helpers.

impl super::GraphEditorState {
    pub(in crate::blueprint) fn insert_node_raw(
        &mut self,
        spec: super::NodeInsertSpec<'_>,
    ) -> rat_nodegraph::model::NodeId {
        let inputs = spec.kind.input_ports();
        let outputs = spec.kind.output_ports();
        let id = self.graph.add_node(spec.label, &inputs, &outputs);
        self.meta.insert(
            id,
            super::super::defs::records::NodeMeta {
                slug: spec.slug.to_owned(),
                kind: spec.kind,
                detail: spec.detail.to_owned(),
                profile: spec.profile.to_owned(),
                timeout_ms: spec.timeout_ms,
                completed: spec.completed,
            },
        );
        self.next_slug_seq = self.next_slug_seq.saturating_add(1);
        id
    }

    pub(super) fn wire_best_effort(
        &mut self,
        src_node: rat_nodegraph::model::NodeId,
        src_port_label: &str,
        tgt_node: rat_nodegraph::model::NodeId,
        tgt_port_label: &str,
    ) {
        if self
            .wire_by_label(src_node, src_port_label, tgt_node, tgt_port_label)
            .is_err()
        {}
    }

    pub(in crate::blueprint) fn wire_by_label(
        &mut self,
        src_node: rat_nodegraph::model::NodeId,
        src_port_label: &str,
        tgt_node: rat_nodegraph::model::NodeId,
        tgt_port_label: &str,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        let src_port = self
            .graph
            .node(src_node)
            .and_then(|n| n.output_ports.iter().find(|p| p.label == src_port_label))
            .map(|p| p.id)
            .ok_or(rat_nodegraph::model::GraphError::NodeNotFound(src_node))?;
        let tgt_port = self
            .graph
            .node(tgt_node)
            .and_then(|n| n.input_ports.iter().find(|p| p.label == tgt_port_label))
            .map(|p| p.id)
            .ok_or(rat_nodegraph::model::GraphError::NodeNotFound(tgt_node))?;
        if self
            .graph
            .edges()
            .iter()
            .any(|e| e.source == src_port && e.target == tgt_port)
        {
            return Ok(());
        }
        self.graph.add_edge(src_port, tgt_port)
    }

    pub(in crate::blueprint) fn wire_first_compatible(
        &mut self,
        src_node: rat_nodegraph::model::NodeId,
        tgt_node: rat_nodegraph::model::NodeId,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        let Some(sn) = self.graph.node(src_node) else {
            return Err(rat_nodegraph::model::GraphError::NodeNotFound(src_node));
        };
        let Some(tn) = self.graph.node(tgt_node) else {
            return Err(rat_nodegraph::model::GraphError::NodeNotFound(tgt_node));
        };
        let Some((sp, tp)) = find_compatible_port_pair(sn, tn) else {
            return Err(rat_nodegraph::model::GraphError::IncompatibleTypes {
                source_tag: "none".to_owned(),
                target_tag: "none".to_owned(),
            });
        };
        if self
            .graph
            .edges()
            .iter()
            .any(|e| e.source == sp && e.target == tp)
        {
            return Ok(());
        }
        self.graph.add_edge(sp, tp)
    }

    pub(super) fn cancel_wiring_silent(&mut self) {
        if self.wiring_source().is_some()
            && let Some(interaction) = self.interaction.as_mut()
        {
            let _transition = rat_nodegraph::interaction::reduce_nodegraph(
                interaction,
                rat_nodegraph::interaction::NodeGraphMessage::Cancel,
            );
        }
    }

    pub(super) fn apply_snapshot(&mut self, snap: super::EditorSnapshot) {
        self.domain = snap.domain;
        self.workflow_name = snap.workflow_name;
        self.graph = snap.graph;
        self.graph.dag_mode = true;
        self.meta = snap.meta;
        self.layout_direction = snap.layout_direction;
        self.export_format = snap.export_format.normalize_for_domain(snap.domain);
        self.next_slug_seq = snap.next_slug_seq;
        self.cancel_wiring_silent();
        self.sync_interaction();
    }

    pub(in crate::blueprint) fn sync_interaction(&mut self) {
        self.graph_generation = self.graph_generation.saturating_add(1);
        let Ok(snapshot) = rat_nodegraph::interaction::NodeGraphSnapshot::from_graph(
            self.graph_generation,
            &self.graph,
        ) else {
            return;
        };
        if let Some(interaction) = self.interaction.as_mut() {
            let _transition = rat_nodegraph::interaction::reduce_nodegraph(
                interaction,
                rat_nodegraph::interaction::NodeGraphMessage::ReplaceGraph { snapshot },
            );
        } else {
            self.interaction = Some(rat_nodegraph::interaction::NodeGraphInteractionState::new(
                snapshot,
                super::default_interaction_policy(),
            ));
        }
    }

    pub(super) fn generate_unique_slug(
        &mut self,
        kind: super::super::defs::pkg::EditorNodeKind,
        label: &str,
    ) -> String {
        let existing: std::collections::BTreeSet<&str> =
            self.meta.values().map(|m| m.slug.as_str()).collect();
        let base = super::super::geom::slugify(if label.trim().is_empty() {
            kind.as_str()
        } else {
            label
        });
        if !existing.contains(base.as_str()) {
            return base;
        }
        for _ in 0..super::super::defs::limits::MAX_SLUG_ATTEMPTS {
            let candidate = format!("{base}-{}", self.next_slug_seq);
            self.next_slug_seq = self.next_slug_seq.saturating_add(1);
            if !existing.contains(candidate.as_str()) {
                return candidate;
            }
        }
        format!("{base}-{}", self.next_slug_seq)
    }

    pub(super) fn next_new_node_position(
        &self,
        exclude: rat_nodegraph::model::NodeId,
    ) -> (i32, i32) {
        let mut max_x: Option<i32> = None;
        let mut base_y: i32 = 0;
        for node in self.graph.nodes() {
            if node.id == exclude {
                continue;
            }
            if max_x.is_none_or(|mx| node.x >= mx) {
                max_x = Some(node.x);
                base_y = node.y;
            }
        }
        match max_x {
            Some(mx) => (
                mx + i32::from(super::super::defs::limits::LAYOUT_NODE_WIDTH + 48),
                base_y,
            ),
            None => (32, 32),
        }
    }

    pub(in crate::blueprint) fn node_slug(&self, id: rat_nodegraph::model::NodeId) -> String {
        self.meta
            .get(&id)
            .map(|m| m.slug.trim())
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("node-{}", id.0), ToOwned::to_owned)
    }
}

fn find_compatible_port_pair(
    sn: &rat_nodegraph::model::Node,
    tn: &rat_nodegraph::model::Node,
) -> Option<(rat_nodegraph::model::PortId, rat_nodegraph::model::PortId)> {
    // Prefer non-`dep` semantic port match first, then fall back to `dep`.
    for sp in &sn.output_ports {
        if sp.type_tag == "dep" {
            continue;
        }
        if let Some(tp) = tn.input_ports.iter().find(|tp| tp.type_tag == sp.type_tag) {
            return Some((sp.id, tp.id));
        }
    }
    for sp in &sn.output_ports {
        if let Some(tp) = tn.input_ports.iter().find(|tp| tp.type_tag == sp.type_tag) {
            return Some((sp.id, tp.id));
        }
    }
    None
}
