//! Shared custom widgets and NASA-1975 visual primitives.

mod breakpoint;
mod chrome;
mod dual;
mod dualimpl;
mod layer;
mod ribbon;

pub use breakpoint::width_switch;
pub use chrome::{meter_block, metric_cell, panel_header, signal_badge};
pub use dual::{AdaptiveSplitRatio, adaptive_split};
pub use layer::{ClippedCanvasProgram, clipped_canvas};
pub use ribbon::wrap_row;
