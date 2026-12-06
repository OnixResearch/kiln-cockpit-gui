//! Core visual editor state container, undo snapshot, and read-only queries.

mod camera;
mod cmds;
mod intake;
mod kernel;
mod ops;
mod seeds;
mod topo;

pub use seeds::LatticePreset;

/// Snapshot stored in the bounded undo/redo stack.
#[derive(Clone, Debug)]
pub(super) struct EditorSnapshot {
    pub(super) domain: super::defs::modes::EditorDomain,
    pub(super) workflow_name: String,
    pub(super) graph: rat_nodegraph::model::Graph,
    pub(super) meta:
        std::collections::BTreeMap<rat_nodegraph::model::NodeId, super::defs::records::NodeMeta>,
    pub(super) layout_direction: rat_nodegraph::layout::LayoutDirection,
    pub(super) export_format: super::defs::modes::ExportFormat,
    pub(super) next_slug_seq: u64,
}

/// Parameter bundle for inserting one typed node and its metadata into the graph.
#[derive(Clone, Copy, Debug)]
pub(in crate::blueprint) struct NodeInsertSpec<'a> {
    pub(in crate::blueprint) slug: &'a str,
    pub(in crate::blueprint) kind: super::defs::pkg::EditorNodeKind,
    pub(in crate::blueprint) label: &'a str,
    pub(in crate::blueprint) detail: &'a str,
    pub(in crate::blueprint) profile: &'a str,
    pub(in crate::blueprint) timeout_ms: u64,
    pub(in crate::blueprint) completed: bool,
}

/// Pure Cairn & Lattice Visual Editor state wrapping `rat-nodegraph`.
#[derive(Clone, Debug)]
pub struct GraphEditorState {
    pub domain: super::defs::modes::EditorDomain,
    pub workflow_name: String,
    pub(in crate::blueprint) graph: rat_nodegraph::model::Graph,
    pub(in crate::blueprint) meta:
        std::collections::BTreeMap<rat_nodegraph::model::NodeId, super::defs::records::NodeMeta>,
    pub(super) graph_generation: u64,
    pub(super) interaction: Option<rat_nodegraph::interaction::NodeGraphInteractionState>,
    pub layout_direction: rat_nodegraph::layout::LayoutDirection,
    pub(super) next_slug_seq: u64,
    pub(super) undo_stack: std::collections::VecDeque<EditorSnapshot>,
    pub(super) redo_stack: std::collections::VecDeque<EditorSnapshot>,
    pub last_error: Option<String>,
    pub last_status: Option<String>,
    pub export_format: super::defs::modes::ExportFormat,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl Default for GraphEditorState {
    fn default() -> Self {
        Self::new(super::defs::modes::EditorDomain::Lattice)
    }
}

pub(super) const fn default_interaction_policy()
-> rat_nodegraph::interaction::NodeGraphInteractionPolicy {
    rat_nodegraph::interaction::NodeGraphInteractionPolicy {
        traversal: rat_nodegraph::interaction::NodeGraphTraversalPolicy::Wrap,
        focus_selection: rat_nodegraph::interaction::NodeGraphFocusSelectionPolicy::Replace,
        wiring_commit: rat_nodegraph::interaction::WiringCommitPolicy::Close,
        max_selection_candidates: rat_nodegraph::interaction::MAX_SELECTION_CANDIDATES,
    }
}

impl GraphEditorState {
    /// Construct a fresh visual editor initialized with the starter template for `domain`.
    #[must_use]
    pub fn new(domain: super::defs::modes::EditorDomain) -> Self {
        match domain {
            super::defs::modes::EditorDomain::Lattice => Self::new_lattice_template(),
            super::defs::modes::EditorDomain::Cairn => Self::new_cairn_template(),
        }
    }

    pub(in crate::blueprint) fn empty(
        domain: super::defs::modes::EditorDomain,
        workflow_name: impl Into<String>,
    ) -> Self {
        let mut graph = rat_nodegraph::model::Graph::new();
        graph.dag_mode = true;
        let interaction = rat_nodegraph::interaction::NodeGraphSnapshot::from_graph(1, &graph)
            .ok()
            .map(|snapshot| {
                rat_nodegraph::interaction::NodeGraphInteractionState::new(
                    snapshot,
                    default_interaction_policy(),
                )
            });
        Self {
            domain,
            workflow_name: workflow_name.into(),
            graph,
            meta: std::collections::BTreeMap::new(),
            graph_generation: 1,
            interaction,
            layout_direction: rat_nodegraph::layout::LayoutDirection::LeftToRight,
            next_slug_seq: 1,
            undo_stack: std::collections::VecDeque::new(),
            redo_stack: std::collections::VecDeque::new(),
            last_error: None,
            last_status: None,
            export_format: match domain {
                super::defs::modes::EditorDomain::Lattice => {
                    super::defs::modes::ExportFormat::Nickel
                }
                super::defs::modes::EditorDomain::Cairn => {
                    super::defs::modes::ExportFormat::Markdown
                }
            },
            pan_x: 36.0,
            pan_y: 36.0,
            zoom: 1.0,
        }
    }

    /// Access the underlying pure `rat-nodegraph` graph model.
    #[must_use]
    pub const fn graph(&self) -> &rat_nodegraph::model::Graph {
        &self.graph
    }

    /// Retrieve domain metadata for `node_id`.
    #[must_use]
    pub fn meta(
        &self,
        node_id: rat_nodegraph::model::NodeId,
    ) -> Option<&crate::blueprint::NodeMeta> {
        self.meta.get(&node_id)
    }

    /// Currently focused/primary selected node, if any.
    #[must_use]
    pub fn selected_node(&self) -> Option<rat_nodegraph::model::NodeId> {
        let interaction = self.interaction.as_ref()?;
        interaction
            .focused()
            .filter(|id| self.graph.node(*id).is_some())
            .or_else(|| {
                interaction
                    .selected()
                    .iter()
                    .copied()
                    .find(|id| self.graph.node(*id).is_some())
            })
    }

    /// Currently selected edge, if any.
    #[must_use]
    pub fn selected_edge(&self) -> Option<super::defs::limits::EdgeId> {
        self.interaction.as_ref()?.selected_edge()
    }

    /// Active wiring source port when user is mid-wire.
    #[must_use]
    pub fn wiring_source(&self) -> Option<rat_nodegraph::model::PortId> {
        let interaction = self.interaction.as_ref()?;
        match interaction.session() {
            rat_nodegraph::interaction::NodeGraphSession::Wiring { source, .. } => Some(source),
            rat_nodegraph::interaction::NodeGraphSession::Normal => None,
        }
    }

    /// Whether undo is available.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Whether redo is available.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Undo stack length (for tests).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    /// Layout config aligned to world-space card dimensions.
    #[must_use]
    pub fn layout_config(&self) -> rat_nodegraph::layout::LayoutConfig {
        rat_nodegraph::layout::LayoutConfig {
            direction: self.layout_direction,
            h_spacing: crate::blueprint::LAYOUT_H_SPACING,
            v_spacing: crate::blueprint::LAYOUT_V_SPACING,
            grid_size: crate::blueprint::LAYOUT_GRID_SIZE,
            node_width: crate::blueprint::LAYOUT_NODE_WIDTH,
            node_height: crate::blueprint::LAYOUT_NODE_HEIGHT,
            partial: false,
        }
    }
}
