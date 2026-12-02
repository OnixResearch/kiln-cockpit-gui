//! Pane filtering, attempt-to-pane linking, grouping, and test-only ANSI SGR decoding.

#[cfg(test)]
mod brush;
mod cohort;
#[cfg(test)]
pub(crate) mod tablet;
mod triage;

#[cfg(test)]
pub use brush::{AnsiRgb, StyledSpan};
pub use cohort::build_panes_view_model;
