//! Pure, Ratatui-free nodegraph interaction behavior.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Graph, NodeId, PortDirection, PortId};

// r[impl nodegraph_interaction.model]
// r[impl nodegraph_interaction.reducer]
// r[impl nodegraph_interaction.policy]
// r[impl nodegraph_interaction.projection]
// r[impl nodegraph_interaction.authority]
// r[impl nodegraph_interaction.promotion]

/// Maximum nodes accepted by one interaction snapshot.
pub const MAX_INTERACTION_NODES: usize = 1_024;
/// Maximum ports accepted by one interaction snapshot.
pub const MAX_INTERACTION_PORTS: usize = 4_096;
/// Maximum edges accepted by one interaction snapshot.
pub const MAX_INTERACTION_EDGES: usize = 4_096;
/// Maximum identities accepted by one selection message.
pub const MAX_SELECTION_CANDIDATES: usize = 1_024;
/// Maximum absolute canvas delta in one move proposal.
pub const MAX_MOVE_DELTA: i32 = 1_000_000;

/// Stable edge identity used by interaction state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphEdgeId {
    /// Output port identity.
    pub source: PortId,
    /// Input port identity.
    pub target: PortId,
}

/// One graph node fact required by interaction behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractionNode {
    /// Stable node identity.
    pub id: NodeId,
    /// Current canvas horizontal position used only for deterministic traversal and proposals.
    pub x: i32,
    /// Current canvas vertical position used only for deterministic traversal and proposals.
    pub y: i32,
    /// Stable input port identities.
    pub inputs: Vec<PortId>,
    /// Stable output port identities.
    pub outputs: Vec<PortId>,
}

/// One graph port fact required by interaction behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractionPort {
    /// Stable port identity.
    pub id: PortId,
    /// Owning node identity.
    pub owner: NodeId,
    /// Input or output role.
    pub direction: PortDirection,
}

/// Bounded immutable graph facts accepted by the interaction reducer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeGraphSnapshot {
    generation: u64,
    nodes: BTreeMap<NodeId, InteractionNode>,
    ports: BTreeMap<PortId, InteractionPort>,
    edges: BTreeSet<GraphEdgeId>,
}

impl NodeGraphSnapshot {
    /// Builds a bounded snapshot from the graph authority.
    pub fn from_graph(generation: u64, graph: &Graph) -> Result<Self, NodeGraphDiagnostic> {
        let node_count = graph.node_count();
        let edge_count = graph.edge_count();
        if node_count > MAX_INTERACTION_NODES {
            return Err(NodeGraphDiagnostic::new(
                NodeGraphDiagnosticCode::SnapshotTooLarge,
                "nodes",
            ));
        }
        if edge_count > MAX_INTERACTION_EDGES {
            return Err(NodeGraphDiagnostic::new(
                NodeGraphDiagnosticCode::SnapshotTooLarge,
                "edges",
            ));
        }
        let mut nodes = BTreeMap::new();
        let mut ports = BTreeMap::new();
        for node in graph.nodes() {
            let interaction = InteractionNode {
                id: node.id,
                x: node.x,
                y: node.y,
                inputs: node.input_ports.iter().map(|port| port.id).collect(),
                outputs: node.output_ports.iter().map(|port| port.id).collect(),
            };
            for port in node.input_ports.iter().chain(&node.output_ports) {
                ports.insert(
                    port.id,
                    InteractionPort {
                        id: port.id,
                        owner: node.id,
                        direction: port.direction,
                    },
                );
            }
            nodes.insert(node.id, interaction);
        }
        if ports.len() > MAX_INTERACTION_PORTS {
            return Err(NodeGraphDiagnostic::new(
                NodeGraphDiagnosticCode::SnapshotTooLarge,
                "ports",
            ));
        }
        let edges = graph
            .edges()
            .iter()
            .map(|edge| GraphEdgeId {
                source: edge.source,
                target: edge.target,
            })
            .collect();
        Ok(Self {
            generation,
            nodes,
            ports,
            edges,
        })
    }

    /// Returns the graph generation bound to these facts.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns one node fact.
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&InteractionNode> {
        self.nodes.get(&id)
    }

    /// Returns one port fact.
    #[must_use]
    pub fn port(&self, id: PortId) -> Option<&InteractionPort> {
        self.ports.get(&id)
    }

    /// Returns whether one accepted edge exists.
    #[must_use]
    pub fn contains_edge(&self, id: GraphEdgeId) -> bool {
        self.edges.contains(&id)
    }
}

/// Traversal behavior at the final node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeGraphTraversalPolicy {
    /// Continue at the first node.
    Wrap,
    /// Remain at the final node.
    Clamp,
}

/// Selection behavior for non-additive focus traversal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeGraphFocusSelectionPolicy {
    /// Replace selection with the newly focused node.
    Replace,
    /// Preserve selection while focus moves.
    Preserve,
}

/// Wiring-session behavior after commit proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WiringCommitPolicy {
    /// Close the semantic wiring session after a proposal.
    Close,
    /// Keep the session until a proposal result or cancellation arrives.
    PreserveUntilResult,
}

/// Explicit bounded interaction policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeGraphInteractionPolicy {
    /// Node traversal boundary behavior.
    pub traversal: NodeGraphTraversalPolicy,
    /// Focus-to-selection behavior.
    pub focus_selection: NodeGraphFocusSelectionPolicy,
    /// Wiring commit behavior.
    pub wiring_commit: WiringCommitPolicy,
    /// Maximum selection identities accepted in one message.
    pub max_selection_candidates: usize,
}

impl Default for NodeGraphInteractionPolicy {
    fn default() -> Self {
        Self {
            traversal: NodeGraphTraversalPolicy::Wrap,
            focus_selection: NodeGraphFocusSelectionPolicy::Replace,
            wiring_commit: WiringCommitPolicy::Close,
            max_selection_candidates: MAX_SELECTION_CANDIDATES,
        }
    }
}

/// Finite semantic interaction session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeGraphSession {
    /// No semantic session is active.
    Normal,
    /// A wire begins at one accepted output port.
    Wiring {
        /// Stable source output port.
        source: PortId,
        /// Graph generation at session start.
        source_generation: u64,
    },
}

/// Accepted semantic nodegraph interaction state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeGraphInteractionState {
    snapshot: NodeGraphSnapshot,
    selected: BTreeSet<NodeId>,
    focused: Option<NodeId>,
    focused_port: Option<PortId>,
    selected_edge: Option<GraphEdgeId>,
    session: NodeGraphSession,
    policy: NodeGraphInteractionPolicy,
}

impl NodeGraphInteractionState {
    /// Creates an empty accepted interaction state for one graph snapshot.
    #[must_use]
    pub fn new(snapshot: NodeGraphSnapshot, policy: NodeGraphInteractionPolicy) -> Self {
        Self {
            snapshot,
            selected: BTreeSet::new(),
            focused: None,
            focused_port: None,
            selected_edge: None,
            session: NodeGraphSession::Normal,
            policy,
        }
    }

    /// Returns accepted graph facts.
    #[must_use]
    pub const fn snapshot(&self) -> &NodeGraphSnapshot {
        &self.snapshot
    }

    /// Returns selected node identities.
    #[must_use]
    pub const fn selected(&self) -> &BTreeSet<NodeId> {
        &self.selected
    }

    /// Returns focused node identity.
    #[must_use]
    pub const fn focused(&self) -> Option<NodeId> {
        self.focused
    }

    /// Returns focused wiring target identity.
    #[must_use]
    pub const fn focused_port(&self) -> Option<PortId> {
        self.focused_port
    }

    /// Returns selected edge identity.
    #[must_use]
    pub const fn selected_edge(&self) -> Option<GraphEdgeId> {
        self.selected_edge
    }

    /// Returns the finite semantic session.
    #[must_use]
    pub const fn session(&self) -> NodeGraphSession {
        self.session
    }
}

/// Renderer-neutral semantic interaction message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeGraphMessage {
    /// Select or toggle one node from an adapter-validated hit.
    SelectNode {
        /// Stable hit identity.
        id: NodeId,
        /// Whether to toggle instead of replace selection.
        additive: bool,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Replace selection with bounded semantic candidates.
    SelectMany {
        /// Stable candidate identities.
        ids: Vec<NodeId>,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Clear node, edge, port, and focus selection.
    ClearSelection {
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Focus one known node.
    FocusNode {
        /// Stable node identity.
        id: NodeId,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Select one current graph edge.
    SelectEdge {
        /// Stable edge identity.
        id: GraphEdgeId,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Start wiring from one current output port.
    StartWiring {
        /// Stable source port.
        source: PortId,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Focus one current input port as a possible target.
    FocusPort {
        /// Stable target port.
        target: PortId,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Propose a wire to a current graph-validated target.
    CommitWiring {
        /// Stable target input port.
        target: PortId,
        /// Result of current graph topology and compatibility validation.
        graph_accepts: bool,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Cancel the current semantic session.
    Cancel,
    /// Move focus through pure traversal order.
    TraverseNext {
        /// Preserve current selection while focus moves.
        extend_selection: bool,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Propose activation of the focused node.
    Activate {
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Propose deletion of the selected edge.
    DeleteSelectedEdge {
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Propose moving all selected nodes by a semantic canvas delta.
    MoveSelected {
        /// Horizontal canvas delta.
        delta_x: i32,
        /// Vertical canvas delta.
        delta_y: i32,
        /// Graph generation observed by the adapter.
        graph_generation: u64,
    },
    /// Atomically replace accepted graph facts and repair identities.
    ReplaceGraph {
        /// Newer bounded graph snapshot.
        snapshot: NodeGraphSnapshot,
    },
    /// Report caller acceptance or rejection of a prior proposal.
    ProposalResult {
        /// Whether graph and application authorities accepted the proposal.
        accepted: bool,
    },
}

/// Caller-owned proposal or notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeGraphIntent {
    /// Selection changed inside interaction state.
    SelectionChanged(Vec<NodeId>),
    /// Create an edge only after current graph and application validation.
    CreateEdge(GraphEdgeId),
    /// Delete an edge only after current graph and application validation.
    DeleteEdge(GraphEdgeId),
    /// Move one node only after current graph and application validation.
    MoveNode {
        /// Stable node identity.
        node: NodeId,
        /// Proposed absolute canvas horizontal position.
        x: i32,
        /// Proposed absolute canvas vertical position.
        y: i32,
    },
    /// Activate one node through caller-owned behavior.
    ActivateNode(NodeId),
    /// A semantic session was cancelled.
    Cancelled,
}

/// Stable diagnostic code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NodeGraphDiagnosticCode {
    /// Snapshot or semantic candidates exceed a fixed bound.
    SnapshotTooLarge,
    /// One movement delta exceeds its fixed bound.
    MoveDeltaTooLarge,
    /// Message graph generation differs from accepted facts.
    StaleGeneration,
    /// Node identity is absent.
    UnknownNode,
    /// Port identity is absent or has the wrong role.
    InvalidPort,
    /// Edge identity is absent.
    UnknownEdge,
    /// Wiring commit has no current wiring session.
    NoWiringSession,
    /// Current graph topology validation rejected a proposal.
    GraphRejected,
    /// No selected or focused identity can satisfy the message.
    NoTarget,
}

/// One deterministic rejected-message diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeGraphDiagnostic {
    /// Stable code.
    pub code: NodeGraphDiagnosticCode,
    /// Stable identity or field subject.
    pub subject: String,
}

impl NodeGraphDiagnostic {
    fn new(code: NodeGraphDiagnosticCode, subject: &str) -> Self {
        Self {
            code,
            subject: subject.chars().take(128).collect(),
        }
    }
}

/// Transition classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeGraphTransitionKind {
    /// State or caller output changed.
    Accepted,
    /// Valid message changed nothing.
    Ignored,
    /// Invalid message preserved accepted state.
    Rejected,
}

/// Complete deterministic interaction outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeGraphTransition {
    /// Accepted, ignored, or rejected classification.
    pub kind: NodeGraphTransitionKind,
    /// Caller-owned proposals and notifications.
    pub intents: Vec<NodeGraphIntent>,
    /// Rejection diagnostics.
    pub diagnostics: Vec<NodeGraphDiagnostic>,
}

impl NodeGraphTransition {
    /// Creates a state-preserving rejection from snapshot or adapter validation.
    #[must_use]
    pub fn from_diagnostic(diagnostic: NodeGraphDiagnostic) -> Self {
        Self {
            kind: NodeGraphTransitionKind::Rejected,
            intents: vec![],
            diagnostics: vec![diagnostic],
        }
    }
}

/// Applies one semantic message without renderer or application authority.
#[must_use]
pub fn reduce_nodegraph(
    state: &mut NodeGraphInteractionState,
    message: NodeGraphMessage,
) -> NodeGraphTransition {
    match message {
        NodeGraphMessage::SelectNode {
            id,
            additive,
            graph_generation,
        } => {
            if let Some(rejection) = check_generation(state, graph_generation) {
                return rejection;
            }
            if state.snapshot.node(id).is_none() {
                return rejected(NodeGraphDiagnosticCode::UnknownNode, &id.to_string());
            }
            if additive && !state.selected.insert(id) {
                state.selected.remove(&id);
            }
            if !additive {
                state.selected.clear();
                state.selected.insert(id);
            }
            state.focused = Some(id);
            state.selected_edge = None;
            accepted(vec![NodeGraphIntent::SelectionChanged(
                state.selected.iter().copied().collect(),
            )])
        }
        NodeGraphMessage::SelectMany {
            ids,
            graph_generation,
        } => select_many(state, ids, graph_generation),
        NodeGraphMessage::ClearSelection { graph_generation } => {
            if let Some(rejection) = check_generation(state, graph_generation) {
                return rejection;
            }
            if state.selected.is_empty() && state.focused.is_none() && state.selected_edge.is_none()
            {
                return ignored();
            }
            state.selected.clear();
            state.focused = None;
            state.focused_port = None;
            state.selected_edge = None;
            accepted(vec![NodeGraphIntent::SelectionChanged(vec![])])
        }
        NodeGraphMessage::FocusNode {
            id,
            graph_generation,
        } => {
            if let Some(rejection) = check_generation(state, graph_generation) {
                return rejection;
            }
            if state.snapshot.node(id).is_none() {
                return rejected(NodeGraphDiagnosticCode::UnknownNode, &id.to_string());
            }
            if state.focused == Some(id) {
                ignored()
            } else {
                state.focused = Some(id);
                accepted(vec![])
            }
        }
        NodeGraphMessage::SelectEdge {
            id,
            graph_generation,
        } => {
            if let Some(rejection) = check_generation(state, graph_generation) {
                return rejection;
            }
            if !state.snapshot.contains_edge(id) {
                return rejected(NodeGraphDiagnosticCode::UnknownEdge, "edge");
            }
            state.selected_edge = Some(id);
            state.selected.clear();
            state.focused = None;
            accepted(vec![NodeGraphIntent::SelectionChanged(vec![])])
        }
        NodeGraphMessage::StartWiring {
            source,
            graph_generation,
        } => start_wiring(state, source, graph_generation),
        NodeGraphMessage::FocusPort {
            target,
            graph_generation,
        } => focus_port(state, target, graph_generation),
        NodeGraphMessage::CommitWiring {
            target,
            graph_accepts,
            graph_generation,
        } => commit_wiring(state, target, graph_accepts, graph_generation),
        NodeGraphMessage::Cancel => {
            if state.session == NodeGraphSession::Normal && state.focused_port.is_none() {
                return ignored();
            }
            state.session = NodeGraphSession::Normal;
            state.focused_port = None;
            accepted(vec![NodeGraphIntent::Cancelled])
        }
        NodeGraphMessage::TraverseNext {
            extend_selection,
            graph_generation,
        } => traverse(state, extend_selection, graph_generation),
        NodeGraphMessage::Activate { graph_generation } => {
            if let Some(rejection) = check_generation(state, graph_generation) {
                return rejection;
            }
            match state.focused {
                Some(id) => accepted(vec![NodeGraphIntent::ActivateNode(id)]),
                None => rejected(NodeGraphDiagnosticCode::NoTarget, "focused"),
            }
        }
        NodeGraphMessage::DeleteSelectedEdge { graph_generation } => {
            if let Some(rejection) = check_generation(state, graph_generation) {
                return rejection;
            }
            let Some(id) = state.selected_edge else {
                return rejected(NodeGraphDiagnosticCode::NoTarget, "edge");
            };
            accepted(vec![NodeGraphIntent::DeleteEdge(id)])
        }
        NodeGraphMessage::MoveSelected {
            delta_x,
            delta_y,
            graph_generation,
        } => move_selected(state, delta_x, delta_y, graph_generation),
        NodeGraphMessage::ReplaceGraph { snapshot } => replace_graph(state, snapshot),
        NodeGraphMessage::ProposalResult {
            accepted: proposal_accepted,
        } => {
            if state.policy.wiring_commit == WiringCommitPolicy::PreserveUntilResult {
                if proposal_accepted {
                    state.session = NodeGraphSession::Normal;
                    state.focused_port = None;
                }
                accepted(vec![])
            } else {
                ignored()
            }
        }
    }
}

fn select_many(
    state: &mut NodeGraphInteractionState,
    ids: Vec<NodeId>,
    generation: u64,
) -> NodeGraphTransition {
    if let Some(rejection) = check_generation(state, generation) {
        return rejection;
    }
    if ids.len() > state.policy.max_selection_candidates || ids.len() > MAX_SELECTION_CANDIDATES {
        return rejected(NodeGraphDiagnosticCode::SnapshotTooLarge, "selection");
    }
    let selected: BTreeSet<_> = ids.into_iter().collect();
    if let Some(unknown) = selected
        .iter()
        .find(|id| state.snapshot.node(**id).is_none())
    {
        return rejected(NodeGraphDiagnosticCode::UnknownNode, &unknown.to_string());
    }
    state.selected = selected;
    state.focused = state.selected.iter().next().copied();
    state.selected_edge = None;
    accepted(vec![NodeGraphIntent::SelectionChanged(
        state.selected.iter().copied().collect(),
    )])
}

fn start_wiring(
    state: &mut NodeGraphInteractionState,
    source: PortId,
    generation: u64,
) -> NodeGraphTransition {
    if let Some(rejection) = check_generation(state, generation) {
        return rejection;
    }
    let Some(port) = state.snapshot.port(source) else {
        return rejected(NodeGraphDiagnosticCode::InvalidPort, &source.to_string());
    };
    if port.direction != PortDirection::Output {
        return rejected(NodeGraphDiagnosticCode::InvalidPort, &source.to_string());
    }
    state.session = NodeGraphSession::Wiring {
        source,
        source_generation: generation,
    };
    state.focused_port = None;
    accepted(vec![])
}

fn focus_port(
    state: &mut NodeGraphInteractionState,
    target: PortId,
    generation: u64,
) -> NodeGraphTransition {
    if let Some(rejection) = check_generation(state, generation) {
        return rejection;
    }
    let Some(port) = state.snapshot.port(target) else {
        return rejected(NodeGraphDiagnosticCode::InvalidPort, &target.to_string());
    };
    if port.direction != PortDirection::Input {
        return rejected(NodeGraphDiagnosticCode::InvalidPort, &target.to_string());
    }
    state.focused_port = Some(target);
    accepted(vec![])
}

fn commit_wiring(
    state: &mut NodeGraphInteractionState,
    target: PortId,
    graph_accepts: bool,
    generation: u64,
) -> NodeGraphTransition {
    if let Some(rejection) = check_generation(state, generation) {
        return rejection;
    }
    let NodeGraphSession::Wiring {
        source,
        source_generation,
    } = state.session
    else {
        return rejected(NodeGraphDiagnosticCode::NoWiringSession, "wiring");
    };
    if source_generation != generation {
        return rejected(NodeGraphDiagnosticCode::StaleGeneration, "wiring");
    }
    let Some(target_port) = state.snapshot.port(target) else {
        return rejected(NodeGraphDiagnosticCode::InvalidPort, &target.to_string());
    };
    if target_port.direction != PortDirection::Input {
        return rejected(NodeGraphDiagnosticCode::InvalidPort, &target.to_string());
    }
    if !graph_accepts {
        return rejected(NodeGraphDiagnosticCode::GraphRejected, "edge");
    }
    if state.policy.wiring_commit == WiringCommitPolicy::Close {
        state.session = NodeGraphSession::Normal;
        state.focused_port = None;
    }
    accepted(vec![NodeGraphIntent::CreateEdge(GraphEdgeId {
        source,
        target,
    })])
}

fn traverse(
    state: &mut NodeGraphInteractionState,
    extend: bool,
    generation: u64,
) -> NodeGraphTransition {
    if let Some(rejection) = check_generation(state, generation) {
        return rejection;
    }
    if let NodeGraphSession::Wiring { source, .. } = state.session {
        let source_owner = state.snapshot.port(source).map(|port| port.owner);
        let targets: Vec<_> = state
            .snapshot
            .ports
            .values()
            .filter(|port| {
                port.direction == PortDirection::Input && Some(port.owner) != source_owner
            })
            .map(|port| port.id)
            .collect();
        let Some(target) = next_identity(&targets, state.focused_port, state.policy.traversal)
        else {
            return rejected(NodeGraphDiagnosticCode::NoTarget, "ports");
        };
        state.focused_port = Some(target);
        return accepted(vec![]);
    }
    let order = traversal_order(&state.snapshot);
    let Some(next) = next_identity(&order, state.focused, state.policy.traversal) else {
        return rejected(NodeGraphDiagnosticCode::NoTarget, "nodes");
    };
    state.focused = Some(next);
    if !extend && state.policy.focus_selection == NodeGraphFocusSelectionPolicy::Replace {
        state.selected.clear();
        state.selected.insert(next);
        accepted(vec![NodeGraphIntent::SelectionChanged(vec![next])])
    } else {
        accepted(vec![])
    }
}

fn next_identity<T: Copy + PartialEq>(
    values: &[T],
    current: Option<T>,
    policy: NodeGraphTraversalPolicy,
) -> Option<T> {
    if values.is_empty() {
        return None;
    }
    let index = current.and_then(|value| values.iter().position(|candidate| *candidate == value));
    let next = match index {
        Some(index) if index.saturating_add(1) < values.len() => index.saturating_add(1),
        Some(index) if policy == NodeGraphTraversalPolicy::Clamp => index,
        _ => 0,
    };
    values.get(next).copied()
}

fn move_selected(
    state: &NodeGraphInteractionState,
    dx: i32,
    dy: i32,
    generation: u64,
) -> NodeGraphTransition {
    if let Some(rejection) = check_generation(state, generation) {
        return rejection;
    }
    if dx.unsigned_abs() > MAX_MOVE_DELTA as u32 || dy.unsigned_abs() > MAX_MOVE_DELTA as u32 {
        return rejected(NodeGraphDiagnosticCode::MoveDeltaTooLarge, "move");
    }
    if state.selected.is_empty() {
        return rejected(NodeGraphDiagnosticCode::NoTarget, "selection");
    }
    let intents = state
        .selected
        .iter()
        .filter_map(|id| state.snapshot.node(*id))
        .map(|node| NodeGraphIntent::MoveNode {
            node: node.id,
            x: node.x.saturating_add(dx),
            y: node.y.saturating_add(dy),
        })
        .collect();
    accepted(intents)
}

fn replace_graph(
    state: &mut NodeGraphInteractionState,
    snapshot: NodeGraphSnapshot,
) -> NodeGraphTransition {
    if snapshot.generation <= state.snapshot.generation {
        return rejected(NodeGraphDiagnosticCode::StaleGeneration, "snapshot");
    }
    state.selected.retain(|id| snapshot.node(*id).is_some());
    if state.focused.is_some_and(|id| snapshot.node(id).is_none()) {
        state.focused = state
            .selected
            .iter()
            .next()
            .copied()
            .or_else(|| traversal_order(&snapshot).first().copied());
    }
    if state
        .selected_edge
        .is_some_and(|id| !snapshot.contains_edge(id))
    {
        state.selected_edge = None;
    }
    let session_valid = match state.session {
        NodeGraphSession::Normal => true,
        NodeGraphSession::Wiring { source, .. } => snapshot
            .port(source)
            .is_some_and(|port| port.direction == PortDirection::Output),
    };
    if !session_valid {
        state.session = NodeGraphSession::Normal;
        state.focused_port = None;
    }
    if state
        .focused_port
        .is_some_and(|id| snapshot.port(id).is_none())
    {
        state.focused_port = None;
    }
    state.snapshot = snapshot;
    accepted(vec![NodeGraphIntent::SelectionChanged(
        state.selected.iter().copied().collect(),
    )])
}

fn check_generation(
    state: &NodeGraphInteractionState,
    generation: u64,
) -> Option<NodeGraphTransition> {
    (generation != state.snapshot.generation)
        .then(|| rejected(NodeGraphDiagnosticCode::StaleGeneration, "graph"))
}

/// Pure traversal, action, and semantic projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeGraphProjection {
    /// Stable traversal order independent of render caches.
    pub traversal: Vec<NodeId>,
    /// Selected stable identities.
    pub selected: Vec<NodeId>,
    /// Focused stable identity.
    pub focused: Option<NodeId>,
    /// Selected edge identity.
    pub selected_edge: Option<GraphEdgeId>,
    /// Semantic wiring source and target facts.
    pub wiring: Option<WiringProjection>,
    /// Bounded semantic node records.
    pub nodes: Vec<NodeSemanticProjection>,
}

/// Projected wiring facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WiringProjection {
    /// Source output identity.
    pub source: PortId,
    /// Focused target input identity.
    pub focused_target: Option<PortId>,
}

/// One semantic node record and its eligible actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeSemanticProjection {
    /// Stable node identity.
    pub id: NodeId,
    /// Selection state.
    pub selected: bool,
    /// Focus state.
    pub focused: bool,
    /// Eligible semantic actions.
    pub actions: Vec<NodeGraphAction>,
}

/// Semantic action available to an adapter or assistive projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeGraphAction {
    /// Focus this node.
    Focus,
    /// Select this node.
    Select,
    /// Activate this node through the caller.
    Activate,
    /// Propose movement through the caller.
    Move,
    /// Start wiring when an output exists.
    StartWiring,
}

/// Derives interaction meaning only from accepted graph and interaction state.
#[must_use]
pub fn project_nodegraph(state: &NodeGraphInteractionState) -> NodeGraphProjection {
    let traversal = traversal_order(&state.snapshot);
    let nodes = traversal
        .iter()
        .filter_map(|id| state.snapshot.node(*id))
        .map(|node| {
            let mut actions = vec![
                NodeGraphAction::Focus,
                NodeGraphAction::Select,
                NodeGraphAction::Activate,
                NodeGraphAction::Move,
            ];
            if !node.outputs.is_empty() {
                actions.push(NodeGraphAction::StartWiring);
            }
            NodeSemanticProjection {
                id: node.id,
                selected: state.selected.contains(&node.id),
                focused: state.focused == Some(node.id),
                actions,
            }
        })
        .collect();
    let wiring = match state.session {
        NodeGraphSession::Normal => None,
        NodeGraphSession::Wiring { source, .. } => Some(WiringProjection {
            source,
            focused_target: state.focused_port,
        }),
    };
    NodeGraphProjection {
        traversal,
        selected: state.selected.iter().copied().collect(),
        focused: state.focused,
        selected_edge: state.selected_edge,
        wiring,
        nodes,
    }
}

fn traversal_order(snapshot: &NodeGraphSnapshot) -> Vec<NodeId> {
    let mut nodes: Vec<_> = snapshot.nodes.values().collect();
    nodes.sort_by_key(|node| (node.y, node.x, node.id));
    nodes.into_iter().map(|node| node.id).collect()
}

fn accepted(intents: Vec<NodeGraphIntent>) -> NodeGraphTransition {
    NodeGraphTransition {
        kind: NodeGraphTransitionKind::Accepted,
        intents,
        diagnostics: vec![],
    }
}
fn ignored() -> NodeGraphTransition {
    NodeGraphTransition {
        kind: NodeGraphTransitionKind::Ignored,
        intents: vec![],
        diagnostics: vec![],
    }
}
fn rejected(code: NodeGraphDiagnosticCode, subject: &str) -> NodeGraphTransition {
    NodeGraphTransition::from_diagnostic(NodeGraphDiagnostic::new(code, subject))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PortSpec;

    fn graph() -> Graph {
        let mut graph = Graph::new();
        let source = graph.add_node("Source", &[], &[PortSpec::new("out", "string")]);
        let target = graph.add_node("Target", &[PortSpec::new("in", "string")], &[]);
        graph.node_mut(source).unwrap().x = 10;
        graph.node_mut(target).unwrap().x = 20;
        graph
    }
    fn state() -> NodeGraphInteractionState {
        NodeGraphInteractionState::new(
            NodeGraphSnapshot::from_graph(1, &graph()).unwrap(),
            NodeGraphInteractionPolicy::default(),
        )
    }

    // r[verify nodegraph_interaction.model.scenario]
    #[test]
    fn stale_unknown_and_oversized_messages_preserve_state() {
        let mut state = state();
        let before = state.clone();
        let stale = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::FocusNode {
                id: NodeId(0),
                graph_generation: 0,
            },
        );
        assert_eq!(
            stale.diagnostics[0].code,
            NodeGraphDiagnosticCode::StaleGeneration
        );
        assert_eq!(state, before);
        let unknown = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::SelectNode {
                id: NodeId(99),
                additive: false,
                graph_generation: 1,
            },
        );
        assert_eq!(
            unknown.diagnostics[0].code,
            NodeGraphDiagnosticCode::UnknownNode
        );
        assert_eq!(state, before);
        let invalid_source = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::StartWiring {
                source: PortId(1),
                graph_generation: 1,
            },
        );
        assert_eq!(
            invalid_source.diagnostics[0].code,
            NodeGraphDiagnosticCode::InvalidPort
        );
        assert_eq!(state, before);
        let oversized = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::SelectMany {
                ids: vec![NodeId(0); MAX_SELECTION_CANDIDATES + 1],
                graph_generation: 1,
            },
        );
        assert_eq!(
            oversized.diagnostics[0].code,
            NodeGraphDiagnosticCode::SnapshotTooLarge
        );
        assert_eq!(state, before);
    }

    // r[verify nodegraph_interaction.reducer.scenario]
    // r[verify nodegraph_interaction.authority.scenario]
    #[test]
    fn selection_wiring_move_delete_activation_and_cancel_are_proposals() {
        let graph = graph();
        let source = graph.node_ids()[0];
        let target = graph.node_ids()[1];
        let output = graph.node(source).unwrap().output_ports[0].id;
        let input = graph.node(target).unwrap().input_ports[0].id;
        let mut state = NodeGraphInteractionState::new(
            NodeGraphSnapshot::from_graph(1, &graph).unwrap(),
            NodeGraphInteractionPolicy::default(),
        );
        let selected = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::SelectNode {
                id: source,
                additive: false,
                graph_generation: 1,
            },
        );
        assert_eq!(
            selected.intents,
            vec![NodeGraphIntent::SelectionChanged(vec![source])]
        );
        let before_large_move = state.clone();
        let large_move = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::MoveSelected {
                delta_x: MAX_MOVE_DELTA.saturating_add(1),
                delta_y: 0,
                graph_generation: 1,
            },
        );
        assert_eq!(
            large_move.diagnostics[0].code,
            NodeGraphDiagnosticCode::MoveDeltaTooLarge
        );
        assert_eq!(state, before_large_move);
        let moved = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::MoveSelected {
                delta_x: 2,
                delta_y: 3,
                graph_generation: 1,
            },
        );
        assert!(
            matches!(moved.intents[0], NodeGraphIntent::MoveNode { node, x: 12, y: 3 } if node == source)
        );
        assert_eq!(state.snapshot().node(source).unwrap().x, 10);
        let _ = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::StartWiring {
                source: output,
                graph_generation: 1,
            },
        );
        let proposed = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::CommitWiring {
                target: input,
                graph_accepts: true,
                graph_generation: 1,
            },
        );
        assert_eq!(
            proposed.intents,
            vec![NodeGraphIntent::CreateEdge(GraphEdgeId {
                source: output,
                target: input
            })]
        );
        assert!(!state.snapshot().contains_edge(GraphEdgeId {
            source: output,
            target: input
        }));
        let activated = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::Activate {
                graph_generation: 1,
            },
        );
        assert_eq!(
            activated.intents,
            vec![NodeGraphIntent::ActivateNode(source)]
        );
        let _ = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::StartWiring {
                source: output,
                graph_generation: 1,
            },
        );
        assert_eq!(
            reduce_nodegraph(&mut state, NodeGraphMessage::Cancel).intents,
            vec![NodeGraphIntent::Cancelled]
        );
    }

    #[test]
    fn selected_edge_deletion_and_proposal_result_remain_caller_controlled() {
        let mut graph = graph();
        let source = graph.node(NodeId(0)).unwrap().output_ports[0].id;
        let target = graph.node(NodeId(1)).unwrap().input_ports[0].id;
        graph.add_edge(source, target).unwrap();
        let mut state = NodeGraphInteractionState::new(
            NodeGraphSnapshot::from_graph(1, &graph).unwrap(),
            NodeGraphInteractionPolicy::default(),
        );
        let edge = GraphEdgeId { source, target };
        let _ = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::SelectEdge {
                id: edge,
                graph_generation: 1,
            },
        );
        let before = state.snapshot().clone();
        let deletion = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::DeleteSelectedEdge {
                graph_generation: 1,
            },
        );
        assert_eq!(deletion.intents, vec![NodeGraphIntent::DeleteEdge(edge)]);
        assert_eq!(state.snapshot(), &before);
        assert_eq!(state.selected_edge(), Some(edge));
        let result = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::ProposalResult { accepted: false },
        );
        assert_eq!(result.kind, NodeGraphTransitionKind::Ignored);
        assert_eq!(state.snapshot(), &before);
    }

    #[test]
    fn replacement_repairs_removed_identities_without_position_guessing() {
        let mut state = state();
        let _ = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::SelectNode {
                id: NodeId(1),
                additive: false,
                graph_generation: 1,
            },
        );
        let mut replacement = Graph::new();
        let remaining = replacement.add_node("Remaining", &[], &[]);
        let transition = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::ReplaceGraph {
                snapshot: NodeGraphSnapshot::from_graph(2, &replacement).unwrap(),
            },
        );
        assert_eq!(transition.kind, NodeGraphTransitionKind::Accepted);
        assert!(state.selected().is_empty());
        assert_eq!(state.focused(), Some(remaining));
    }

    // r[verify nodegraph_interaction.projection.scenario]
    #[test]
    fn projection_order_actions_and_semantics_ignore_renderer_cache() {
        let mut state = state();
        let _ = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::TraverseNext {
                extend_selection: false,
                graph_generation: 1,
            },
        );
        let projection = project_nodegraph(&state);
        assert_eq!(projection.traversal, vec![NodeId(0), NodeId(1)]);
        assert_eq!(projection.focused, Some(NodeId(0)));
        assert!(
            projection.nodes[0]
                .actions
                .contains(&NodeGraphAction::StartWiring)
        );
        assert!(
            !projection.nodes[1]
                .actions
                .contains(&NodeGraphAction::StartWiring)
        );
        assert_eq!(projection, project_nodegraph(&state));
    }

    #[test]
    fn graph_rejection_preserves_wiring_for_caller_retry_or_cancel() {
        let graph = graph();
        let source = graph.node(NodeId(0)).unwrap().output_ports[0].id;
        let target = graph.node(NodeId(1)).unwrap().input_ports[0].id;
        let mut state = state();
        let _ = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::StartWiring {
                source,
                graph_generation: 1,
            },
        );
        let before = state.clone();
        let rejected = reduce_nodegraph(
            &mut state,
            NodeGraphMessage::CommitWiring {
                target,
                graph_accepts: false,
                graph_generation: 1,
            },
        );
        assert_eq!(
            rejected.diagnostics[0].code,
            NodeGraphDiagnosticCode::GraphRejected
        );
        assert_eq!(state, before);
    }
}
