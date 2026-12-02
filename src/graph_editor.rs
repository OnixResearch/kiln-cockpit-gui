//! Pure Cairn & Lattice Visual Editor domain model built on `rat-nodegraph`.
//!
//! Zero I/O, zero `iced` coupling. Wraps `rat_nodegraph::model::Graph`,
//! `rat_nodegraph::layout::auto_layout` (Sugiyama layered layout), and
//! `rat_nodegraph::interaction` (generation-bound semantic interaction reducer)
//! behind a bounded undo/redo command layer with live Lattice & Cairn
//! topology/traceability diagnostics and deterministic JSON / Nickel / Markdown
//! export & import.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rat_nodegraph::interaction::{
    GraphEdgeId, NodeGraphInteractionPolicy, NodeGraphInteractionState, NodeGraphMessage,
    NodeGraphSession, NodeGraphSnapshot, NodeGraphTransitionKind, reduce_nodegraph,
};
use rat_nodegraph::layout::{LayoutConfig, LayoutDirection, auto_layout, snap_to_grid};
use rat_nodegraph::model::{
    Edge, Graph, GraphError, Node, NodeId, PortDirection, PortId, PortSpec,
};
use serde::{Deserialize, Serialize};

use crate::core::{CairnChangeDetailView, CairnChangeSummaryView, ProjectRecordView};

/// Stable edge identifier (output port -> input port).
pub type EdgeId = GraphEdgeId;

/// Maximum bounded undo/redo history depth.
pub const MAX_UNDO_DEPTH: usize = 64;
/// Default timeout for exported Lattice workflow steps (5 minutes).
pub const DEFAULT_LATTICE_TIMEOUT_MS: u64 = 300_000;
/// Canvas card width in world units (pixels at 100% zoom).
pub const NODE_CARD_WIDTH: f32 = 224.0;
/// Height of the styled header strip inside each node card.
pub const NODE_HEADER_HEIGHT: f32 = 28.0;
/// Vertical spacing per port row inside a node card.
pub const NODE_PORT_ROW_HEIGHT: f32 = 22.0;
/// Vertical space for the subtitle/command summary inside a node card.
pub const NODE_FOOTER_HEIGHT: f32 = 28.0;
/// Minimum card height so zero-port or single-port nodes stay legible.
pub const NODE_MIN_HEIGHT: f32 = 92.0;
/// Sugiyama estimated node width in world units.
pub const LAYOUT_NODE_WIDTH: u16 = 224;
/// Sugiyama estimated node height in world units.
pub const LAYOUT_NODE_HEIGHT: u16 = 132;
/// Sugiyama horizontal gap between layers.
pub const LAYOUT_H_SPACING: u16 = 88;
/// Sugiyama vertical gap between sibling nodes in a layer.
pub const LAYOUT_V_SPACING: u16 = 44;
/// Snap grid pitch in world units.
pub const LAYOUT_GRID_SIZE: u16 = 16;
/// Minimum interactive canvas zoom scale.
pub const MIN_ZOOM: f32 = 0.35;
/// Maximum interactive canvas zoom scale.
pub const MAX_ZOOM: f32 = 2.25;
/// Increment for toolbar zoom buttons.
pub const ZOOM_STEP: f32 = 0.15;
/// Padding around bounding box when fitting graph into viewport.
pub const FIT_VIEW_PADDING: f32 = 48.0;
/// Upper bound on project-level Cairn changes projected into one interactive canvas so
/// large live repos stay well within `rat-nodegraph` interaction bounds and remain readable.
pub const MAX_PROJECTED_CAIRN_CHANGES: usize = 32;

/// Active visual editor domain mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorDomain {
    Lattice,
    Cairn,
}

impl EditorDomain {
    /// Human-readable mode title.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lattice => "LATTICE WORKFLOW",
            Self::Cairn => "CAIRN PACKAGE",
        }
    }

    /// All palette node kinds available in this domain.
    #[must_use]
    pub fn palette_kinds(self) -> Vec<EditorNodeKind> {
        match self {
            Self::Lattice => LatticeNodeKind::ALL
                .iter()
                .copied()
                .map(EditorNodeKind::Lattice)
                .collect(),
            Self::Cairn => CairnNodeKind::ALL
                .iter()
                .copied()
                .map(EditorNodeKind::Cairn)
                .collect(),
        }
    }
}

/// Export preview format shown in the right-hand inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    Json,
    Nickel,
    Markdown,
}

impl ExportFormat {
    /// Short uppercase label for toolbar/tab toggles.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Nickel => "NCL",
            Self::Markdown => "MD",
        }
    }

    /// Suggested filename extension for local export.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Nickel => "ncl",
            Self::Markdown => "md",
        }
    }

    /// Supported export formats for the active editor domain.
    #[must_use]
    pub const fn for_domain(domain: EditorDomain) -> [Self; 2] {
        match domain {
            EditorDomain::Lattice => [Self::Json, Self::Nickel],
            EditorDomain::Cairn => [Self::Json, Self::Markdown],
        }
    }

    /// Normalize a requested format to one supported by `domain`.
    #[must_use]
    pub const fn normalize_for_domain(self, domain: EditorDomain) -> Self {
        match (domain, self) {
            (_, Self::Json) => Self::Json,
            (EditorDomain::Lattice, Self::Nickel | Self::Markdown) => Self::Nickel,
            (EditorDomain::Cairn, Self::Markdown | Self::Nickel) => Self::Markdown,
        }
    }
}

/// Lattice CI/workflow DAG node kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LatticeNodeKind {
    Trigger,
    Build,
    Test,
    Gate,
    Artifact,
    Deploy,
    Hook,
}

impl LatticeNodeKind {
    pub const ALL: [Self; 7] = [
        Self::Trigger,
        Self::Build,
        Self::Test,
        Self::Gate,
        Self::Artifact,
        Self::Deploy,
        Self::Hook,
    ];

    /// Canonical wire string identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::Build => "build",
            Self::Test => "test",
            Self::Gate => "gate",
            Self::Artifact => "artifact",
            Self::Deploy => "deploy",
            Self::Hook => "hook",
        }
    }

    /// Parse a wire string into a [`LatticeNodeKind`].
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "trigger" => Ok(Self::Trigger),
            "build" => Ok(Self::Build),
            "test" => Ok(Self::Test),
            "gate" => Ok(Self::Gate),
            "artifact" => Ok(Self::Artifact),
            "deploy" => Ok(Self::Deploy),
            "hook" => Ok(Self::Hook),
            other => Err(format!("unknown lattice node kind '{other}'")),
        }
    }

    /// Short uppercase badge shown in card header and palette chips.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Trigger => "TRG",
            Self::Build => "BLD",
            Self::Test => "TST",
            Self::Gate => "GAT",
            Self::Artifact => "ART",
            Self::Deploy => "DEP",
            Self::Hook => "HOK",
        }
    }

    /// Display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Trigger => "Trigger",
            Self::Build => "Build",
            Self::Test => "Test",
            Self::Gate => "Gate",
            Self::Artifact => "Artifact",
            Self::Deploy => "Deploy",
            Self::Hook => "Hook",
        }
    }

    /// Default execution profile for newly created nodes.
    #[must_use]
    pub const fn default_profile(self) -> &'static str {
        match self {
            Self::Trigger => "event-source",
            Self::Build => "nix-local",
            Self::Test => "ci-strict",
            Self::Gate => "cairn-policy",
            Self::Artifact => "nix-store",
            Self::Deploy => "onix-deploy",
            Self::Hook => "swarm-notify",
        }
    }

    /// Default command/spec body for newly created nodes.
    #[must_use]
    pub const fn default_detail(self) -> &'static str {
        match self {
            Self::Trigger => "event: candidate_ready | branch: main",
            Self::Build => "nix build path:. --no-link --option builders ''",
            Self::Test => {
                "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings"
            }
            Self::Gate => "cairn validate --strict --require-tasks",
            Self::Artifact => "export: result/bin/kiln-cockpit-gui",
            Self::Deploy => "onix-deploy britton-desktop",
            Self::Hook => "swarm-news post bots.announce",
        }
    }

    /// Whether this node kind must declare a non-empty command/spec to pass validation.
    #[must_use]
    pub const fn requires_command(self) -> bool {
        matches!(
            self,
            Self::Build | Self::Test | Self::Gate | Self::Deploy | Self::Hook
        )
    }

    /// Typed input ports for this Lattice kind (`event`, `artifact`, `gate`, `dep`).
    #[must_use]
    pub fn input_ports(self) -> Vec<PortSpec> {
        match self {
            Self::Trigger => vec![],
            Self::Build => vec![
                PortSpec::new("trigger", "event"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Test => vec![
                PortSpec::new("artifact", "artifact"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Gate => vec![
                PortSpec::new("verdict", "gate"),
                PortSpec::new("artifact", "artifact"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Artifact => vec![
                PortSpec::new("artifact", "artifact"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Deploy => vec![
                PortSpec::new("approved", "gate"),
                PortSpec::new("artifact", "artifact"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Hook => vec![
                PortSpec::new("on_event", "event"),
                PortSpec::new("approved", "gate"),
                PortSpec::new("dep", "dep"),
            ],
        }
    }

    /// Typed output ports for this Lattice kind (`event`, `artifact`, `gate`, `dep`).
    #[must_use]
    pub fn output_ports(self) -> Vec<PortSpec> {
        match self {
            Self::Trigger => vec![PortSpec::new("fire", "event"), PortSpec::new("dep", "dep")],
            Self::Build => vec![
                PortSpec::new("artifact", "artifact"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Test => vec![
                PortSpec::new("verdict", "gate"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Gate => vec![
                PortSpec::new("approved", "gate"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Artifact => vec![
                PortSpec::new("bundle", "artifact"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Deploy => vec![
                PortSpec::new("deployed", "event"),
                PortSpec::new("dep", "dep"),
            ],
            Self::Hook => vec![PortSpec::new("done", "event")],
        }
    }
}

/// Cairn lifecycle & traceability DAG node kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CairnNodeKind {
    Proposal,
    Design,
    SpecReq,
    Task,
    VerifyGate,
    Evidence,
}

impl CairnNodeKind {
    pub const ALL: [Self; 6] = [
        Self::Proposal,
        Self::Design,
        Self::SpecReq,
        Self::Task,
        Self::VerifyGate,
        Self::Evidence,
    ];

    /// Canonical wire string identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proposal => "proposal",
            Self::Design => "design",
            Self::SpecReq => "spec_req",
            Self::Task => "task",
            Self::VerifyGate => "verify_gate",
            Self::Evidence => "evidence",
        }
    }

    /// Parse a wire string into a [`CairnNodeKind`].
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "proposal" => Ok(Self::Proposal),
            "design" => Ok(Self::Design),
            "spec_req" | "spec" | "requirement" => Ok(Self::SpecReq),
            "task" => Ok(Self::Task),
            "verify_gate" | "gate" | "verify" => Ok(Self::VerifyGate),
            "evidence" => Ok(Self::Evidence),
            other => Err(format!("unknown cairn node kind '{other}'")),
        }
    }

    /// Short uppercase badge shown in card header and palette chips.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Proposal => "PRP",
            Self::Design => "DSN",
            Self::SpecReq => "REQ",
            Self::Task => "TSK",
            Self::VerifyGate => "VRF",
            Self::Evidence => "EVD",
        }
    }

    /// Display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Proposal => "Proposal",
            Self::Design => "Design",
            Self::SpecReq => "SpecReq",
            Self::Task => "Task",
            Self::VerifyGate => "VerifyGate",
            Self::Evidence => "Evidence",
        }
    }

    /// Default detail body for newly created nodes.
    #[must_use]
    pub const fn default_detail(self) -> &'static str {
        match self {
            Self::Proposal => "Why this change exists and bounded blast radius.",
            Self::Design => "Pure core + thin shell design and failure invariants.",
            Self::SpecReq => "r[domain.requirement] System MUST enforce deterministic invariants.",
            Self::Task => "Implement slice and add positive + negative unit tests.",
            Self::VerifyGate => {
                "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings"
            }
            Self::Evidence => "Recorded build + test receipt with exact revision digest.",
        }
    }

    /// Typed input ports (`rationale`, `spec`, `task`, `evidence`).
    #[must_use]
    pub fn input_ports(self) -> Vec<PortSpec> {
        match self {
            Self::Proposal => vec![],
            Self::Design => vec![PortSpec::new("rationale", "rationale")],
            Self::SpecReq => vec![
                PortSpec::new("rationale", "rationale"),
                PortSpec::new("spec", "spec"),
            ],
            Self::Task => vec![PortSpec::new("spec", "spec"), PortSpec::new("task", "task")],
            Self::VerifyGate => vec![
                PortSpec::new("spec", "spec"),
                PortSpec::new("task", "task"),
                PortSpec::new("evidence", "evidence"),
            ],
            Self::Evidence => vec![PortSpec::new("evidence", "evidence")],
        }
    }

    /// Typed output ports (`rationale`, `spec`, `task`, `evidence`).
    #[must_use]
    pub fn output_ports(self) -> Vec<PortSpec> {
        match self {
            Self::Proposal => vec![PortSpec::new("rationale", "rationale")],
            Self::Design => vec![
                PortSpec::new("spec", "spec"),
                PortSpec::new("rationale", "rationale"),
            ],
            Self::SpecReq => vec![PortSpec::new("spec", "spec"), PortSpec::new("task", "task")],
            Self::Task => vec![
                PortSpec::new("task", "task"),
                PortSpec::new("evidence", "evidence"),
            ],
            Self::VerifyGate => vec![PortSpec::new("evidence", "evidence")],
            Self::Evidence => vec![],
        }
    }
}

/// Tagged union of Lattice and Cairn node kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "domain", content = "kind", rename_all = "snake_case")]
pub enum EditorNodeKind {
    Lattice(LatticeNodeKind),
    Cairn(CairnNodeKind),
}

impl EditorNodeKind {
    /// Short uppercase badge.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.badge(),
            Self::Cairn(k) => k.badge(),
        }
    }

    /// Human-readable kind label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.label(),
            Self::Cairn(k) => k.label(),
        }
    }

    /// Wire identifier string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.as_str(),
            Self::Cairn(k) => k.as_str(),
        }
    }

    /// Default detail text.
    #[must_use]
    pub const fn default_detail(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.default_detail(),
            Self::Cairn(k) => k.default_detail(),
        }
    }

    /// Default profile string.
    #[must_use]
    pub const fn default_profile(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.default_profile(),
            Self::Cairn(_) => "cairn-lifecycle",
        }
    }

    /// Typed input ports.
    #[must_use]
    pub fn input_ports(self) -> Vec<PortSpec> {
        match self {
            Self::Lattice(k) => k.input_ports(),
            Self::Cairn(k) => k.input_ports(),
        }
    }

    /// Typed output ports.
    #[must_use]
    pub fn output_ports(self) -> Vec<PortSpec> {
        match self {
            Self::Lattice(k) => k.output_ports(),
            Self::Cairn(k) => k.output_ports(),
        }
    }
}

/// Domain metadata attached to each `rat_nodegraph::model::NodeId`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeMeta {
    pub slug: String,
    pub kind: EditorNodeKind,
    pub detail: String,
    pub profile: String,
    pub timeout_ms: u64,
    pub completed: bool,
}

/// Live validation diagnostic severity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

/// Validation diagnostic produced by [`GraphEditorState::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphDiagnostic {
    pub severity: DiagnosticSeverity,
    pub code: &'static str,
    pub node_id: Option<NodeId>,
    pub message: String,
}

/// Live Cairn project projection input assembled from `kiln-fleet` snapshot data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CairnProjectSummary {
    pub repository: String,
    pub project: String,
    pub changes: Vec<CairnChangeSummaryView>,
    pub detail: Option<CairnChangeDetailView>,
}

impl CairnProjectSummary {
    /// Assemble a [`CairnProjectSummary`] for `repository` from cockpit snapshot slices.
    #[must_use]
    pub fn from_cockpit_snapshot(
        repository: &str,
        projects: &[ProjectRecordView],
        changes: &[CairnChangeSummaryView],
        detail: Option<&CairnChangeDetailView>,
    ) -> Self {
        let project_name = projects
            .iter()
            .find(|p| p.repository == repository)
            .map_or_else(|| repository.to_owned(), |p| p.project.clone());
        let repo_changes: Vec<CairnChangeSummaryView> = changes
            .iter()
            .filter(|c| c.repository == repository)
            .cloned()
            .collect();
        let matching_detail = detail.filter(|d| d.repository == repository).cloned();
        Self {
            repository: repository.to_owned(),
            project: project_name,
            changes: repo_changes,
            detail: matching_detail,
        }
    }
}

/// Snapshot stored in the bounded undo/redo stack.
#[derive(Clone, Debug)]
struct EditorSnapshot {
    domain: EditorDomain,
    workflow_name: String,
    graph: Graph,
    meta: BTreeMap<NodeId, NodeMeta>,
    layout_direction: LayoutDirection,
    export_format: ExportFormat,
    next_slug_seq: u64,
}

/// Pure Cairn & Lattice Visual Editor state wrapping `rat-nodegraph`.
#[derive(Clone, Debug)]
pub struct GraphEditorState {
    pub domain: EditorDomain,
    pub workflow_name: String,
    graph: Graph,
    meta: BTreeMap<NodeId, NodeMeta>,
    graph_generation: u64,
    interaction: NodeGraphInteractionState,
    pub layout_direction: LayoutDirection,
    next_slug_seq: u64,
    undo_stack: VecDeque<EditorSnapshot>,
    redo_stack: VecDeque<EditorSnapshot>,
    pub last_error: Option<String>,
    pub last_status: Option<String>,
    pub export_format: ExportFormat,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl Default for GraphEditorState {
    fn default() -> Self {
        Self::new(EditorDomain::Lattice)
    }
}

impl GraphEditorState {
    /// Construct a fresh visual editor initialized with the starter template for `domain`.
    #[must_use]
    pub fn new(domain: EditorDomain) -> Self {
        match domain {
            EditorDomain::Lattice => Self::new_lattice_template(),
            EditorDomain::Cairn => Self::new_cairn_template(),
        }
    }

    fn empty(domain: EditorDomain, workflow_name: impl Into<String>) -> Self {
        let mut graph = Graph::new();
        graph.dag_mode = true;
        let snapshot = build_interaction_snapshot(1, &graph);
        let interaction =
            NodeGraphInteractionState::new(snapshot, NodeGraphInteractionPolicy::default());
        Self {
            domain,
            workflow_name: workflow_name.into(),
            graph,
            meta: BTreeMap::new(),
            graph_generation: 1,
            interaction,
            layout_direction: LayoutDirection::LeftToRight,
            next_slug_seq: 1,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            last_error: None,
            last_status: None,
            export_format: match domain {
                EditorDomain::Lattice => ExportFormat::Nickel,
                EditorDomain::Cairn => ExportFormat::Markdown,
            },
            pan_x: 36.0,
            pan_y: 36.0,
            zoom: 1.0,
        }
    }

    /// Build the default Lattice CI workflow starter DAG with Sugiyama layout.
    #[must_use]
    pub fn new_lattice_template() -> Self {
        let mut ed = Self::empty(EditorDomain::Lattice, "kiln-factory-gate");
        let trigger = ed.insert_node_raw(
            "push-candidate",
            EditorNodeKind::Lattice(LatticeNodeKind::Trigger),
            "Merge Candidate",
            "event: candidate_ready | branch: main",
            "event-source",
            60_000,
            false,
        );
        let build = ed.insert_node_raw(
            "nix-build",
            EditorNodeKind::Lattice(LatticeNodeKind::Build),
            "Nix Build",
            "nix build path:. --no-link --option builders ''",
            "nix-local",
            600_000,
            false,
        );
        let test = ed.insert_node_raw(
            "unit-clippy-test",
            EditorNodeKind::Lattice(LatticeNodeKind::Test),
            "Unit + Clippy Test",
            "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings",
            "ci-strict",
            300_000,
            false,
        );
        let artifact = ed.insert_node_raw(
            "release-bundle",
            EditorNodeKind::Lattice(LatticeNodeKind::Artifact),
            "Release Bundle",
            "artifact: result/bin/kiln-cockpit-gui",
            "nix-store",
            120_000,
            false,
        );
        let gate = ed.insert_node_raw(
            "cairn-gate",
            EditorNodeKind::Lattice(LatticeNodeKind::Gate),
            "Cairn Gate",
            "cairn validate --strict --require-tasks",
            "cairn-policy",
            180_000,
            false,
        );
        let deploy = ed.insert_node_raw(
            "deploy-host",
            EditorNodeKind::Lattice(LatticeNodeKind::Deploy),
            "Deploy Host",
            "onix-deploy britton-desktop",
            "onix-deploy",
            600_000,
            false,
        );
        let hook = ed.insert_node_raw(
            "swarm-hook",
            EditorNodeKind::Lattice(LatticeNodeKind::Hook),
            "Swarm Announce Hook",
            "swarm-news post bots.announce",
            "swarm-notify",
            30_000,
            false,
        );

        let _ = ed.wire_by_label(trigger, "fire", build, "trigger");
        let _ = ed.wire_by_label(build, "artifact", test, "artifact");
        let _ = ed.wire_by_label(build, "artifact", artifact, "artifact");
        let _ = ed.wire_by_label(test, "verdict", gate, "verdict");
        let _ = ed.wire_by_label(artifact, "bundle", gate, "artifact");
        let _ = ed.wire_by_label(gate, "approved", deploy, "approved");
        let _ = ed.wire_by_label(deploy, "deployed", hook, "on_event");

        let cfg = ed.layout_config();
        auto_layout(&mut ed.graph, &cfg);
        ed.fit_to_viewport(960.0, 540.0);
        ed.sync_interaction();
        ed.select_node(build, false);
        ed.last_status =
            Some("Loaded Lattice starter workflow (7 nodes, Sugiyama layout).".to_owned());
        ed
    }

    /// Build the default Cairn lifecycle package starter DAG with Sugiyama layout.
    #[must_use]
    pub fn new_cairn_template() -> Self {
        let mut ed = Self::empty(EditorDomain::Cairn, "cairn-visual-editor");
        let proposal = ed.insert_node_raw(
            "proposal-visual-editor",
            EditorNodeKind::Cairn(CairnNodeKind::Proposal),
            "Proposal · Visual Editor",
            "Introduce interactive Cairn & Lattice DAG editor backed by pure rat-nodegraph.",
            "cairn-lifecycle",
            0,
            true,
        );
        let design = ed.insert_node_raw(
            "design-rat-nodegraph",
            EditorNodeKind::Cairn(CairnNodeKind::Design),
            "Design · Pure Core",
            "Vendor model/layout/interaction with zero ratatui deps; render via iced canvas.",
            "cairn-lifecycle",
            0,
            true,
        );
        let req_dag = ed.insert_node_raw(
            "req-dag-acyclic",
            EditorNodeKind::Cairn(CairnNodeKind::SpecReq),
            "r[editor.dag.acyclic]",
            "Graph mutations MUST enforce typed port compatibility and reject cycles in DAG mode.",
            "cairn-spec",
            0,
            false,
        );
        let req_export = ed.insert_node_raw(
            "req-export-deterministic",
            EditorNodeKind::Cairn(CairnNodeKind::SpecReq),
            "r[editor.export.deterministic]",
            "Lattice JSON/Nickel and Cairn Markdown exports MUST be deterministic and offline.",
            "cairn-spec",
            0,
            false,
        );
        let task_core = ed.insert_node_raw(
            "task-domain-model",
            EditorNodeKind::Cairn(CairnNodeKind::Task),
            "Task · Graph Domain Core",
            "Implement undo/redo, Sugiyama auto-layout, validation diagnostics, and serializers.",
            "cairn-task",
            0,
            true,
        );
        let task_canvas = ed.insert_node_raw(
            "task-iced-canvas",
            EditorNodeKind::Cairn(CairnNodeKind::Task),
            "Task · Interactive Canvas",
            "Build drag, pan/zoom, port-to-port wiring, and inspector controls.",
            "cairn-task",
            0,
            false,
        );
        let verify = ed.insert_node_raw(
            "verify-ci-gate",
            EditorNodeKind::Cairn(CairnNodeKind::VerifyGate),
            "VerifyGate · Offline CI",
            "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings",
            "cairn-verify",
            0,
            false,
        );
        let evidence = ed.insert_node_raw(
            "evidence-nix-receipt",
            EditorNodeKind::Cairn(CairnNodeKind::Evidence),
            "Evidence · Nix Build Green",
            "nix build path:. --no-link --option builders '' passes with zero warnings.",
            "cairn-evidence",
            0,
            false,
        );

        let _ = ed.wire_by_label(proposal, "rationale", design, "rationale");
        let _ = ed.wire_by_label(design, "spec", req_dag, "spec");
        let _ = ed.wire_by_label(design, "spec", req_export, "spec");
        let _ = ed.wire_by_label(req_dag, "spec", task_core, "spec");
        let _ = ed.wire_by_label(req_export, "spec", task_canvas, "spec");
        let _ = ed.wire_by_label(req_dag, "spec", verify, "spec");
        let _ = ed.wire_by_label(req_export, "spec", verify, "spec");
        let _ = ed.wire_by_label(task_core, "evidence", verify, "evidence");
        let _ = ed.wire_by_label(task_canvas, "evidence", verify, "evidence");
        let _ = ed.wire_by_label(verify, "evidence", evidence, "evidence");

        let cfg = ed.layout_config();
        auto_layout(&mut ed.graph, &cfg);
        ed.fit_to_viewport(960.0, 540.0);
        ed.sync_interaction();
        ed.select_node(proposal, false);
        ed.last_status = Some("Loaded Cairn package starter DAG (8 nodes, traceable).".to_owned());
        ed
    }

    /// Project a live [`CairnProjectSummary`] fetched from `kiln-fleet` into an editable Cairn DAG.
    #[must_use]
    pub fn load_from_cairn_project(summary: &CairnProjectSummary) -> Self {
        let title = if summary.project.trim().is_empty() {
            summary.repository.clone()
        } else {
            summary.project.clone()
        };
        let mut ed = Self::empty(
            EditorDomain::Cairn,
            if title.trim().is_empty() {
                "cairn-project".to_owned()
            } else {
                slugify(&title)
            },
        );

        // If full change detail is present, project its Proposal -> Design -> Specs -> Tasks -> VerifyGate -> Evidence.
        if let Some(detail) = &summary.detail {
            let base = slugify(&detail.change_id);
            let proposal = ed.insert_node_raw(
                format!("{base}-proposal"),
                EditorNodeKind::Cairn(CairnNodeKind::Proposal),
                format!("Proposal · {}", detail.change_id),
                first_meaningful_line(&detail.proposal, "Proposal artifact"),
                "cairn-live",
                0,
                !detail.proposal.trim().is_empty(),
            );
            let design = ed.insert_node_raw(
                format!("{base}-design"),
                EditorNodeKind::Cairn(CairnNodeKind::Design),
                format!("Design · {}", detail.change_id),
                first_meaningful_line(&detail.design, "Design artifact"),
                "cairn-live",
                0,
                !detail.design.trim().is_empty(),
            );
            let _ = ed.wire_by_label(proposal, "rationale", design, "rationale");

            let verify = ed.insert_node_raw(
                format!("{base}-verify"),
                EditorNodeKind::Cairn(CairnNodeKind::VerifyGate),
                format!("VerifyGate · {}", detail.stage.to_uppercase()),
                format!(
                    "cairn validate {} ({})",
                    detail.change_id, detail.repository
                ),
                "cairn-live",
                0,
                detail.stage.eq_ignore_ascii_case("ready") || detail.archived,
            );

            let mut spec_ids = Vec::new();
            if detail.specs.is_empty() {
                let req = ed.insert_node_raw(
                    format!("{base}-req-core"),
                    EditorNodeKind::Cairn(CairnNodeKind::SpecReq),
                    format!("r[{base}.core]"),
                    "Derived requirement from Cairn change package.",
                    "cairn-live",
                    0,
                    true,
                );
                let _ = ed.wire_by_label(design, "spec", req, "spec");
                let _ = ed.wire_by_label(req, "spec", verify, "spec");
                spec_ids.push(req);
            } else {
                for (idx, spec_name) in detail.specs.iter().enumerate() {
                    let req = ed.insert_node_raw(
                        format!("{base}-req-{idx}"),
                        EditorNodeKind::Cairn(CairnNodeKind::SpecReq),
                        format!("r[{spec_name}]"),
                        format!("Spec requirement from {}/{spec_name}", detail.change_id),
                        "cairn-live",
                        0,
                        true,
                    );
                    let _ = ed.wire_by_label(design, "spec", req, "spec");
                    let _ = ed.wire_by_label(req, "spec", verify, "spec");
                    spec_ids.push(req);
                }
            }

            let primary_spec = spec_ids.first().copied();
            if detail.task_items.is_empty() {
                let task = ed.insert_node_raw(
                    format!("{base}-task-0"),
                    EditorNodeKind::Cairn(CairnNodeKind::Task),
                    format!("Tasks · {}", detail.change_id),
                    first_meaningful_line(&detail.tasks, "Checklist tasks"),
                    "cairn-live",
                    0,
                    false,
                );
                if let Some(req) = primary_spec {
                    let _ = ed.wire_by_label(req, "spec", task, "spec");
                }
                let _ = ed.wire_by_label(task, "evidence", verify, "evidence");
            } else {
                for item in detail.task_items.iter().take(8) {
                    let task = ed.insert_node_raw(
                        format!("{base}-task-{}", item.index),
                        EditorNodeKind::Cairn(CairnNodeKind::Task),
                        truncate_label(&item.text, 26),
                        &item.text,
                        "cairn-live",
                        0,
                        item.done,
                    );
                    if let Some(req) = primary_spec {
                        let _ = ed.wire_by_label(req, "spec", task, "spec");
                    }
                    let _ = ed.wire_by_label(task, "evidence", verify, "evidence");
                }
            }

            if detail.stage.eq_ignore_ascii_case("ready") || detail.archived {
                let ev = ed.insert_node_raw(
                    format!("{base}-evidence"),
                    EditorNodeKind::Cairn(CairnNodeKind::Evidence),
                    "Evidence · Verified",
                    format!("Stage={} archived={}", detail.stage, detail.archived),
                    "cairn-live",
                    0,
                    true,
                );
                let _ = ed.wire_by_label(verify, "evidence", ev, "evidence");
            }

            let cfg = ed.layout_config();
            auto_layout(&mut ed.graph, &cfg);
            ed.sync_interaction();
            ed.select_node(proposal, false);
            ed.last_status = Some(format!(
                "Projected Cairn change '{}/{}' ({} nodes).",
                detail.repository,
                detail.change_id,
                ed.graph.node_count()
            ));
            return ed;
        }

        // Otherwise project the project-level change graph (changes + depends_on).
        if summary.changes.is_empty() {
            let root = ed.insert_node_raw(
                format!("{}-proposal", slugify(&title)),
                EditorNodeKind::Cairn(CairnNodeKind::Proposal),
                format!("Project · {title}"),
                format!("No active Cairn changes yet for {}", summary.repository),
                "cairn-live",
                0,
                false,
            );
            let cfg = ed.layout_config();
            auto_layout(&mut ed.graph, &cfg);
            ed.sync_interaction();
            ed.select_node(root, false);
            ed.last_status = Some(format!(
                "Projected empty Cairn project '{}' — add nodes to scaffold.",
                summary.repository
            ));
            return ed;
        }

        // Prioritize active changes over archived changes, and bound projection so large live
        // repos stay well within `rat-nodegraph` interaction limits and remain visually navigable.
        let active_changes: Vec<&CairnChangeSummaryView> =
            summary.changes.iter().filter(|c| !c.archived).collect();
        let source_changes: Vec<&CairnChangeSummaryView> = if active_changes.is_empty() {
            summary.changes.iter().collect()
        } else {
            active_changes
        };
        let total_candidates = source_changes.len();
        let projected_changes: Vec<&CairnChangeSummaryView> = source_changes
            .into_iter()
            .take(MAX_PROJECTED_CAIRN_CHANGES)
            .collect();

        let mut change_primary_node: BTreeMap<String, NodeId> = BTreeMap::new();
        let mut change_terminal_node: BTreeMap<String, NodeId> = BTreeMap::new();
        let mut used_bases: BTreeSet<String> = BTreeSet::new();

        for (idx, change) in projected_changes.iter().enumerate() {
            let raw_base = slugify(&change.change_id);
            let mut base = raw_base.clone();
            if !used_bases.insert(base.clone()) {
                let mut suffix = idx + 1;
                loop {
                    let cand = format!("{raw_base}-{suffix}");
                    if used_bases.insert(cand.clone()) {
                        base = cand;
                        break;
                    }
                    suffix = suffix.saturating_add(1);
                }
            }
            let summary_text = if change.summary.trim().is_empty() {
                format!(
                    "stage={} tasks={}/{}",
                    change.stage, change.task_done, change.task_total
                )
            } else {
                change.summary.clone()
            };

            let proposal = ed.insert_node_raw(
                format!("{base}-proposal"),
                EditorNodeKind::Cairn(CairnNodeKind::Proposal),
                truncate_label(&change.change_id, 24),
                &summary_text,
                "cairn-live",
                0,
                change.has_proposal,
            );
            let mut tail = proposal;

            if change.has_design {
                let design = ed.insert_node_raw(
                    format!("{base}-design"),
                    EditorNodeKind::Cairn(CairnNodeKind::Design),
                    format!("Design · {}", truncate_label(&change.change_id, 16)),
                    format!("Design artifact ({})", change.stage),
                    "cairn-live",
                    0,
                    true,
                );
                let _ = ed.wire_by_label(proposal, "rationale", design, "rationale");
                tail = design;
            }

            let req = ed.insert_node_raw(
                format!("{base}-spec"),
                EditorNodeKind::Cairn(CairnNodeKind::SpecReq),
                format!("r[{base}]"),
                &summary_text,
                "cairn-live",
                0,
                change.has_design,
            );
            if change.has_design {
                let _ = ed.wire_by_label(tail, "spec", req, "spec");
            } else {
                let _ = ed.wire_by_label(tail, "rationale", req, "rationale");
            }
            tail = req;

            if change.has_tasks || change.task_total > 0 {
                let task = ed.insert_node_raw(
                    format!("{base}-tasks"),
                    EditorNodeKind::Cairn(CairnNodeKind::Task),
                    format!("Tasks ({}/{})", change.task_done, change.task_total),
                    format!("Checklist progress for {}", change.change_id),
                    "cairn-live",
                    0,
                    change.task_total > 0 && change.task_done >= change.task_total,
                );
                let _ = ed.wire_by_label(req, "spec", task, "spec");
                tail = task;
            }

            let verify = ed.insert_node_raw(
                format!("{base}-gate"),
                EditorNodeKind::Cairn(CairnNodeKind::VerifyGate),
                format!("Gate · {}", change.stage.to_uppercase()),
                format!("Validation gate for {}", change.change_id),
                "cairn-live",
                0,
                change.stage.eq_ignore_ascii_case("ready") || change.archived,
            );
            let _ = ed.wire_by_label(req, "spec", verify, "spec");
            if tail != req {
                let _ = ed.wire_by_label(tail, "evidence", verify, "evidence");
            }

            change_primary_node.insert(change.change_id.clone(), req);
            change_terminal_node.insert(change.change_id.clone(), verify);
        }

        // Wire cross-change `depends_on` edges as `SpecReq -> SpecReq` (`spec` port) when DAG-safe.
        let mut skipped_cyclic_deps = 0usize;
        for change in &projected_changes {
            if let Some(&target_req) = change_primary_node.get(&change.change_id) {
                for dep_id in &change.depends_on {
                    if let Some(&source_req) = change_primary_node.get(dep_id)
                        && let Err(GraphError::WouldCycle | GraphError::SelfLoop) =
                            ed.wire_by_label(source_req, "spec", target_req, "spec")
                    {
                        skipped_cyclic_deps = skipped_cyclic_deps.saturating_add(1);
                    }
                }
            }
        }

        let cfg = ed.layout_config();
        auto_layout(&mut ed.graph, &cfg);
        ed.sync_interaction();
        if let Some(first) = ed.graph.node_ids().first().copied() {
            ed.select_node(first, false);
        }
        let mut status = if total_candidates > projected_changes.len() {
            format!(
                "Projected Cairn project '{}' ({}/{} changes -> {} nodes).",
                summary.repository,
                projected_changes.len(),
                total_candidates,
                ed.graph.node_count()
            )
        } else {
            format!(
                "Projected Cairn project '{}' ({} changes -> {} nodes).",
                summary.repository,
                projected_changes.len(),
                ed.graph.node_count()
            )
        };
        if skipped_cyclic_deps > 0 {
            status.push_str(&format!(
                " Skipped {skipped_cyclic_deps} cyclic depends_on edge(s)."
            ));
        }
        ed.last_status = Some(status);
        let _ = change_terminal_node;
        ed
    }

    // -----------------------------------------------------------------------
    // Read-only queries
    // -----------------------------------------------------------------------

    /// Access the underlying pure `rat-nodegraph` graph model.
    #[must_use]
    pub const fn graph(&self) -> &Graph {
        &self.graph
    }

    /// Retrieve domain metadata for `node_id`.
    #[must_use]
    pub fn meta(&self, node_id: NodeId) -> Option<&NodeMeta> {
        self.meta.get(&node_id)
    }

    /// Currently focused/primary selected node, if any.
    #[must_use]
    pub fn selected_node(&self) -> Option<NodeId> {
        self.interaction
            .focused()
            .filter(|id| self.graph.node(*id).is_some())
            .or_else(|| {
                self.interaction
                    .selected()
                    .iter()
                    .copied()
                    .find(|id| self.graph.node(*id).is_some())
            })
    }

    /// Currently selected edge, if any.
    #[must_use]
    pub fn selected_edge(&self) -> Option<EdgeId> {
        self.interaction.selected_edge()
    }

    /// Active wiring source port when user is mid-wire.
    #[must_use]
    pub fn wiring_source(&self) -> Option<PortId> {
        match self.interaction.session() {
            NodeGraphSession::Wiring { source, .. } => Some(source),
            NodeGraphSession::Normal => None,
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
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    /// Layout config aligned to world-space card dimensions.
    #[must_use]
    pub fn layout_config(&self) -> LayoutConfig {
        LayoutConfig {
            direction: self.layout_direction,
            h_spacing: LAYOUT_H_SPACING,
            v_spacing: LAYOUT_V_SPACING,
            grid_size: LAYOUT_GRID_SIZE,
            node_width: LAYOUT_NODE_WIDTH,
            node_height: LAYOUT_NODE_HEIGHT,
            partial: false,
        }
    }

    // -----------------------------------------------------------------------
    // Domain switching & project loading
    // -----------------------------------------------------------------------

    /// Switch editor domain mode (`Lattice` <-> `Cairn`), recording an undo checkpoint
    /// and cleanly resetting any in-progress wiring session.
    pub fn switch_domain(&mut self, domain: EditorDomain) {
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
        self.cancel_wiring_silent();
        self.sync_interaction();
        if let Some(first) = self.graph.node_ids().first().copied() {
            self.select_node(first, false);
        } else {
            self.clear_selection();
        }
    }

    /// Replace current graph with a live [`CairnProjectSummary`] projection (undoable).
    pub fn load_cairn_project_into(&mut self, summary: &CairnProjectSummary) {
        self.push_undo_checkpoint();
        let next = Self::load_from_cairn_project(summary);
        self.domain = EditorDomain::Cairn;
        self.workflow_name = next.workflow_name;
        self.graph = next.graph;
        self.meta = next.meta;
        self.next_slug_seq = next.next_slug_seq;
        self.export_format = ExportFormat::Markdown;
        self.last_error = None;
        self.last_status = next.last_status;
        self.cancel_wiring_silent();
        self.sync_interaction();
        if let Some(first) = self.graph.node_ids().first().copied() {
            self.select_node(first, false);
        } else {
            self.clear_selection();
        }
    }

    /// Replace current graph with a validated imported [`GraphEditorState`] while preserving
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
        self.cancel_wiring_silent();
        self.sync_interaction();
        if let Some(first) = self.graph.node_ids().first().copied() {
            self.select_node(first, false);
        } else {
            self.clear_selection();
        }
    }

    // -----------------------------------------------------------------------
    // Editing operations (pure, undoable)
    // -----------------------------------------------------------------------

    /// Record a snapshot on the bounded undo stack and clear redo history.
    pub fn push_undo_checkpoint(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_DEPTH {
            let _ = self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(EditorSnapshot {
            domain: self.domain,
            workflow_name: self.workflow_name.clone(),
            graph: self.graph.clone(),
            meta: self.meta.clone(),
            layout_direction: self.layout_direction,
            export_format: self.export_format,
            next_slug_seq: self.next_slug_seq,
        });
        self.redo_stack.clear();
    }

    /// Add a new node of `kind` with `label` and `detail`, positioned cleanly near existing nodes.
    pub fn add_node(
        &mut self,
        kind: EditorNodeKind,
        label: impl Into<String>,
        detail: impl Into<String>,
    ) -> NodeId {
        self.push_undo_checkpoint();
        let label_str = label.into();
        let detail_str = detail.into();
        let slug = self.generate_unique_slug(kind, &label_str);
        let id = self.insert_node_raw(
            &slug,
            kind,
            &label_str,
            &detail_str,
            kind.default_profile(),
            if self.domain == EditorDomain::Lattice {
                DEFAULT_LATTICE_TIMEOUT_MS
            } else {
                0
            },
            false,
        );

        // Place new node cleanly beside the rightmost existing node (or origin if empty).
        let (x, y) = self.next_new_node_position(id);
        if let Some(node) = self.graph.node_mut(id) {
            node.x = snap_to_grid(x, LAYOUT_GRID_SIZE);
            node.y = snap_to_grid(y, LAYOUT_GRID_SIZE);
        }

        self.cancel_wiring_silent();
        self.sync_interaction();
        self.select_node(id, false);
        self.last_error = None;
        self.last_status = Some(format!("Added {} node '{}'.", kind.label(), label_str));
        id
    }

    /// Delete the currently selected node(s) or selected edge. Returns `true` if anything was deleted.
    pub fn delete_selected(&mut self) -> bool {
        if let Some(edge_id) = self.selected_edge() {
            return self.disconnect_edge(edge_id).is_ok();
        }

        let targets: Vec<NodeId> = if !self.interaction.selected().is_empty() {
            self.interaction.selected().iter().copied().collect()
        } else if let Some(focused) = self.interaction.focused() {
            vec![focused]
        } else {
            Vec::new()
        };

        if targets.is_empty() {
            return false;
        }

        self.push_undo_checkpoint();
        let mut removed = 0usize;
        for id in targets {
            if self.graph.remove_node(id).is_ok() {
                self.meta.remove(&id);
                removed += 1;
            }
        }
        if removed == 0 {
            let _ = self.undo_stack.pop_back();
            return false;
        }

        self.cancel_wiring_silent();
        self.sync_interaction();
        self.last_error = None;
        self.last_status = Some(format!("Deleted {removed} node(s)."));
        true
    }

    /// Connect `from_port` (Output) to `to_port` (Input) using `rat-nodegraph`'s typed-port
    /// and DAG cycle validation, rejecting duplicates cleanly.
    pub fn connect_ports(
        &mut self,
        from_port: PortId,
        to_port: PortId,
    ) -> Result<EdgeId, GraphError> {
        if self
            .graph
            .edges()
            .iter()
            .any(|e| e.source == from_port && e.target == to_port)
        {
            self.last_error = Some("Edge already exists between those ports.".to_owned());
            return Ok(EdgeId {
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
                let edge_id = EdgeId {
                    source: from_port,
                    target: to_port,
                };
                self.last_error = None;
                self.last_status = Some(format!("Connected {from_port} -> {to_port}."));
                Ok(edge_id)
            }
            Err(err) => {
                let _ = self.undo_stack.pop_back();
                self.last_error = Some(format!("Wire rejected: {err}"));
                Err(err)
            }
        }
    }

    /// Begin a semantic wiring session from an output port via `rat-nodegraph::interaction`.
    pub fn start_wiring(&mut self, source: PortId) -> Result<(), String> {
        let transition = reduce_nodegraph(
            &mut self.interaction,
            NodeGraphMessage::StartWiring {
                source,
                graph_generation: self.graph_generation,
            },
        );
        if transition.kind == NodeGraphTransitionKind::Rejected {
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
        let _ = reduce_nodegraph(&mut self.interaction, NodeGraphMessage::Cancel);
        self.last_status = Some("Wiring cancelled.".to_owned());
    }

    /// Complete the active wiring session onto `target` (Input) using both `rat-nodegraph`'s
    /// `validate_edge` and `reduce_nodegraph(CommitWiring)`.
    pub fn commit_wiring(&mut self, target: PortId) -> Result<EdgeId, GraphError> {
        let Some(source) = self.wiring_source() else {
            return Err(GraphError::PortNotFound(target));
        };
        let validation = self.graph.validate_edge(source, target);
        let graph_accepts = validation.is_ok();
        let _ = reduce_nodegraph(
            &mut self.interaction,
            NodeGraphMessage::CommitWiring {
                target,
                graph_accepts,
                graph_generation: self.graph_generation,
            },
        );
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

    /// Remove an edge by [`EdgeId`].
    pub fn disconnect_edge(&mut self, edge_id: EdgeId) -> Result<(), GraphError> {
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
                let _ = self.undo_stack.pop_back();
                self.last_error = Some(format!("Unwire failed: {err}"));
                Err(err)
            }
        }
    }

    /// Select a node through the `rat-nodegraph` semantic reducer.
    pub fn select_node(&mut self, node_id: NodeId, additive: bool) {
        let _ = reduce_nodegraph(
            &mut self.interaction,
            NodeGraphMessage::SelectNode {
                id: node_id,
                additive,
                graph_generation: self.graph_generation,
            },
        );
    }

    /// Clear node/edge selection through the `rat-nodegraph` semantic reducer.
    pub fn clear_selection(&mut self) {
        let _ = reduce_nodegraph(
            &mut self.interaction,
            NodeGraphMessage::ClearSelection {
                graph_generation: self.graph_generation,
            },
        );
    }

    /// Move `node_id` to `(x, y)` (undoable).
    pub fn move_node(&mut self, node_id: NodeId, x: i32, y: i32) -> Result<(), GraphError> {
        if self.graph.node(node_id).is_none() {
            return Err(GraphError::NodeNotFound(node_id));
        }
        self.push_undo_checkpoint();
        self.move_node_live(node_id, x, y)
    }

    /// Snap `node_id` to the configured grid using [`Self::move_node`].
    pub fn snap_node_to_grid(&mut self, node_id: NodeId) -> Result<(), GraphError> {
        let Some((x, y)) = self.graph.node(node_id).map(|n| (n.x, n.y)) else {
            return Err(GraphError::NodeNotFound(node_id));
        };
        self.move_node(
            node_id,
            snap_to_grid(x, LAYOUT_GRID_SIZE),
            snap_to_grid(y, LAYOUT_GRID_SIZE),
        )
    }

    /// Move `node_id` to `(x, y)` without pushing a new undo entry (used during interactive drag
    /// after calling [`Self::push_undo_checkpoint`] on drag start).
    pub fn move_node_live(&mut self, node_id: NodeId, x: i32, y: i32) -> Result<(), GraphError> {
        let Some(node) = self.graph.node_mut(node_id) else {
            return Err(GraphError::NodeNotFound(node_id));
        };
        node.x = x;
        node.y = y;
        self.sync_interaction();
        Ok(())
    }

    /// Update a node's display label and detail/command body (undoable).
    pub fn update_node_properties(
        &mut self,
        node_id: NodeId,
        label: impl Into<String>,
        detail: impl Into<String>,
    ) -> Result<(), GraphError> {
        if self.graph.node(node_id).is_none() {
            return Err(GraphError::NodeNotFound(node_id));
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
        node_id: NodeId,
        slug: impl Into<String>,
        profile: impl Into<String>,
        timeout_ms: u64,
    ) -> Result<(), GraphError> {
        if self.graph.node(node_id).is_none() {
            return Err(GraphError::NodeNotFound(node_id));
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
        let cfg = self.layout_config();
        auto_layout(&mut self.graph, &cfg);
        self.cancel_wiring_silent();
        self.sync_interaction();
        self.last_error = None;
        self.last_status = Some(format!(
            "Applied Sugiyama auto-layout ({}).",
            match self.layout_direction {
                LayoutDirection::LeftToRight => "Left -> Right",
                LayoutDirection::TopToBottom => "Top -> Bottom",
            }
        ));
    }

    /// Toggle Sugiyama layout direction (`LeftToRight` <-> `TopToBottom`) and re-layout.
    pub fn toggle_layout_direction(&mut self) {
        self.push_undo_checkpoint();
        self.layout_direction = match self.layout_direction {
            LayoutDirection::LeftToRight => LayoutDirection::TopToBottom,
            LayoutDirection::TopToBottom => LayoutDirection::LeftToRight,
        };
        let cfg = self.layout_config();
        auto_layout(&mut self.graph, &cfg);
        self.cancel_wiring_silent();
        self.sync_interaction();
        self.last_error = None;
        self.last_status = Some(format!(
            "Applied Sugiyama auto-layout ({}).",
            match self.layout_direction {
                LayoutDirection::LeftToRight => "Left -> Right",
                LayoutDirection::TopToBottom => "Top -> Bottom",
            }
        ));
    }

    /// Undo the previous graph mutation.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        if self.redo_stack.len() >= MAX_UNDO_DEPTH {
            let _ = self.redo_stack.pop_front();
        }
        self.redo_stack.push_back(EditorSnapshot {
            domain: self.domain,
            workflow_name: self.workflow_name.clone(),
            graph: self.graph.clone(),
            meta: self.meta.clone(),
            layout_direction: self.layout_direction,
            export_format: self.export_format,
            next_slug_seq: self.next_slug_seq,
        });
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
        if self.undo_stack.len() >= MAX_UNDO_DEPTH {
            let _ = self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(EditorSnapshot {
            domain: self.domain,
            workflow_name: self.workflow_name.clone(),
            graph: self.graph.clone(),
            meta: self.meta.clone(),
            layout_direction: self.layout_direction,
            export_format: self.export_format,
            next_slug_seq: self.next_slug_seq,
        });
        self.apply_snapshot(next);
        self.last_error = None;
        self.last_status = Some("Redid change.".to_owned());
        true
    }

    // -----------------------------------------------------------------------
    // Viewport camera & pure hit testing
    // -----------------------------------------------------------------------

    /// Adjust zoom clamped to `[MIN_ZOOM, MAX_ZOOM]`.
    pub fn set_zoom(&mut self, next_zoom: f32) {
        if !next_zoom.is_finite() {
            return;
        }
        self.zoom = next_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// Pan camera by screen-space deltas `(dx, dy)`.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.pan_x += dx;
        self.pan_y += dy;
    }

    /// Select `node_id` and pan/center the canvas viewport on that node (used by diagnostic FOCUS).
    pub fn focus_and_center_node(&mut self, node_id: NodeId, width: f32, height: f32) -> bool {
        let Some((cx, cy)) = self.graph.node(node_id).map(|node| {
            let h = node_card_height(node);
            (
                node.x as f32 + NODE_CARD_WIDTH * 0.5,
                node.y as f32 + h * 0.5,
            )
        }) else {
            return false;
        };
        self.select_node(node_id, false);
        if width.is_finite() && height.is_finite() && width > 1.0 && height > 1.0 {
            if self.zoom < 0.75 {
                self.zoom = 0.75;
            }
            self.pan_x = width * 0.5 - cx * self.zoom;
            self.pan_y = height * 0.5 - cy * self.zoom;
        }
        true
    }

    /// Convert world coordinates to screen coordinates inside the canvas.
    #[must_use]
    pub fn world_to_screen(&self, wx: f32, wy: f32) -> (f32, f32) {
        (wx * self.zoom + self.pan_x, wy * self.zoom + self.pan_y)
    }

    /// Convert screen coordinates inside the canvas to world coordinates.
    #[must_use]
    pub fn screen_to_world(&self, sx: f32, sy: f32) -> (f32, f32) {
        let z = self.zoom.max(MIN_ZOOM);
        ((sx - self.pan_x) / z, (sy - self.pan_y) / z)
    }

    /// Center and scale the viewport to fit all nodes cleanly inside `(width, height)`.
    pub fn fit_to_viewport(&mut self, width: f32, height: f32) {
        if self.graph.node_count() == 0
            || !width.is_finite()
            || !height.is_finite()
            || width <= 1.0
            || height <= 1.0
        {
            self.pan_x = FIT_VIEW_PADDING;
            self.pan_y = FIT_VIEW_PADDING;
            self.zoom = 1.0;
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for node in self.graph.nodes() {
            let x = node.x as f32;
            let y = node.y as f32;
            let h = node_card_height(node);
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + NODE_CARD_WIDTH);
            max_y = max_y.max(y + h);
        }

        let content_w = (max_x - min_x).max(1.0);
        let content_h = (max_y - min_y).max(1.0);
        let avail_w = (width - FIT_VIEW_PADDING * 2.0).max(80.0);
        let avail_h = (height - FIT_VIEW_PADDING * 2.0).max(80.0);

        let scale = (avail_w / content_w)
            .min(avail_h / content_h)
            .clamp(MIN_ZOOM, 1.15);
        self.zoom = scale;
        self.pan_x = (width - content_w * scale) * 0.5 - min_x * scale;
        self.pan_y = (height - content_h * scale) * 0.5 - min_y * scale;
    }

    /// Hit test a port socket at world coordinates `(wx, wy)` within `radius` world units.
    #[must_use]
    pub fn hit_test_port(
        &self,
        wx: f32,
        wy: f32,
        radius: f32,
    ) -> Option<(NodeId, PortId, PortDirection)> {
        let r2 = radius * radius;
        for node in self.graph.nodes() {
            for port in node.input_ports.iter().chain(node.output_ports.iter()) {
                if let Some((px, py)) = port_world_position(node, port.id) {
                    let dx = wx - px;
                    let dy = wy - py;
                    if dx * dx + dy * dy <= r2 {
                        return Some((node.id, port.id, port.direction));
                    }
                }
            }
        }
        None
    }

    /// Hit test a node card rectangle at world coordinates `(wx, wy)`.
    #[must_use]
    pub fn hit_test_node(&self, wx: f32, wy: f32) -> Option<NodeId> {
        let mut hit = None;
        for node in self.graph.nodes() {
            let x = node.x as f32;
            let y = node.y as f32;
            let h = node_card_height(node);
            if wx >= x && wx <= x + NODE_CARD_WIDTH && wy >= y && wy <= y + h {
                hit = Some(node.id);
            }
        }
        hit
    }

    // -----------------------------------------------------------------------
    // Live validation & traceability diagnostics
    // -----------------------------------------------------------------------

    /// Compute live topology, completeness, and domain traceability diagnostics.
    #[must_use]
    pub fn validate(&self) -> Vec<GraphDiagnostic> {
        let mut diags = Vec::new();
        let node_ids = self.graph.node_ids();

        if node_ids.is_empty() {
            diags.push(GraphDiagnostic {
                severity: DiagnosticSeverity::Warning,
                code: "graph.empty",
                node_id: None,
                message: "Graph has no nodes yet.".to_owned(),
            });
            return diags;
        }

        // 1. Cycle check (defensive even with dag_mode = true).
        if self.has_cycle() {
            diags.push(GraphDiagnostic {
                severity: DiagnosticSeverity::Error,
                code: "graph.cycle",
                node_id: None,
                message: "Graph contains a directed cycle (DAG invariant violated).".to_owned(),
            });
        }

        // 2. Empty, invalid, or duplicate deterministic IDs (slugs).
        let mut slug_owners: BTreeMap<&str, Vec<NodeId>> = BTreeMap::new();
        for (&nid, meta) in &self.meta {
            let trimmed = meta.slug.trim();
            if trimmed.is_empty() {
                diags.push(GraphDiagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: "node.empty_id",
                    node_id: Some(nid),
                    message: format!("Node {nid} has an empty deterministic ID."),
                });
            } else {
                if !is_valid_node_slug(trimmed) {
                    diags.push(GraphDiagnostic {
                        severity: DiagnosticSeverity::Error,
                        code: "node.invalid_id",
                        node_id: Some(nid),
                        message: format!(
                            "Node ID '{trimmed}' must contain only ASCII letters, digits, '-', '_', or '.'."
                        ),
                    });
                }
                slug_owners.entry(trimmed).or_default().push(nid);
            }
        }
        for (slug, owners) in slug_owners {
            if owners.len() > 1 {
                for &nid in &owners {
                    diags.push(GraphDiagnostic {
                        severity: DiagnosticSeverity::Error,
                        code: "node.duplicate_id",
                        node_id: Some(nid),
                        message: format!("Duplicate node ID '{slug}'."),
                    });
                }
            }
        }

        // 3. Disconnected node detection when multiple nodes exist.
        if node_ids.len() > 1 {
            for &nid in &node_ids {
                if self.graph.edges_for_node(nid).is_empty() {
                    let label = self.graph.node(nid).map_or("node", |n| n.label.as_str());
                    diags.push(GraphDiagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "node.disconnected",
                        node_id: Some(nid),
                        message: format!("'{label}' has no incoming or outgoing edges."),
                    });
                }
            }
        }

        // 4. Domain-specific checks.
        match self.domain {
            EditorDomain::Lattice => self.validate_lattice(&mut diags),
            EditorDomain::Cairn => self.validate_cairn_traceability(&mut diags),
        }

        diags
    }

    fn validate_lattice(&self, diags: &mut Vec<GraphDiagnostic>) {
        for node in self.graph.nodes() {
            let Some(meta) = self.meta.get(&node.id) else {
                continue;
            };
            if let EditorNodeKind::Lattice(kind) = meta.kind {
                if kind.requires_command() && meta.detail.trim().is_empty() {
                    diags.push(GraphDiagnostic {
                        severity: DiagnosticSeverity::Error,
                        code: "lattice.missing_command",
                        node_id: Some(node.id),
                        message: format!(
                            "{} step '{}' is missing a command/spec.",
                            kind.label(),
                            node.label
                        ),
                    });
                }
                if kind.requires_command() && meta.timeout_ms == 0 {
                    diags.push(GraphDiagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "lattice.zero_timeout",
                        node_id: Some(node.id),
                        message: format!("Step '{}' has timeout_ms = 0.", node.label),
                    });
                }
            }
        }
    }

    fn validate_cairn_traceability(&self, diags: &mut Vec<GraphDiagnostic>) {
        let (forward, reverse) = self.node_adjacency();

        for node in self.graph.nodes() {
            let Some(meta) = self.meta.get(&node.id) else {
                continue;
            };
            if meta.detail.trim().is_empty() {
                diags.push(GraphDiagnostic {
                    severity: DiagnosticSeverity::Warning,
                    code: "cairn.empty_detail",
                    node_id: Some(node.id),
                    message: format!("'{}' has an empty specification body.", node.label),
                });
            }

            if let EditorNodeKind::Cairn(kind) = meta.kind {
                match kind {
                    CairnNodeKind::Task => {
                        let ancestors = reachable_from(node.id, &reverse);
                        let has_upstream_spec = ancestors.iter().any(|aid| {
                            matches!(
                                self.meta.get(aid).map(|m| m.kind),
                                Some(EditorNodeKind::Cairn(CairnNodeKind::SpecReq))
                            )
                        });
                        if !has_upstream_spec {
                            diags.push(GraphDiagnostic {
                                severity: DiagnosticSeverity::Error,
                                code: "cairn.orphan_task",
                                node_id: Some(node.id),
                                message: format!(
                                    "Orphan task '{}' has no upstream SpecReq.",
                                    node.label
                                ),
                            });
                        }
                    }
                    CairnNodeKind::SpecReq => {
                        let descendants = reachable_from(node.id, &forward);
                        let has_verify_gate = descendants.iter().any(|did| {
                            matches!(
                                self.meta.get(did).map(|m| m.kind),
                                Some(EditorNodeKind::Cairn(CairnNodeKind::VerifyGate))
                            )
                        });
                        if !has_verify_gate {
                            diags.push(GraphDiagnostic {
                                severity: DiagnosticSeverity::Error,
                                code: "cairn.unverified_spec",
                                node_id: Some(node.id),
                                message: format!(
                                    "SpecReq '{}' has no downstream VerifyGate.",
                                    node.label
                                ),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Export & Import (Lattice JSON / Nickel, Cairn JSON / Markdown)
    // -----------------------------------------------------------------------

    /// Render the live export preview string for the current domain and selected [`ExportFormat`].
    #[must_use]
    pub fn render_export_preview(&self) -> String {
        match (self.domain, self.export_format) {
            (EditorDomain::Lattice, ExportFormat::Json) => self
                .export_lattice_json()
                .unwrap_or_else(|e| format!("// export error: {e}")),
            (EditorDomain::Lattice, ExportFormat::Nickel | ExportFormat::Markdown) => {
                self.export_lattice_nickel()
            }
            (EditorDomain::Cairn, ExportFormat::Json) => self
                .export_cairn_json()
                .unwrap_or_else(|e| format!("// export error: {e}")),
            (EditorDomain::Cairn, ExportFormat::Markdown | ExportFormat::Nickel) => {
                self.export_cairn_markdown()
            }
        }
    }

    /// Export the current Lattice graph as deterministic, content-addressed Lattice workflow JSON.
    pub fn export_lattice_json(&self) -> Result<String, String> {
        let mut steps = Vec::new();
        let mut id_to_slug = BTreeMap::new();
        for node in self.graph.nodes() {
            let slug = self.node_slug(node.id);
            id_to_slug.insert(node.id, slug);
        }

        let (_, reverse) = self.node_adjacency();
        for node in self.graph.nodes() {
            let meta = self.meta.get(&node.id);
            let kind = match meta.map(|m| m.kind) {
                Some(EditorNodeKind::Lattice(k)) => k,
                _ => LatticeNodeKind::Build,
            };
            let mut deps: Vec<String> = reverse
                .get(&node.id)
                .into_iter()
                .flatten()
                .filter_map(|pred| id_to_slug.get(pred).cloned())
                .collect();
            deps.sort();
            deps.dedup();
            steps.push(LatticeStepJson {
                id: id_to_slug
                    .get(&node.id)
                    .cloned()
                    .unwrap_or_else(|| format!("node-{}", node.id.0)),
                kind: kind.as_str().to_owned(),
                label: node.label.clone(),
                command: meta.map_or_else(String::new, |m| m.detail.clone()),
                profile: meta
                    .map_or_else(|| kind.default_profile().to_owned(), |m| m.profile.clone()),
                timeout_ms: meta.map_or(DEFAULT_LATTICE_TIMEOUT_MS, |m| m.timeout_ms),
                depends_on: deps,
                position: Some([node.x, node.y]),
            });
        }

        let mut wires = Vec::new();
        for edge in self.graph.edges() {
            if let (Some(src_node), Some(tgt_node), Some(src_port), Some(tgt_port)) = (
                self.graph.port_owner(edge.source),
                self.graph.port_owner(edge.target),
                self.graph.port(edge.source),
                self.graph.port(edge.target),
            ) && let (Some(from_step), Some(to_step)) =
                (id_to_slug.get(&src_node), id_to_slug.get(&tgt_node))
            {
                wires.push(WorkflowWireJson {
                    from_step: from_step.clone(),
                    from_port: src_port.label.clone(),
                    to_step: to_step.clone(),
                    to_port: tgt_port.label.clone(),
                });
            }
        }

        let canonical_body = serde_json::to_string(&(&self.workflow_name, &steps, &wires))
            .map_err(|e| format!("serialize lattice canonical body: {e}"))?;
        let digest = blake3::hash(canonical_body.as_bytes()).to_hex().to_string();

        let doc = LatticeWorkflowJson {
            schema_version: "lattice.workflow.v1".to_owned(),
            workflow_id: self.workflow_name.clone(),
            content_blake3: digest,
            steps,
            wires,
        };
        serde_json::to_string_pretty(&doc).map_err(|e| format!("serialize lattice json: {e}"))
    }

    /// Import a Lattice workflow JSON document back into an editable [`GraphEditorState`].
    pub fn import_lattice_json(raw: &str) -> Result<Self, String> {
        let doc: LatticeWorkflowJson =
            serde_json::from_str(raw).map_err(|e| format!("invalid lattice JSON: {e}"))?;
        if doc.steps.is_empty() {
            return Err("lattice workflow JSON must contain at least one step".to_owned());
        }

        let mut ed = Self::empty(
            EditorDomain::Lattice,
            if doc.workflow_id.trim().is_empty() {
                "imported-lattice".to_owned()
            } else {
                doc.workflow_id.clone()
            },
        );

        let mut slug_to_id: BTreeMap<String, NodeId> = BTreeMap::new();
        let mut all_positioned = true;
        for step in &doc.steps {
            let trimmed_id = step.id.trim();
            if trimmed_id.is_empty() {
                return Err("lattice step id cannot be empty".to_owned());
            }
            if slug_to_id.contains_key(trimmed_id) {
                return Err(format!("duplicate lattice step id '{trimmed_id}'"));
            }
            let kind = LatticeNodeKind::parse(&step.kind)?;
            let label = if step.label.trim().is_empty() {
                trimmed_id.to_owned()
            } else {
                step.label.clone()
            };
            let profile = if step.profile.trim().is_empty() {
                kind.default_profile().to_owned()
            } else {
                step.profile.clone()
            };
            let nid = ed.insert_node_raw(
                trimmed_id,
                EditorNodeKind::Lattice(kind),
                &label,
                &step.command,
                &profile,
                step.timeout_ms,
                false,
            );
            if let Some([x, y]) = step.position {
                if let Some(node) = ed.graph.node_mut(nid) {
                    node.x = x;
                    node.y = y;
                }
            } else {
                all_positioned = false;
            }
            slug_to_id.insert(trimmed_id.to_owned(), nid);
        }

        if !doc.wires.is_empty() {
            for wire in &doc.wires {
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
        } else {
            // Reconstruct typed edges from `depends_on`.
            for step in &doc.steps {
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
        }

        if !all_positioned {
            let cfg = ed.layout_config();
            auto_layout(&mut ed.graph, &cfg);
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

    /// Generate a typed Nickel (`.ncl`) workflow specification preview for Lattice mode.
    #[must_use]
    pub fn export_lattice_nickel(&self) -> String {
        let mut out = String::new();
        out.push_str("# Generated by Kiln Cockpit Visual Editor (Lattice · rat-nodegraph)\n");
        out.push_str(
            "let StepKind = [| 'trigger, 'build, 'test, 'gate, 'artifact, 'deploy, 'hook |] in\n",
        );
        out.push_str("{\n");
        out.push_str(&format!(
            "  workflow_id = \"{}\",\n",
            escape_nickel_string(&self.workflow_name)
        ));
        out.push_str("  schema_version = \"lattice.workflow.v1\",\n");
        out.push_str("  steps = {\n");

        let mut id_to_slug = BTreeMap::new();
        for node in self.graph.nodes() {
            id_to_slug.insert(node.id, self.node_slug(node.id));
        }
        let (_, reverse) = self.node_adjacency();

        for node in self.graph.nodes() {
            let slug = id_to_slug.get(&node.id).map_or("step", String::as_str);
            let meta = self.meta.get(&node.id);
            let kind = match meta.map(|m| m.kind) {
                Some(EditorNodeKind::Lattice(k)) => k,
                _ => LatticeNodeKind::Build,
            };
            let mut deps: Vec<String> = reverse
                .get(&node.id)
                .into_iter()
                .flatten()
                .filter_map(|pred| id_to_slug.get(pred).cloned())
                .collect();
            deps.sort();
            deps.dedup();
            let deps_ncl = deps
                .iter()
                .map(|d| format!("\"{}\"", escape_nickel_string(d)))
                .collect::<Vec<_>>()
                .join(", ");

            out.push_str(&format!("    \"{}\" = {{\n", escape_nickel_string(slug)));
            out.push_str(&format!("      kind | StepKind = '{},\n", kind.as_str()));
            out.push_str(&format!(
                "      label = \"{}\",\n",
                escape_nickel_string(&node.label)
            ));
            out.push_str(&format!(
                "      profile = \"{}\",\n",
                escape_nickel_string(meta.map_or(kind.default_profile(), |m| m.profile.as_str()))
            ));
            out.push_str(&format!(
                "      timeout_ms = {},\n",
                meta.map_or(DEFAULT_LATTICE_TIMEOUT_MS, |m| m.timeout_ms)
            ));
            out.push_str(&format!(
                "      command = \"{}\",\n",
                escape_nickel_string(meta.map_or("", |m| m.detail.as_str()))
            ));
            out.push_str(&format!("      depends_on = [{deps_ncl}],\n"));
            out.push_str("    },\n");
        }

        out.push_str("  },\n");
        out.push_str("}\n");
        out
    }

    /// Export the current Cairn DAG as deterministic JSON.
    pub fn export_cairn_json(&self) -> Result<String, String> {
        let mut nodes_json = Vec::new();
        let mut id_to_slug = BTreeMap::new();
        for node in self.graph.nodes() {
            id_to_slug.insert(node.id, self.node_slug(node.id));
        }

        for node in self.graph.nodes() {
            let meta = self.meta.get(&node.id);
            let kind = match meta.map(|m| m.kind) {
                Some(EditorNodeKind::Cairn(k)) => k,
                _ => CairnNodeKind::Task,
            };
            nodes_json.push(CairnNodeJson {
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

        let mut wires = Vec::new();
        for edge in self.graph.edges() {
            if let (Some(src_node), Some(tgt_node), Some(src_port), Some(tgt_port)) = (
                self.graph.port_owner(edge.source),
                self.graph.port_owner(edge.target),
                self.graph.port(edge.source),
                self.graph.port(edge.target),
            ) && let (Some(from_step), Some(to_step)) =
                (id_to_slug.get(&src_node), id_to_slug.get(&tgt_node))
            {
                wires.push(WorkflowWireJson {
                    from_step: from_step.clone(),
                    from_port: src_port.label.clone(),
                    to_step: to_step.clone(),
                    to_port: tgt_port.label.clone(),
                });
            }
        }

        let doc = CairnGraphJson {
            schema_version: "cairn.graph.v1".to_owned(),
            package_id: self.workflow_name.clone(),
            nodes: nodes_json,
            wires,
        };
        serde_json::to_string_pretty(&doc).map_err(|e| format!("serialize cairn json: {e}"))
    }

    /// Import a Cairn graph JSON document back into an editable [`GraphEditorState`].
    pub fn import_cairn_json(raw: &str) -> Result<Self, String> {
        let doc: CairnGraphJson =
            serde_json::from_str(raw).map_err(|e| format!("invalid cairn JSON: {e}"))?;
        if doc.nodes.is_empty() {
            return Err("cairn graph JSON must contain at least one node".to_owned());
        }

        let mut ed = Self::empty(
            EditorDomain::Cairn,
            if doc.package_id.trim().is_empty() {
                "imported-cairn".to_owned()
            } else {
                doc.package_id.clone()
            },
        );
        let mut slug_to_id = BTreeMap::new();
        let mut all_positioned = true;
        for entry in &doc.nodes {
            let trimmed_id = entry.id.trim();
            if trimmed_id.is_empty() {
                return Err("cairn node id cannot be empty".to_owned());
            }
            if slug_to_id.contains_key(trimmed_id) {
                return Err(format!("duplicate cairn node id '{trimmed_id}'"));
            }
            let kind = CairnNodeKind::parse(&entry.kind)?;
            let nid = ed.insert_node_raw(
                trimmed_id,
                EditorNodeKind::Cairn(kind),
                &entry.label,
                &entry.detail,
                "cairn-lifecycle",
                0,
                entry.completed,
            );
            if let Some([x, y]) = entry.position {
                if let Some(node) = ed.graph.node_mut(nid) {
                    node.x = x;
                    node.y = y;
                }
            } else {
                all_positioned = false;
            }
            slug_to_id.insert(trimmed_id.to_owned(), nid);
        }

        for wire in &doc.wires {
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

        if !all_positioned {
            let cfg = ed.layout_config();
            auto_layout(&mut ed.graph, &cfg);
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

    /// Generate structured Cairn Markdown (`proposal.md` + `tasks.md` sections) from the DAG.
    #[must_use]
    pub fn export_cairn_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("# Cairn Package: {}\n\n", self.workflow_name));

        let by_kind = |target: CairnNodeKind| -> Vec<(&Node, &NodeMeta)> {
            self.graph
                .nodes()
                .filter_map(|n| {
                    let meta = self.meta.get(&n.id)?;
                    if meta.kind == EditorNodeKind::Cairn(target) {
                        Some((n, meta))
                    } else {
                        None
                    }
                })
                .collect()
        };

        out.push_str("## proposal.md\n\n");
        let proposals = by_kind(CairnNodeKind::Proposal);
        if proposals.is_empty() {
            out.push_str("- _No proposal nodes defined._\n\n");
        } else {
            for (node, meta) in proposals {
                out.push_str(&format!(
                    "### {}\n\n{}\n\n",
                    single_line_markdown(&node.label),
                    meta.detail.trim()
                ));
            }
        }

        let designs = by_kind(CairnNodeKind::Design);
        if !designs.is_empty() {
            out.push_str("## design.md\n\n");
            for (node, meta) in designs {
                out.push_str(&format!(
                    "### {}\n\n{}\n\n",
                    single_line_markdown(&node.label),
                    meta.detail.trim()
                ));
            }
        }

        let specs = by_kind(CairnNodeKind::SpecReq);
        if !specs.is_empty() {
            out.push_str("## Specifications\n\n");
            for (node, meta) in specs {
                out.push_str(&format!(
                    "- **{}**: {}\n",
                    single_line_markdown(&node.label),
                    single_line_markdown(&meta.detail)
                ));
            }
            out.push('\n');
        }

        out.push_str("## tasks.md\n\n");
        let tasks = by_kind(CairnNodeKind::Task);
        if tasks.is_empty() {
            out.push_str("- [ ] _No tasks defined._\n\n");
        } else {
            for (node, meta) in tasks {
                let mark = if meta.completed { "x" } else { " " };
                out.push_str(&format!(
                    "- [{mark}] **{}** — {}\n",
                    single_line_markdown(&node.label),
                    single_line_markdown(&meta.detail)
                ));
            }
            out.push('\n');
        }

        let gates = by_kind(CairnNodeKind::VerifyGate);
        if !gates.is_empty() {
            out.push_str("## Verification Gates\n\n");
            for (node, meta) in gates {
                out.push_str(&format!(
                    "- `{}`: {}\n",
                    single_line_markdown(&node.label),
                    single_line_markdown(&meta.detail)
                ));
            }
            out.push('\n');
        }

        let evidence = by_kind(CairnNodeKind::Evidence);
        if !evidence.is_empty() {
            out.push_str("## Evidence Receipts\n\n");
            for (node, meta) in evidence {
                out.push_str(&format!(
                    "- **{}**: {}\n",
                    single_line_markdown(&node.label),
                    single_line_markdown(&meta.detail)
                ));
            }
        }

        out
    }

    // -----------------------------------------------------------------------
    // Internal helpers
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn insert_node_raw(
        &mut self,
        slug: impl Into<String>,
        kind: EditorNodeKind,
        label: impl Into<String>,
        detail: impl Into<String>,
        profile: impl Into<String>,
        timeout_ms: u64,
        completed: bool,
    ) -> NodeId {
        let inputs = kind.input_ports();
        let outputs = kind.output_ports();
        let id = self.graph.add_node(label, &inputs, &outputs);
        self.meta.insert(
            id,
            NodeMeta {
                slug: slug.into(),
                kind,
                detail: detail.into(),
                profile: profile.into(),
                timeout_ms,
                completed,
            },
        );
        self.next_slug_seq = self.next_slug_seq.saturating_add(1);
        id
    }

    fn wire_by_label(
        &mut self,
        src_node: NodeId,
        src_port_label: &str,
        tgt_node: NodeId,
        tgt_port_label: &str,
    ) -> Result<(), GraphError> {
        let src_port = self
            .graph
            .node(src_node)
            .and_then(|n| n.output_ports.iter().find(|p| p.label == src_port_label))
            .map(|p| p.id)
            .ok_or(GraphError::NodeNotFound(src_node))?;
        let tgt_port = self
            .graph
            .node(tgt_node)
            .and_then(|n| n.input_ports.iter().find(|p| p.label == tgt_port_label))
            .map(|p| p.id)
            .ok_or(GraphError::NodeNotFound(tgt_node))?;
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

    fn wire_first_compatible(
        &mut self,
        src_node: NodeId,
        tgt_node: NodeId,
    ) -> Result<(), GraphError> {
        let candidate = {
            let Some(sn) = self.graph.node(src_node) else {
                return Err(GraphError::NodeNotFound(src_node));
            };
            let Some(tn) = self.graph.node(tgt_node) else {
                return Err(GraphError::NodeNotFound(tgt_node));
            };
            // Prefer non-`dep` semantic port match first, then fall back to `dep`.
            let mut found = None;
            for sp in &sn.output_ports {
                if sp.type_tag == "dep" {
                    continue;
                }
                if let Some(tp) = tn.input_ports.iter().find(|tp| tp.type_tag == sp.type_tag) {
                    found = Some((sp.id, tp.id));
                    break;
                }
            }
            if found.is_none() {
                for sp in &sn.output_ports {
                    if let Some(tp) = tn.input_ports.iter().find(|tp| tp.type_tag == sp.type_tag) {
                        found = Some((sp.id, tp.id));
                        break;
                    }
                }
            }
            found
        };
        let Some((sp, tp)) = candidate else {
            return Err(GraphError::IncompatibleTypes {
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

    fn cancel_wiring_silent(&mut self) {
        if self.wiring_source().is_some() {
            let _ = reduce_nodegraph(&mut self.interaction, NodeGraphMessage::Cancel);
        }
    }

    fn apply_snapshot(&mut self, snap: EditorSnapshot) {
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

    fn sync_interaction(&mut self) {
        self.graph_generation = self.graph_generation.saturating_add(1);
        let snapshot = build_interaction_snapshot(self.graph_generation, &self.graph);
        let _ = reduce_nodegraph(
            &mut self.interaction,
            NodeGraphMessage::ReplaceGraph { snapshot },
        );
    }

    fn generate_unique_slug(&mut self, kind: EditorNodeKind, label: &str) -> String {
        let existing: BTreeSet<&str> = self.meta.values().map(|m| m.slug.as_str()).collect();
        let base = slugify(if label.trim().is_empty() {
            kind.as_str()
        } else {
            label
        });
        if !existing.contains(base.as_str()) {
            return base;
        }
        loop {
            let candidate = format!("{base}-{}", self.next_slug_seq);
            self.next_slug_seq = self.next_slug_seq.saturating_add(1);
            if !existing.contains(candidate.as_str()) {
                return candidate;
            }
        }
    }

    fn next_new_node_position(&self, exclude: NodeId) -> (i32, i32) {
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
            Some(mx) => (mx + i32::from(LAYOUT_NODE_WIDTH + 48), base_y),
            None => (32, 32),
        }
    }

    fn node_slug(&self, id: NodeId) -> String {
        self.meta
            .get(&id)
            .map(|m| m.slug.trim())
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("node-{}", id.0), ToOwned::to_owned)
    }

    fn node_adjacency(&self) -> (BTreeMap<NodeId, Vec<NodeId>>, BTreeMap<NodeId, Vec<NodeId>>) {
        let mut forward: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        let mut reverse: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        for node in self.graph.nodes() {
            forward.entry(node.id).or_default();
            reverse.entry(node.id).or_default();
        }
        for edge in self.graph.edges() {
            if let (Some(src), Some(tgt)) = (
                self.graph.port_owner(edge.source),
                self.graph.port_owner(edge.target),
            ) {
                forward.entry(src).or_default().push(tgt);
                reverse.entry(tgt).or_default().push(src);
            }
        }
        (forward, reverse)
    }

    fn has_cycle(&self) -> bool {
        let (forward, _) = self.node_adjacency();
        let mut in_degree: BTreeMap<NodeId, usize> = BTreeMap::new();
        for &nid in forward.keys() {
            in_degree.insert(nid, 0);
        }
        for targets in forward.values() {
            for &tgt in targets {
                if let Some(deg) = in_degree.get_mut(&tgt) {
                    *deg = deg.saturating_add(1);
                }
            }
        }
        let mut queue: VecDeque<NodeId> = in_degree
            .iter()
            .filter_map(|(&nid, &deg)| (deg == 0).then_some(nid))
            .collect();
        let mut visited = 0usize;
        while let Some(curr) = queue.pop_front() {
            visited += 1;
            if let Some(neighbors) = forward.get(&curr) {
                for &nxt in neighbors {
                    if let Some(deg) = in_degree.get_mut(&nxt) {
                        *deg = deg.saturating_sub(1);
                        if *deg == 0 {
                            queue.push_back(nxt);
                        }
                    }
                }
            }
        }
        visited < forward.len()
    }
}

// ---------------------------------------------------------------------------
// Pure card geometry & helpers
// ---------------------------------------------------------------------------

/// Compute the world-space height of a node card from its input/output port counts.
#[must_use]
pub fn node_card_height(node: &Node) -> f32 {
    let rows = node.input_ports.len().max(node.output_ports.len());
    let computed = NODE_HEADER_HEIGHT + (rows as f32) * NODE_PORT_ROW_HEIGHT + NODE_FOOTER_HEIGHT;
    computed.max(NODE_MIN_HEIGHT)
}

/// Compute the world-space `(x, y)` socket center for `port_id` on `node`.
#[must_use]
pub fn port_world_position(node: &Node, port_id: PortId) -> Option<(f32, f32)> {
    let base_x = node.x as f32;
    let base_y = node.y as f32 + NODE_HEADER_HEIGHT + NODE_PORT_ROW_HEIGHT * 0.5;
    if let Some(idx) = node.input_ports.iter().position(|p| p.id == port_id) {
        return Some((base_x, base_y + (idx as f32) * NODE_PORT_ROW_HEIGHT));
    }
    if let Some(idx) = node.output_ports.iter().position(|p| p.id == port_id) {
        return Some((
            base_x + NODE_CARD_WIDTH,
            base_y + (idx as f32) * NODE_PORT_ROW_HEIGHT,
        ));
    }
    None
}

/// Return all edges incident on `node_id` as `(is_outgoing, Edge, peer_label, port_label)`.
#[must_use]
pub fn describe_incident_edges(
    graph: &Graph,
    node_id: NodeId,
) -> Vec<(bool, EdgeId, String, String)> {
    let mut out = Vec::new();
    for edge in graph.edges() {
        let src_owner = graph.port_owner(edge.source);
        let tgt_owner = graph.port_owner(edge.target);
        if src_owner == Some(node_id)
            && let Some(peer_id) = tgt_owner
        {
            let peer_label = graph
                .node(peer_id)
                .map_or_else(|| peer_id.to_string(), |n| n.label.clone());
            let src_label = graph.port(edge.source).map_or("out", |p| p.label.as_str());
            let tgt_label = graph.port(edge.target).map_or("in", |p| p.label.as_str());
            out.push((
                true,
                EdgeId {
                    source: edge.source,
                    target: edge.target,
                },
                peer_label,
                format!("{src_label} -> {tgt_label}"),
            ));
        } else if tgt_owner == Some(node_id)
            && let Some(peer_id) = src_owner
        {
            let peer_label = graph
                .node(peer_id)
                .map_or_else(|| peer_id.to_string(), |n| n.label.clone());
            let src_label = graph.port(edge.source).map_or("out", |p| p.label.as_str());
            let tgt_label = graph.port(edge.target).map_or("in", |p| p.label.as_str());
            out.push((
                false,
                EdgeId {
                    source: edge.source,
                    target: edge.target,
                },
                peer_label,
                format!("{src_label} -> {tgt_label}"),
            ));
        }
    }
    out
}

/// Resolve an export directory path inside `$XDG_STATE_HOME` or `$HOME/.local/state`.
#[must_use]
pub fn resolve_export_file_path(
    xdg_state_home: Option<&str>,
    home: Option<&str>,
    workflow_name: &str,
    format: ExportFormat,
) -> Option<std::path::PathBuf> {
    let base = xdg_state_home
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            home.map(str::trim)
                .filter(|v| !v.is_empty())
                .map(|h| std::path::PathBuf::from(h).join(".local").join("state"))
        })?;
    let safe_name = slugify(workflow_name);
    Some(
        base.join("kiln-cockpit")
            .join("exports")
            .join(format!("{safe_name}.{}", format.extension())),
    )
}

fn build_interaction_snapshot(generation: u64, graph: &Graph) -> NodeGraphSnapshot {
    NodeGraphSnapshot::from_graph(generation, graph).unwrap_or_else(|_| {
        let empty = Graph::new();
        // An empty graph is always well within MAX_INTERACTION_* bounds.
        NodeGraphSnapshot::from_graph(generation, &empty)
            .unwrap_or_else(|_| unreachable!("empty graph snapshot cannot exceed bounds"))
    })
}

fn reachable_from(start: NodeId, adj: &BTreeMap<NodeId, Vec<NodeId>>) -> BTreeSet<NodeId> {
    let mut visited = BTreeSet::new();
    let mut stack = Vec::new();
    if let Some(neighbors) = adj.get(&start) {
        stack.extend(neighbors.iter().copied());
    }
    while let Some(curr) = stack.pop() {
        if visited.insert(curr)
            && let Some(nexts) = adj.get(&curr)
        {
            stack.extend(nexts.iter().copied());
        }
    }
    visited
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "node".to_owned()
    } else {
        trimmed
    }
}

fn is_valid_node_slug(trimmed: &str) -> bool {
    !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn single_line_markdown(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escape_nickel_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' if chars.peek() == Some(&'{') => {
                out.push_str("\\%");
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn first_meaningful_line<'a>(body: &'a str, fallback: &'a str) -> &'a str {
    body.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .unwrap_or(fallback)
}

fn truncate_label(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

// ---------------------------------------------------------------------------
// Wire JSON schemas
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LatticeWorkflowJson {
    schema_version: String,
    workflow_id: String,
    #[serde(default)]
    content_blake3: String,
    steps: Vec<LatticeStepJson>,
    #[serde(default)]
    wires: Vec<WorkflowWireJson>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LatticeStepJson {
    id: String,
    kind: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    command: String,
    #[serde(default)]
    profile: String,
    #[serde(default = "default_timeout")]
    timeout_ms: u64,
    #[serde(default)]
    depends_on: Vec<String>,
    #[serde(default)]
    position: Option<[i32; 2]>,
}

const fn default_timeout() -> u64 {
    DEFAULT_LATTICE_TIMEOUT_MS
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct WorkflowWireJson {
    from_step: String,
    from_port: String,
    to_step: String,
    to_port: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CairnGraphJson {
    schema_version: String,
    package_id: String,
    nodes: Vec<CairnNodeJson>,
    #[serde(default)]
    wires: Vec<WorkflowWireJson>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CairnNodeJson {
    id: String,
    kind: String,
    label: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    completed: bool,
    #[serde(default)]
    position: Option<[i32; 2]>,
}

// Keep `Edge` imported/reachable for external callers if needed.
#[allow(dead_code)]
fn _edge_as_id(edge: &Edge) -> EdgeId {
    EdgeId {
        source: edge.source,
        target: edge.target,
    }
}

// ---------------------------------------------------------------------------
// Unit tests (positive + negative)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::CairnTaskItemView;

    #[test]
    fn lattice_template_creates_valid_dag_with_sugiyama_layout() {
        let ed = GraphEditorState::new_lattice_template();
        assert_eq!(ed.domain, EditorDomain::Lattice);
        assert_eq!(ed.graph().node_count(), 7);
        assert_eq!(ed.graph().edge_count(), 7);
        assert!(ed.graph().dag_mode);

        // Zero errors or warnings in the starter template.
        let diags = ed.validate();
        assert!(
            diags.is_empty(),
            "expected clean starter template, got: {diags:?}"
        );

        // Verify Sugiyama layout placed nodes monotonically left-to-right along dependency chain.
        let trigger = ed
            .graph()
            .nodes()
            .find(|n| n.label == "Merge Candidate")
            .map(|n| n.x);
        let build = ed
            .graph()
            .nodes()
            .find(|n| n.label == "Nix Build")
            .map(|n| n.x);
        let deploy = ed
            .graph()
            .nodes()
            .find(|n| n.label == "Deploy Host")
            .map(|n| n.x);
        let hook = ed
            .graph()
            .nodes()
            .find(|n| n.label == "Swarm Announce Hook")
            .map(|n| n.x);
        assert!(trigger < build);
        assert!(build < deploy);
        assert!(deploy < hook);
    }

    #[test]
    fn lattice_connect_valid_edge_and_reject_cycle_and_mismatched_port_types() {
        let mut ed = GraphEditorState::empty(EditorDomain::Lattice, "test-dag");
        let a = ed.add_node(
            EditorNodeKind::Lattice(LatticeNodeKind::Trigger),
            "Trigger A",
            "event: push",
        );
        let b = ed.add_node(
            EditorNodeKind::Lattice(LatticeNodeKind::Build),
            "Build B",
            "nix build",
        );
        let c = ed.add_node(
            EditorNodeKind::Lattice(LatticeNodeKind::Test),
            "Test C",
            "cargo test",
        );

        let a_fire = ed
            .graph()
            .node(a)
            .and_then(|n| n.output_ports.iter().find(|p| p.label == "fire"))
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        let b_trigger = ed
            .graph()
            .node(b)
            .and_then(|n| n.input_ports.iter().find(|p| p.label == "trigger"))
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        let b_artifact = ed
            .graph()
            .node(b)
            .and_then(|n| n.output_ports.iter().find(|p| p.label == "artifact"))
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        let c_artifact = ed
            .graph()
            .node(c)
            .and_then(|n| n.input_ports.iter().find(|p| p.label == "artifact"))
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());

        // Positive: compatible port types connect cleanly.
        assert!(ed.connect_ports(a_fire, b_trigger).is_ok());
        assert!(ed.connect_ports(b_artifact, c_artifact).is_ok());
        assert_eq!(ed.graph().edge_count(), 2);

        // Negative 1: mismatched port types (`event` -> `artifact`) rejected by rat-nodegraph.
        let mismatch = ed.connect_ports(a_fire, c_artifact);
        assert!(matches!(
            mismatch,
            Err(GraphError::IncompatibleTypes { .. })
        ));
        assert!(
            ed.last_error
                .as_deref()
                .is_some_and(|e| e.contains("incompatible"))
        );

        // Negative 2: cycle rejection (`C.dep` -> `B.dep`) rejected by rat-nodegraph DAG mode.
        let c_dep_out = ed
            .graph()
            .node(c)
            .and_then(|n| n.output_ports.iter().find(|p| p.label == "dep"))
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        let b_dep_in = ed
            .graph()
            .node(b)
            .and_then(|n| n.input_ports.iter().find(|p| p.label == "dep"))
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        let cycle = ed.connect_ports(c_dep_out, b_dep_in);
        assert_eq!(cycle, Err(GraphError::WouldCycle));
        assert!(
            ed.last_error
                .as_deref()
                .is_some_and(|e| e.contains("cycle"))
        );

        // Negative 3: self-loop rejected.
        let b_dep_out = ed
            .graph()
            .node(b)
            .and_then(|n| n.output_ports.iter().find(|p| p.label == "dep"))
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        assert_eq!(
            ed.connect_ports(b_dep_out, b_dep_in),
            Err(GraphError::SelfLoop)
        );

        // Negative 4: wrong direction (input -> output) rejected.
        assert_eq!(
            ed.connect_ports(b_trigger, a_fire),
            Err(GraphError::WrongDirection)
        );
    }

    #[test]
    fn lattice_json_export_reimport_round_trip_and_nickel_preview() {
        let ed = GraphEditorState::new_lattice_template();
        let json = ed
            .export_lattice_json()
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(json.contains("\"schema_version\": \"lattice.workflow.v1\""));
        assert!(json.contains("\"content_blake3\""));
        assert!(json.contains("\"depends_on\""));

        let reimported =
            GraphEditorState::import_lattice_json(&json).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(reimported.domain, EditorDomain::Lattice);
        assert_eq!(reimported.graph().node_count(), ed.graph().node_count());
        assert_eq!(reimported.graph().edge_count(), ed.graph().edge_count());
        assert!(reimported.validate().is_empty());

        // Also test depends_on-only JSON import (no explicit wires or positions).
        let minimal = r#"{
            "schema_version": "lattice.workflow.v1",
            "workflow_id": "minimal-ci",
            "steps": [
                {"id": "trg", "kind": "trigger", "label": "Push", "command": "push:main"},
                {"id": "bld", "kind": "build", "label": "Build", "command": "nix build", "depends_on": ["trg"]},
                {"id": "tst", "kind": "test", "label": "Test", "command": "cargo test", "depends_on": ["bld"]}
            ]
        }"#;
        let from_deps =
            GraphEditorState::import_lattice_json(minimal).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(from_deps.graph().node_count(), 3);
        assert_eq!(from_deps.graph().edge_count(), 2);
        assert!(from_deps.validate().is_empty());

        // Negative JSON imports: invalid syntax, empty steps, duplicate IDs, unknown kind, cycle.
        assert!(GraphEditorState::import_lattice_json("not-json").is_err());
        assert!(
            GraphEditorState::import_lattice_json(
                r#"{"schema_version":"v1","workflow_id":"x","steps":[]}"#
            )
            .is_err()
        );
        assert!(
            GraphEditorState::import_lattice_json(
                r#"{"schema_version":"v1","workflow_id":"x","steps":[
                    {"id":"dup","kind":"build","command":"a"},
                    {"id":"dup","kind":"test","command":"b"}
                ]}"#
            )
            .is_err()
        );
        assert!(
            GraphEditorState::import_lattice_json(
                r#"{"schema_version":"v1","workflow_id":"x","steps":[
                    {"id":"a","kind":"bogus","command":"a"}
                ]}"#
            )
            .is_err()
        );
        assert!(
            GraphEditorState::import_lattice_json(
                r#"{"schema_version":"v1","workflow_id":"x","steps":[
                    {"id":"a","kind":"build","command":"a","depends_on":["b"]},
                    {"id":"b","kind":"build","command":"b","depends_on":["a"]}
                ]}"#
            )
            .is_err()
        );

        // Live Nickel preview generation.
        let ncl = ed.export_lattice_nickel();
        assert!(ncl.contains(
            "let StepKind = [| 'trigger, 'build, 'test, 'gate, 'artifact, 'deploy, 'hook |]"
        ));
        assert!(ncl.contains("workflow_id = \"kiln-factory-gate\""));
        assert!(ncl.contains("kind | StepKind = 'build"));
        assert!(ncl.contains("depends_on = [\"nix-build\"]"));
    }

    #[test]
    fn lattice_diagnostics_flag_missing_command_duplicate_id_and_disconnected_node() {
        let mut ed = GraphEditorState::new_lattice_template();
        let orphan = ed.add_node(
            EditorNodeKind::Lattice(LatticeNodeKind::Deploy),
            "Broken Deploy",
            "   ",
        );
        let _ = ed.update_node_metadata(orphan, "nix-build", "onix-deploy", 0);

        let diags = ed.validate();
        assert!(
            diags
                .iter()
                .any(|d| d.code == "node.disconnected" && d.node_id == Some(orphan))
        );
        assert!(
            diags
                .iter()
                .any(|d| d.code == "lattice.missing_command" && d.node_id == Some(orphan))
        );
        assert!(
            diags
                .iter()
                .any(|d| d.code == "lattice.zero_timeout" && d.node_id == Some(orphan))
        );
        assert!(
            diags
                .iter()
                .any(|d| d.code == "node.duplicate_id" && d.node_id == Some(orphan))
        );
    }

    #[test]
    fn cairn_template_and_live_project_projection_and_traceability_diagnostics() {
        let ed = GraphEditorState::new_cairn_template();
        assert_eq!(ed.domain, EditorDomain::Cairn);
        assert_eq!(ed.graph().node_count(), 8);
        assert!(ed.validate().is_empty());

        // Markdown export includes proposal.md and tasks.md sections.
        let md = ed.export_cairn_markdown();
        assert!(md.contains("## proposal.md"));
        assert!(md.contains("## tasks.md"));
        assert!(md.contains("r[editor.dag.acyclic]"));

        // Cairn JSON round-trip.
        let cairn_json = ed
            .export_cairn_json()
            .unwrap_or_else(|e| unreachable!("{e}"));
        let cairn_back = GraphEditorState::import_cairn_json(&cairn_json)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(cairn_back.graph().node_count(), ed.graph().node_count());
        assert_eq!(cairn_back.graph().edge_count(), ed.graph().edge_count());

        // Project a live CairnProjectSummary with detailed change into a traceable DAG.
        let summary = CairnProjectSummary {
            repository: "OnixResearch/kiln".to_owned(),
            project: "kiln".to_owned(),
            changes: vec![CairnChangeSummaryView {
                repository: "OnixResearch/kiln".to_owned(),
                change_id: "add-visual-editor".to_owned(),
                stage: "tasks".to_owned(),
                archived: false,
                has_proposal: true,
                has_design: true,
                has_tasks: true,
                task_done: 1,
                task_total: 2,
                depends_on: vec![],
                summary: "Add Cairn & Lattice visual editor".to_owned(),
                updated_ms: 1_700_000_000_000,
            }],
            detail: Some(CairnChangeDetailView {
                repository: "OnixResearch/kiln".to_owned(),
                change_id: "add-visual-editor".to_owned(),
                stage: "tasks".to_owned(),
                archived: false,
                proposal: "# Proposal\nBuild visual graph editor.".to_owned(),
                design: "# Design\nUse pure rat-nodegraph.".to_owned(),
                tasks: "- [x] Vendor crate\n- [ ] Build UI".to_owned(),
                proposal_blake3: None,
                design_blake3: None,
                tasks_blake3: None,
                task_items: vec![
                    CairnTaskItemView {
                        index: 0,
                        done: true,
                        text: "Vendor pure rat-nodegraph".to_owned(),
                    },
                    CairnTaskItemView {
                        index: 1,
                        done: false,
                        text: "Build iced canvas view".to_owned(),
                    },
                ],
                depends_on: vec![],
                specs: vec!["editor.dag".to_owned(), "editor.export".to_owned()],
            }),
        };
        let projected = GraphEditorState::load_from_cairn_project(&summary);
        assert_eq!(projected.domain, EditorDomain::Cairn);
        assert!(projected.graph().node_count() >= 6);
        assert!(
            projected.validate().is_empty(),
            "live projected Cairn DAG should be fully traceable: {:?}",
            projected.validate()
        );

        // Negative traceability tests: orphan Task (no upstream SpecReq) and SpecReq (no downstream VerifyGate).
        let mut broken = GraphEditorState::empty(EditorDomain::Cairn, "broken-cairn");
        let spec = broken.add_node(
            EditorNodeKind::Cairn(CairnNodeKind::SpecReq),
            "r[unverified.req]",
            "Requirement without verification gate.",
        );
        let orphan_task = broken.add_node(
            EditorNodeKind::Cairn(CairnNodeKind::Task),
            "Orphan Task",
            "Task not linked to any SpecReq.",
        );
        let diags = broken.validate();
        assert!(
            diags
                .iter()
                .any(|d| d.code == "cairn.unverified_spec" && d.node_id == Some(spec))
        );
        assert!(
            diags
                .iter()
                .any(|d| d.code == "cairn.orphan_task" && d.node_id == Some(orphan_task))
        );
    }

    #[test]
    fn undo_redo_bounded_stack_and_editing_operations() {
        let mut ed = GraphEditorState::new_cairn_template();
        let initial_nodes = ed.graph().node_count();
        assert!(!ed.can_undo());
        assert!(!ed.can_redo());

        let added = ed.add_node(
            EditorNodeKind::Cairn(CairnNodeKind::Task),
            "Extra Task",
            "Do extra verification",
        );
        assert_eq!(ed.graph().node_count(), initial_nodes + 1);
        assert!(ed.can_undo());

        assert!(
            ed.update_node_properties(added, "Renamed Task", "Updated detail")
                .is_ok()
        );
        assert_eq!(
            ed.graph().node(added).map(|n| n.label.as_str()),
            Some("Renamed Task")
        );

        assert!(ed.move_node(added, 420, 260).is_ok());
        assert_eq!(ed.graph().node(added).map(|n| (n.x, n.y)), Some((420, 260)));

        // Undo move -> undo rename -> undo add.
        assert!(ed.undo());
        assert_ne!(ed.graph().node(added).map(|n| (n.x, n.y)), Some((420, 260)));
        assert!(ed.undo());
        assert_eq!(
            ed.graph().node(added).map(|n| n.label.as_str()),
            Some("Extra Task")
        );
        assert!(ed.undo());
        assert_eq!(ed.graph().node_count(), initial_nodes);
        assert!(!ed.can_undo());

        // Redo restores all three cleanly.
        assert!(ed.redo());
        assert!(ed.redo());
        assert!(ed.redo());
        assert_eq!(ed.graph().node(added).map(|n| (n.x, n.y)), Some((420, 260)));
        assert!(!ed.can_redo());

        // Bounded undo stack never exceeds MAX_UNDO_DEPTH.
        for i in 0..(MAX_UNDO_DEPTH + 10) {
            let _ = ed.move_node(added, i as i32 * 10, 100);
        }
        assert_eq!(ed.undo_depth(), MAX_UNDO_DEPTH);
    }

    #[test]
    fn semantic_wiring_session_and_delete_selected_and_disconnect() {
        let mut ed = GraphEditorState::empty(EditorDomain::Cairn, "wire-session");
        let prop = ed.add_node(
            EditorNodeKind::Cairn(CairnNodeKind::Proposal),
            "Proposal",
            "Why",
        );
        let design = ed.add_node(
            EditorNodeKind::Cairn(CairnNodeKind::Design),
            "Design",
            "How",
        );
        let src = ed
            .graph()
            .node(prop)
            .and_then(|n| n.output_ports.first())
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        let tgt = ed
            .graph()
            .node(design)
            .and_then(|n| n.input_ports.first())
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());

        // Starting wiring on an input port is rejected by rat-nodegraph::interaction.
        assert!(ed.start_wiring(tgt).is_err());
        assert!(ed.wiring_source().is_none());

        // Starting wiring on an output port opens a wiring session and commits cleanly.
        assert!(ed.start_wiring(src).is_ok());
        assert_eq!(ed.wiring_source(), Some(src));
        let edge_id = ed
            .commit_wiring(tgt)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(ed.wiring_source().is_none());
        assert_eq!(ed.graph().edge_count(), 1);

        // Disconnect edge cleanly.
        assert!(ed.disconnect_edge(edge_id).is_ok());
        assert_eq!(ed.graph().edge_count(), 0);

        // Delete selected node.
        ed.select_node(design, false);
        assert!(ed.delete_selected());
        assert_eq!(ed.graph().node_count(), 1);
    }

    #[test]
    fn toggle_layout_direction_undo_restores_previous_direction_and_domain_export_formats() {
        let mut ed = GraphEditorState::new(EditorDomain::Lattice);
        assert_eq!(ed.layout_direction, LayoutDirection::LeftToRight);
        ed.toggle_layout_direction();
        assert_eq!(ed.layout_direction, LayoutDirection::TopToBottom);
        assert!(ed.undo());
        assert_eq!(ed.layout_direction, LayoutDirection::LeftToRight);
        assert!(ed.redo());
        assert_eq!(ed.layout_direction, LayoutDirection::TopToBottom);

        assert_eq!(
            ExportFormat::for_domain(EditorDomain::Lattice),
            [ExportFormat::Json, ExportFormat::Nickel]
        );
        assert_eq!(
            ExportFormat::for_domain(EditorDomain::Cairn),
            [ExportFormat::Json, ExportFormat::Markdown]
        );
        assert_eq!(
            ExportFormat::Markdown.normalize_for_domain(EditorDomain::Lattice),
            ExportFormat::Nickel
        );
        assert_eq!(
            ExportFormat::Nickel.normalize_for_domain(EditorDomain::Cairn),
            ExportFormat::Markdown
        );
    }

    #[test]
    fn domain_switch_cancels_wiring_and_undo_restores_export_format() {
        let mut ed = GraphEditorState::new(EditorDomain::Lattice);
        ed.export_format = ExportFormat::Nickel;
        let first_out = ed
            .graph()
            .nodes()
            .find_map(|n| n.output_ports.first().map(|p| p.id))
            .unwrap_or_else(|| unreachable!());
        assert!(ed.start_wiring(first_out).is_ok());
        assert_eq!(ed.wiring_source(), Some(first_out));

        // Switching to Cairn MUST cancel any active wiring session (never leak PortId across domains!).
        ed.switch_domain(EditorDomain::Cairn);
        assert_eq!(ed.domain, EditorDomain::Cairn);
        assert_eq!(ed.export_format, ExportFormat::Markdown);
        assert!(ed.wiring_source().is_none());

        // Undo restores Lattice + Nickel export format cleanly.
        assert!(ed.undo());
        assert_eq!(ed.domain, EditorDomain::Lattice);
        assert_eq!(ed.export_format, ExportFormat::Nickel);
        assert!(ed.wiring_source().is_none());

        // Redo restores Cairn + Markdown.
        assert!(ed.redo());
        assert_eq!(ed.domain, EditorDomain::Cairn);
        assert_eq!(ed.export_format, ExportFormat::Markdown);
    }

    #[test]
    fn cairn_project_loader_handles_zero_one_multi_dep_cyclic_duplicate_and_large_repos() {
        let make_change = |id: &str, deps: Vec<&str>, archived: bool| CairnChangeSummaryView {
            repository: "OnixResearch/kiln".to_owned(),
            change_id: id.to_owned(),
            stage: "tasks".to_owned(),
            archived,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 1,
            task_total: 2,
            depends_on: deps.into_iter().map(str::to_owned).collect(),
            summary: format!("Summary for {id}"),
            updated_ms: 1_700_000_000_000,
        };

        // 1. 0-change project.
        let empty_summary = CairnProjectSummary {
            repository: "OnixResearch/empty".to_owned(),
            project: "empty".to_owned(),
            changes: vec![],
            detail: None,
        };
        let mut empty_ed = GraphEditorState::load_from_cairn_project(&empty_summary);
        assert_eq!(empty_ed.graph().node_count(), 1);
        empty_ed.fit_to_viewport(820.0, 520.0);
        assert!(empty_ed.zoom.is_finite() && empty_ed.pan_x.is_finite());

        // 2. 1-change project.
        let one_summary = CairnProjectSummary {
            repository: "OnixResearch/one".to_owned(),
            project: "one".to_owned(),
            changes: vec![make_change("single-change", vec![], false)],
            detail: None,
        };
        let one_ed = GraphEditorState::load_from_cairn_project(&one_summary);
        assert!(one_ed.graph().node_count() >= 4);
        assert!(one_ed.validate().is_empty());

        // 3. Multi-dependency + cyclic depends_on + colliding slugifiable IDs ("foo_bar" vs "foo-bar").
        let cyclic_summary = CairnProjectSummary {
            repository: "OnixResearch/kiln".to_owned(),
            project: "kiln".to_owned(),
            changes: vec![
                make_change("foo_bar", vec!["foo-bar", "foo_bar"], false),
                make_change("foo-bar", vec!["foo_bar"], false),
                make_change("downstream", vec!["foo_bar", "foo_bar"], false),
            ],
            detail: None,
        };
        let cyclic_ed = GraphEditorState::load_from_cairn_project(&cyclic_summary);
        let diags = cyclic_ed.validate();
        assert!(
            !diags
                .iter()
                .any(|d| d.code == "graph.cycle" || d.code == "node.duplicate_id"),
            "cyclic/colliding Cairn project must stay acyclic and slug-unique: {diags:?}"
        );
        assert!(
            cyclic_ed
                .last_status
                .as_deref()
                .is_some_and(|s| s.contains("cyclic"))
        );

        // 4. Large repo (> MAX_PROJECTED_CAIRN_CHANGES) + archived changes stays bounded & selectable.
        let mut many = Vec::new();
        for i in 0..50 {
            many.push(make_change(&format!("active-{i:03}"), vec![], false));
            many.push(make_change(&format!("arch-{i:03}"), vec![], true));
        }
        let large_summary = CairnProjectSummary {
            repository: "OnixResearch/kiln".to_owned(),
            project: "kiln".to_owned(),
            changes: many,
            detail: None,
        };
        let mut large_ed = GraphEditorState::load_from_cairn_project(&large_summary);
        assert!(large_ed.graph().node_count() <= MAX_PROJECTED_CAIRN_CHANGES * 5);
        assert!(large_ed.selected_node().is_some());
        large_ed.fit_to_viewport(820.0, 520.0);
        assert!(large_ed.zoom >= MIN_ZOOM && large_ed.zoom <= MAX_ZOOM);
    }

    #[test]
    fn wiring_delete_source_delete_last_duplicate_edge_invalid_slug_and_focus_center() {
        let mut ed = GraphEditorState::empty(EditorDomain::Lattice, "edge-cases");

        // Add every Lattice node kind.
        let mut ids = Vec::new();
        for kind in LatticeNodeKind::ALL {
            let id = ed.add_node(
                EditorNodeKind::Lattice(kind),
                format!("Node {}", kind.label()),
                kind.default_detail(),
            );
            ids.push(id);
        }
        assert_eq!(ids.len(), 7);

        let a = ids.first().copied().unwrap_or_else(|| unreachable!());
        let b = ids.get(1).copied().unwrap_or_else(|| unreachable!());
        let a_out = ed
            .graph()
            .node(a)
            .and_then(|n| n.output_ports.first())
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());
        let b_in = ed
            .graph()
            .node(b)
            .and_then(|n| n.input_ports.first())
            .map(|p| p.id)
            .unwrap_or_else(|| unreachable!());

        // Start wiring, move node (bumping graph_generation), then commit -> MUST connect & close wiring!
        assert!(ed.start_wiring(a_out).is_ok());
        assert!(ed.move_node_live(b, 500, 320).is_ok());
        let edge = ed
            .commit_wiring(b_in)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(ed.wiring_source().is_none());
        assert_eq!(ed.graph().edge_count(), 1);

        // Duplicate edge rejection: edge count remains 1 and last_error is set.
        let _ = ed.connect_ports(a_out, b_in);
        assert_eq!(ed.graph().edge_count(), 1);
        assert!(
            ed.last_error
                .as_deref()
                .is_some_and(|e| e.contains("already exists"))
        );

        // Invalid slug character validation + empty slug validation.
        assert!(
            ed.update_node_metadata(b, "bad slug/name", "nix-local", 1_000)
                .is_ok()
        );
        assert!(
            ed.validate()
                .iter()
                .any(|d| d.code == "node.invalid_id" && d.node_id == Some(b))
        );
        assert!(
            ed.update_node_metadata(b, "   ", "nix-local", 1_000)
                .is_ok()
        );
        assert!(
            ed.validate()
                .iter()
                .any(|d| d.code == "node.empty_id" && d.node_id == Some(b))
        );

        // Nickel export escapes `%{` interpolation safely.
        assert!(
            ed.update_node_properties(b, "Build %{var}", "echo \"%{HOME}\"")
                .is_ok()
        );
        let ncl = ed.export_lattice_nickel();
        assert!(ncl.contains("\\%{var}"));
        assert!(ncl.contains("\\\"\\%{HOME}\\\""));

        // Focus-and-center diagnostic jump pans viewport so offending node sits at viewport center.
        ed.set_zoom(0.5);
        ed.pan_by(-999.0, 777.0);
        assert!(ed.focus_and_center_node(b, 800.0, 500.0));
        assert_eq!(ed.selected_node(), Some(b));
        assert!(ed.zoom >= 0.75);
        let nb = ed.graph().node(b).unwrap_or_else(|| unreachable!());
        let (sx, sy) = ed.world_to_screen(
            nb.x as f32 + NODE_CARD_WIDTH * 0.5,
            nb.y as f32 + node_card_height(nb) * 0.5,
        );
        assert!((sx - 400.0).abs() < 1.0, "expected x ~400, got {sx}");
        assert!((sy - 250.0).abs() < 1.0, "expected y ~250, got {sy}");

        // Deleting the active wiring source node clears wiring cleanly.
        assert!(ed.disconnect_edge(edge).is_ok());
        assert!(ed.start_wiring(a_out).is_ok());
        ed.select_node(a, false);
        assert!(ed.delete_selected());
        assert!(ed.wiring_source().is_none());

        // Deleting every remaining node (including the last node) never panics.
        while let Some(nid) = ed.graph().node_ids().first().copied() {
            ed.select_node(nid, false);
            assert!(ed.delete_selected());
        }
        assert_eq!(ed.graph().node_count(), 0);
        assert!(ed.selected_node().is_none());
        assert!(ed.validate().iter().any(|d| d.code == "graph.empty"));
        ed.run_auto_layout();
        ed.fit_to_viewport(800.0, 500.0);
        assert!(ed.export_lattice_json().is_ok());

        // Undoable JSON import preserves undo history.
        let imported = GraphEditorState::new_cairn_template();
        let json = imported
            .export_cairn_json()
            .unwrap_or_else(|e| unreachable!("{e}"));
        let parsed =
            GraphEditorState::import_cairn_json(&json).unwrap_or_else(|e| unreachable!("{e}"));
        ed.replace_from_imported(parsed);
        assert_eq!(ed.domain, EditorDomain::Cairn);
        assert_eq!(ed.graph().node_count(), 8);
        assert!(ed.undo());
        assert_eq!(ed.domain, EditorDomain::Lattice);
        assert_eq!(ed.graph().node_count(), 0);
    }
}
