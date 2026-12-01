//! Renderer-neutral node graph engine vendored from `brittonr/rats`.
//!
//! Provides a directed graph data model with typed ports, cycle validation,
//! Sugiyama-style layered auto-layout, and a pure generation-bound semantic
//! interaction reducer — with zero terminal or UI renderer dependencies.
//!
//! # Modules
//!
//! - [`model`] — Pure graph data and authoritative topology validation.
//! - [`layout`] — `auto_layout()` layered positioning with snap-to-grid.
//! - [`interaction`] — Pure generation-bound semantic interaction reducer.

#![forbid(unsafe_code)]

pub mod interaction;
pub mod layout;
pub mod model;
