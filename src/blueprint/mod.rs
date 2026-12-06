//! Pure Cairn & Lattice Visual Editor domain model built on `rat-nodegraph`.
//!
//! Zero I/O, zero `iced` coupling. Wraps `rat_nodegraph::model::Graph`,
//! `rat_nodegraph::layout::auto_layout` (Sugiyama layered layout), and
//! `rat_nodegraph::interaction` (generation-bound semantic interaction reducer)
//! behind a bounded undo/redo command layer with live Lattice & Cairn
//! topology/traceability diagnostics and deterministic JSON / Nickel / Markdown
//! export & import.

mod audit;
mod codec;
mod defs;
mod geom;
mod store;
#[cfg(test)]
mod suite;

pub use defs::ci::LatticeNodeKind;
pub use defs::limits::{
    DEFAULT_LATTICE_TIMEOUT_MS, EdgeId, FIT_VIEW_PADDING, LAYOUT_GRID_SIZE, LAYOUT_H_SPACING,
    LAYOUT_NODE_HEIGHT, LAYOUT_NODE_WIDTH, LAYOUT_V_SPACING, MAX_PROJECTED_CAIRN_CHANGES,
    MAX_UNDO_DEPTH, MAX_ZOOM, MIN_ZOOM, NODE_CARD_WIDTH, NODE_FOOTER_HEIGHT, NODE_HEADER_HEIGHT,
    NODE_MIN_HEIGHT, NODE_PORT_ROW_HEIGHT, ZOOM_STEP,
};
pub use defs::modes::{EditorDomain, ExportFormat};
pub use defs::pkg::{CairnNodeKind, EditorNodeKind};
pub use defs::records::{CairnProjectSummary, DiagnosticSeverity, GraphDiagnostic, NodeMeta};
pub use geom::{
    describe_incident_edges, node_card_height, port_world_position, resolve_export_file_path,
};
pub use store::{GraphEditorState, LatticePreset};
