//! Named limits, geometry constants, and stable edge identifier alias.

/// Stable edge identifier (output port -> input port).
pub type EdgeId = rat_nodegraph::interaction::GraphEdgeId;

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

/// Upper bound on diagnostics collected in one validation pass.
pub(in crate::blueprint) const MAX_DIAGNOSTICS: usize = 4_096;
/// Upper bound on suffix attempts when disambiguating duplicate node slugs.
pub(in crate::blueprint) const MAX_SLUG_ATTEMPTS: usize = 10_000;
/// Upper bound on imported nodes accepted from a single JSON document.
pub(in crate::blueprint) const MAX_IMPORT_NODES: usize = 4_096;
/// Upper bound on adjacency entries retained per node during traversal.
pub(in crate::blueprint) const MAX_ADJACENCY_DEGREE: usize = 4_096;
/// Upper bound on DFS stack entries during graph reachability checks.
pub(in crate::blueprint) const MAX_TRAVERSAL_STACK: usize = 16_384;
/// Upper bound on tasks projected per Cairn change detail view.
pub(in crate::blueprint) const MAX_DETAIL_TASKS: usize = 8;
