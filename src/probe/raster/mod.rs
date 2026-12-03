//! Software RGBA rasterizer, PNG encoder, and live visual audit screenshot harness.

pub(super) mod audit;
pub(super) mod bitmap;
pub(super) mod blit;
mod cairn_audit;
mod cairn_diff;
mod compare;
pub(super) mod deck;
pub(super) mod film;
pub(super) mod reel;
pub(super) mod snap;
