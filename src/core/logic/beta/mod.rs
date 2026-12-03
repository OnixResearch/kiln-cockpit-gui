//! Pane filtering, attempt-to-pane linking, grouping, and ANSI SGR decoding.

mod brush;
mod cohort;
pub(crate) mod tablet;
mod triage;

pub use brush::{AnsiRgb, StyledSpan};
pub use cohort::build_panes_view_model;
