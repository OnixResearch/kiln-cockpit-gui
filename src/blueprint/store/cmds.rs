//! Domain switching, undo/redo history, and node creation/deletion commands.

impl super::GraphEditorState {
    /// Switch editor domain mode (`Lattice` <-> `Cairn`), recording an undo checkpoint
    /// and cleanly resetting any in-progress wiring session.
    pub fn switch_domain(&mut self, domain: super::super::defs::modes::EditorDomain) {
        if self.domain == domain {
            return;
        }
        self.push_undo_checkpoint();
        let next = Self::new(domain);
        self.domain = next.domain;
        self.workflow_name = next.workflow_name;
        self.graph = next.graph;
        self.meta = next.meta;
        self.layout_direction = next.layout_direction;
        self.next_slug_seq = next.next_slug_seq;
        self.export_format = next.export_format;
        self.pan_x = next.pan_x;
        self.pan_y = next.pan_y;
        self.zoom = next.zoom;
        self.last_error = None;
        self.last_status = next.last_status;
        self.finish_graph_replacement();
    }

    /// Replace current graph with a built-in Factory OS Lattice workflow preset (undoable).
    pub fn load_lattice_preset(&mut self, preset: super::seeds::LatticePreset) {
        self.push_undo_checkpoint();
        let next = Self::new_lattice_preset(preset);
        self.domain = next.domain;
        self.workflow_name = next.workflow_name;
        self.graph = next.graph;
        self.meta = next.meta;
        self.layout_direction = next.layout_direction;
        self.next_slug_seq = next.next_slug_seq;
        self.export_format = next.export_format;
        self.pan_x = next.pan_x;
        self.pan_y = next.pan_y;
        self.zoom = next.zoom;
        self.last_error = None;
        self.last_status = next.last_status;
        self.finish_graph_replacement();
    }

    /// Replace current graph with a live [`crate::blueprint::CairnProjectSummary`] projection
    /// (undoable), or with a built-in [`super::seeds::LatticePreset`] when `repository` carries
    /// a preset loader key.
    pub fn load_cairn_project_into(
        &mut self,
        summary: &super::super::defs::records::CairnProjectSummary,
    ) {
        if let Some(preset) = super::seeds::LatticePreset::from_loader_key(&summary.repository) {
            self.load_lattice_preset(preset);
            return;
        }
        self.push_undo_checkpoint();
        let next = Self::load_from_cairn_project(summary);
        self.domain = super::super::defs::modes::EditorDomain::Cairn;
        self.workflow_name = next.workflow_name;
        self.graph = next.graph;
        self.meta = next.meta;
        self.next_slug_seq = next.next_slug_seq;
        self.export_format = super::super::defs::modes::ExportFormat::Markdown;
        self.last_error = None;
        self.last_status = next.last_status;
        self.finish_graph_replacement();
    }

    /// Replace current graph with a validated imported [`super::GraphEditorState`] while preserving
    /// undo history and resetting any active wiring session.
    pub fn replace_from_imported(&mut self, next: Self) {
        self.push_undo_checkpoint();
        self.domain = next.domain;
        self.workflow_name = next.workflow_name;
        self.graph = next.graph;
        self.graph.dag_mode = true;
        self.meta = next.meta;
        self.layout_direction = next.layout_direction;
        self.next_slug_seq = next.next_slug_seq;
        self.export_format = next.export_format.normalize_for_domain(next.domain);
        self.last_error = None;
        self.last_status = next.last_status;
        self.finish_graph_replacement();
    }

    /// Record a snapshot on the bounded undo stack and clear redo history.
    pub fn push_undo_checkpoint(&mut self) {
        if self.undo_stack.len() >= crate::blueprint::MAX_UNDO_DEPTH {
            let _evicted = self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(self.capture_snapshot());
        self.redo_stack.clear();
    }

    /// Add a new node of `kind` with `label` and `detail`, positioned cleanly near existing nodes.
    pub fn add_node(
        &mut self,
        kind: super::super::defs::pkg::EditorNodeKind,
        label: impl Into<String>,
        detail: impl Into<String>,
    ) -> rat_nodegraph::model::NodeId {
        self.push_undo_checkpoint();
        let label_str = label.into();
        let detail_str = detail.into();
        let slug = self.generate_unique_slug(kind, &label_str);
        let timeout_ms = if self.domain == super::super::defs::modes::EditorDomain::Lattice {
            crate::blueprint::DEFAULT_LATTICE_TIMEOUT_MS
        } else {
            0
        };
        let id = self.insert_node_raw(super::NodeInsertSpec {
            slug: &slug,
            kind,
            label: &label_str,
            detail: &detail_str,
            profile: kind.default_profile(),
            timeout_ms,
            completed: false,
        });

        let (x, y) = self.next_new_node_position(id);
        if let Some(node) = self.graph.node_mut(id) {
            node.x = rat_nodegraph::layout::snap_to_grid(
                x,
                super::super::defs::limits::LAYOUT_GRID_SIZE,
            );
            node.y = rat_nodegraph::layout::snap_to_grid(
                y,
                super::super::defs::limits::LAYOUT_GRID_SIZE,
            );
        }

        self.cancel_wiring_silent();
        self.sync_interaction();
        self.select_node(id, false);
        self.last_error = None;
        self.last_status = Some(format!("Added {} node '{label_str}'.", kind.label()));
        id
    }

    /// Delete the currently selected node(s) or selected edge. Returns `true` if anything was deleted.
    pub fn delete_selected(&mut self) -> bool {
        if let Some(edge_id) = self.selected_edge() {
            return self.disconnect_edge(edge_id).is_ok();
        }

        let targets = self.selected_target_nodes();
        if targets.is_empty() {
            return false;
        }

        self.push_undo_checkpoint();
        let mut removed = 0usize;
        for id in targets {
            if self.graph.remove_node(id).is_ok() {
                self.meta.remove(&id);
                removed = removed.saturating_add(1);
            }
        }
        if removed == 0 {
            let _reverted = self.undo_stack.pop_back();
            return false;
        }

        self.cancel_wiring_silent();
        self.sync_interaction();
        self.last_error = None;
        self.last_status = Some(format!("Deleted {removed} node(s)."));
        true
    }

    /// Undo the previous graph mutation.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        if self.redo_stack.len() >= super::super::defs::limits::MAX_UNDO_DEPTH {
            let _evicted = self.redo_stack.pop_front();
        }
        self.redo_stack.push_back(self.capture_snapshot());
        self.apply_snapshot(prev);
        self.last_error = None;
        self.last_status = Some("Undid last change.".to_owned());
        true
    }

    /// Redo the most recently undone graph mutation.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop_back() else {
            return false;
        };
        if self.undo_stack.len() >= super::super::defs::limits::MAX_UNDO_DEPTH {
            let _evicted = self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(self.capture_snapshot());
        self.apply_snapshot(next);
        self.last_error = None;
        self.last_status = Some("Redid change.".to_owned());
        true
    }

    fn capture_snapshot(&self) -> super::EditorSnapshot {
        super::EditorSnapshot {
            domain: self.domain,
            workflow_name: self.workflow_name.clone(),
            graph: self.graph.clone(),
            meta: self.meta.clone(),
            layout_direction: self.layout_direction,
            export_format: self.export_format,
            next_slug_seq: self.next_slug_seq,
        }
    }

    fn finish_graph_replacement(&mut self) {
        self.cancel_wiring_silent();
        self.sync_interaction();
        if let Some(first) = self.graph.node_ids().first().copied() {
            self.select_node(first, false);
        } else {
            self.clear_selection();
        }
    }

    fn selected_target_nodes(&self) -> Vec<rat_nodegraph::model::NodeId> {
        let Some(interaction) = self.interaction.as_ref() else {
            return Vec::new();
        };
        if !interaction.selected().is_empty() {
            interaction.selected().iter().copied().collect()
        } else if let Some(focused) = interaction.focused() {
            vec![focused]
        } else {
            Vec::new()
        }
    }
}
