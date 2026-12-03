//! Bombadil-style headless property-based UI explorer and layout invariant fuzzer
//! for `kiln-cockpit-gui`.
//!
//! Runs real `iced` 0.13 layout (`Widget::layout`) and `iced_tiny_skia` rendering
//! (`Widget::draw`) headlessly against `CockpitApp::view()` with zero network or
//! disk side effects, checking geometric, text-shaping, overlap, terminology, and
//! behavioral state-machine invariants across all 8 views and 6 viewport sizes.

mod checks;
mod engine;
mod guard;
mod matrix;
mod raster;
pub(crate) mod seed;
