//! Embedded 60 FPS Rio terminal widget (`iced::widget::canvas::Program`) and
//! `hc attach` PTY session manager (`portable-pty`) with seamless HTTP fallback.

mod bridge;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod checks;
mod model;
mod ui;

pub use bridge::{HcRioSession, resolve_hc_binary};
#[cfg(all(test, not(target_arch = "wasm32")))]
pub use model::HeadlessSnapshotSpec;
pub use model::{
    CANVAS_PADDING_X, CANVAS_PADDING_Y, CELL_HEIGHT, CELL_WIDTH, HcTransportKind,
    HttpSnapshotUpdate, OpenTransportSpec, RioTerminalAction, TERMINAL_FONT_SIZE,
};
pub use ui::{
    RioCanvasState, RioTerminalCanvas, encode_iced_key_to_vt, extract_selection_text,
    grid_size_for_bounds, normalize_selection, point_to_cell,
};
