//! Wiring, selection, node movement, property editing, and layout operations.

impl super::GraphEditorState {
    /// Connect `from_port` (Output) to `to_port` (Input) using `rat-nodegraph`'s typed-port
    /// and DAG cycle validation, rejecting duplicates cleanly.
    pub fn connect_ports(
        &mut self,
        from_port: rat_nodegraph::model::PortId,
        to_port: rat_nodegraph::model::PortId,
    ) -> Result<super::super::defs::limits::EdgeId, rat_nodegraph::model::GraphError> {
        if self
            .graph
            .edges()
            .iter()
            .any(|e| e.source == from_port && e.target == to_port)
        {
            self.last_error = Some("Edge already exists between those ports.".to_owned());
            return Ok(super::super::defs::limits::EdgeId {
                source: from_port,
                target: to_port,
            });
        }

        if let Err(err) = self.graph.validate_edge(from_port, to_port) {
            self.last_error = Some(format!("Wire rejected: {err}"));
            return Err(err);
        }

        self.push_undo_checkpoint();
        match self.graph.add_edge(from_port, to_port) {
            Ok(()) => {
                self.sync_interaction();
                let edge_id = super::super::defs::limits::EdgeId {
                    source: from_port,
                    target: to_port,
                };
                self.last_error = None;
                self.last_status = Some(format!("Connected {from_port} -> {to_port}."));
                Ok(edge_id)
            }
            Err(err) => {
                let _reverted = self.undo_stack.pop_back();
                self.last_error = Some(format!("Wire rejected: {err}"));
                Err(err)
            }
        }
    }

    /// Begin a semantic wiring session from an output port via `rat-nodegraph::interaction`.
    pub fn start_wiring(&mut self, source: rat_nodegraph::model::PortId) -> Result<(), String> {
        let Some(interaction) = self.interaction.as_mut() else {
            let msg = format!("Cannot start wire from {source}: interaction state unavailable.");
            self.last_error = Some(msg.clone());
            return Err(msg);
        };
        let transition = rat_nodegraph::interaction::reduce_nodegraph(
            interaction,
            rat_nodegraph::interaction::NodeGraphMessage::StartWiring {
                source,
                graph_generation: self.graph_generation,
            },
        );
        if transition.kind == rat_nodegraph::interaction::NodeGraphTransitionKind::Rejected {
            let msg = format!("Cannot start wire from {source}: select an OUTPUT port first.");
            self.last_error = Some(msg.clone());
            return Err(msg);
        }
        self.last_error = None;
        self.last_status = Some(format!(
            "Wiring from {source} — click a compatible input port."
        ));
        Ok(())
    }

    /// Cancel any active wiring session via `rat-nodegraph::interaction`.
    pub fn cancel_wiring(&mut self) {
        if let Some(interaction) = self.interaction.as_mut() {
            let _transition = rat_nodegraph::interaction::reduce_nodegraph(
                interaction,
                rat_nodegraph::interaction::NodeGraphMessage::Cancel,
            );
        }
        self.last_status = Some("Wiring cancelled.".to_owned());
    }

    /// Complete the active wiring session onto `target` (Input) using both `rat-nodegraph`'s
    /// `validate_edge` and `reduce_nodegraph(CommitWiring)`.
    pub fn commit_wiring(
        &mut self,
        target: rat_nodegraph::model::PortId,
    ) -> Result<super::super::defs::limits::EdgeId, rat_nodegraph::model::GraphError> {
        let Some(source) = self.wiring_source() else {
            return Err(rat_nodegraph::model::GraphError::PortNotFound(target));
        };
        let validation = self.graph.validate_edge(source, target);
        let is_graph_accepted = validation.is_ok();
        if let Some(interaction) = self.interaction.as_mut() {
            let _transition = rat_nodegraph::interaction::reduce_nodegraph(
                interaction,
                rat_nodegraph::interaction::NodeGraphMessage::CommitWiring {
                    target,
                    graph_accepts: is_graph_accepted,
                    graph_generation: self.graph_generation,
                },
            );
        }
        // Ensure the wiring session always closes even if a preceding move bumped `graph_generation`.
        self.cancel_wiring_silent();
        match validation {
            Ok(()) => self.connect_ports(source, target),
            Err(err) => {
                self.last_error = Some(format!("Wire rejected: {err}"));
                Err(err)
            }
        }
    }

    /// Remove an edge by [`crate::blueprint::EdgeId`].
    pub fn disconnect_edge(
        &mut self,
        edge_id: super::super::defs::limits::EdgeId,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        self.push_undo_checkpoint();
        match self.graph.remove_edge(edge_id.source, edge_id.target) {
            Ok(()) => {
                self.sync_interaction();
                self.last_error = None;
                self.last_status = Some(format!(
                    "Disconnected {} -> {}.",
                    edge_id.source, edge_id.target
                ));
                Ok(())
            }
            Err(err) => {
                let _reverted = self.undo_stack.pop_back();
                self.last_error = Some(format!("Unwire failed: {err}"));
                Err(err)
            }
        }
    }

    /// Select a node through the `rat-nodegraph` semantic reducer.
    pub fn select_node(&mut self, node_id: rat_nodegraph::model::NodeId, is_additive: bool) {
        if let Some(interaction) = self.interaction.as_mut() {
            let _transition = rat_nodegraph::interaction::reduce_nodegraph(
                interaction,
                rat_nodegraph::interaction::NodeGraphMessage::SelectNode {
                    id: node_id,
                    additive: is_additive,
                    graph_generation: self.graph_generation,
                },
            );
        }
    }

    /// Clear node/edge selection through the `rat-nodegraph` semantic reducer.
    pub fn clear_selection(&mut self) {
        if let Some(interaction) = self.interaction.as_mut() {
            let _transition = rat_nodegraph::interaction::reduce_nodegraph(
                interaction,
                rat_nodegraph::interaction::NodeGraphMessage::ClearSelection {
                    graph_generation: self.graph_generation,
                },
            );
        }
    }

    /// Move `node_id` to `(x, y)` (undoable).
    pub fn move_node(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
        x: i32,
        y: i32,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        if self.graph.node(node_id).is_none() {
            return Err(rat_nodegraph::model::GraphError::NodeNotFound(node_id));
        }
        self.push_undo_checkpoint();
        self.move_node_live(node_id, x, y)
    }

    /// Snap `node_id` to the configured grid using [`Self::move_node`].
    pub fn snap_node_to_grid(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        let Some((x, y)) = self.graph.node(node_id).map(|n| (n.x, n.y)) else {
            return Err(rat_nodegraph::model::GraphError::NodeNotFound(node_id));
        };
        let grid = super::super::defs::limits::LAYOUT_GRID_SIZE;
        self.move_node(
            node_id,
            rat_nodegraph::layout::snap_to_grid(x, grid),
            rat_nodegraph::layout::snap_to_grid(y, grid),
        )
    }

    /// Move `node_id` to `(x, y)` without pushing a new undo entry (used during interactive drag
    /// after calling [`Self::push_undo_checkpoint`] on drag start).
    pub fn move_node_live(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
        x: i32,
        y: i32,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        let Some(node) = self.graph.node_mut(node_id) else {
            return Err(rat_nodegraph::model::GraphError::NodeNotFound(node_id));
        };
        node.x = x;
        node.y = y;
        self.sync_interaction();
        Ok(())
    }

    /// Update a node's display label and detail/command body (undoable).
    pub fn update_node_properties(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
        label: impl Into<String>,
        detail: impl Into<String>,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        if self.graph.node(node_id).is_none() {
            return Err(rat_nodegraph::model::GraphError::NodeNotFound(node_id));
        }
        self.push_undo_checkpoint();
        if let Some(node) = self.graph.node_mut(node_id) {
            node.label = label.into();
        }
        if let Some(meta) = self.meta.get_mut(&node_id) {
            meta.detail = detail.into();
        }
        self.last_error = None;
        Ok(())
    }

    /// Update a node's deterministic export slug, profile, and timeout_ms.
    pub fn update_node_metadata(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
        slug: impl Into<String>,
        profile: impl Into<String>,
        timeout_ms: u64,
    ) -> Result<(), rat_nodegraph::model::GraphError> {
        if self.graph.node(node_id).is_none() {
            return Err(rat_nodegraph::model::GraphError::NodeNotFound(node_id));
        }
        self.push_undo_checkpoint();
        if let Some(meta) = self.meta.get_mut(&node_id) {
            meta.slug = slug.into();
            meta.profile = profile.into();
            meta.timeout_ms = timeout_ms;
        }
        self.last_error = None;
        Ok(())
    }

    /// Run `rat_nodegraph::layout::auto_layout` (Sugiyama layered layout) on the graph.
    pub fn run_auto_layout(&mut self) {
        self.push_undo_checkpoint();
        self.apply_sugiyama_layout();
    }

    /// Toggle Sugiyama layout direction (`LeftToRight` <-> `TopToBottom`) and re-layout.
    pub fn toggle_layout_direction(&mut self) {
        self.push_undo_checkpoint();
        self.layout_direction = match self.layout_direction {
            rat_nodegraph::layout::LayoutDirection::LeftToRight => {
                rat_nodegraph::layout::LayoutDirection::TopToBottom
            }
            rat_nodegraph::layout::LayoutDirection::TopToBottom => {
                rat_nodegraph::layout::LayoutDirection::LeftToRight
            }
        };
        self.apply_sugiyama_layout();
    }

    fn apply_sugiyama_layout(&mut self) {
        let cfg = self.layout_config();
        rat_nodegraph::layout::auto_layout(&mut self.graph, &cfg);
        self.fit_to_viewport(
            crate::views::editor::DEFAULT_FIT_WIDTH,
            crate::views::editor::DEFAULT_FIT_HEIGHT,
        );
        self.cancel_wiring_silent();
        self.sync_interaction();
        self.last_error = None;
        let dir_label = match self.layout_direction {
            rat_nodegraph::layout::LayoutDirection::LeftToRight => "Left -> Right",
            rat_nodegraph::layout::LayoutDirection::TopToBottom => "Top -> Bottom",
        };
        self.last_status = Some(format!("Applied Sugiyama auto-layout ({dir_label})."));
    }
}
