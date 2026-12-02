//! Core layout, rendering, and invariant engine for headless UI verification.

pub(super) mod geom;
pub(super) mod ink;
pub(super) mod model;
pub(super) mod surface;
pub(super) mod traverse;
pub(super) mod verify;

pub(super) const VIEWPORTS: [(f32, f32); 6] = [
    (800.0, 600.0),
    (900.0, 700.0),
    (1100.0, 750.0),
    (1280.0, 800.0),
    (1440.0, 900.0),
    (1920.0, 1080.0),
];

pub(super) const HSCROLL_ID_STR: &str = "cockpit-hscroll";
pub(super) const EDGE_TOLERANCE_PX: f32 = 1.0;
pub(super) const TEXT_EDGE_TOLERANCE_PX: f32 = 1.5;
pub(super) const TEXT_CLIP_TOLERANCE_PX: f32 = 3.0;
pub(super) const OVERLAP_TOLERANCE_PX: f32 = 1.0;
pub(super) const MIN_BUTTON_WIDTH_PX: f32 = 16.0;
pub(super) const MIN_BUTTON_HEIGHT_PX: f32 = 14.0;
pub(super) const MIN_INPUT_WIDTH_PX: f32 = 32.0;
pub(super) const MIN_INPUT_HEIGHT_PX: f32 = 16.0;
pub(super) const SQUISH_MAX_WIDTH_PX: f32 = 28.0;
pub(super) const SQUISH_MIN_HEIGHT_PX: f32 = 55.0;
pub(super) const RULE_THICKNESS_CUTOFF_PX: f32 = 4.0;
pub(super) const MAX_INTERACTIVES_PER_VIEW: usize = 600;
pub(super) const MAX_SCROLLABLES_PER_VIEW: usize = 80;
pub(super) const MAX_WIDGET_WALK_DEPTH: usize = 128;
pub(super) const MAX_WIDGET_WALK_NODES: usize = 32_768;

/// Unicode glyphs known to render as hatched tofu boxes in Berkeley Mono or cause
/// inconsistent fallback rendering in monospaced NASA-1975 cockpit badges/buttons.
pub(super) const FORBIDDEN_MONO_GLYPHS: [char; 10] = [
    '\u{FFFD}', // replacement character
    '▾',        // U+25BE
    '▴',        // U+25B4
    '✓',        // U+2713
    '●',        // U+25CF
    '○',        // U+25CB
    '↑',        // U+2191
    '↓',        // U+2193
    '→',        // U+2192
    '−',        // U+2212
];

pub(super) fn dispatch(app: &mut crate::shell::CockpitApp, msg: crate::shell::Message) {
    drop(app.update(msg));
}
