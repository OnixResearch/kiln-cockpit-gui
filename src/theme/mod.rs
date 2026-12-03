//! Authoritative Kiln NASA-1975 (`identity.css`) design system for `iced 0.13`.
//!
//! Mirrors `crates/kiln-dashboard/src/render/identity.css` and
//! `crates/kiln-web-service/src/fleet.css` 1-to-1:
//! - Paper & ink surfaces (`#ececec` canvas / `#ffffff` panels in light;
//!   `#0a0a0a` / `#121212` in dark).
//! - Always-dark pitch-black navigation rail (`#000000`) and terminal/log
//!   panels (`#050505`).
//! - NASA Identity Red (`#fc3d21`, PMS 179) strictly reserved for the Kiln
//!   brand mark, `.kiln-rule` title index block, and active rail indicator.
//! - Zero border radius (`0.0`) on every surface, card, control, meter, and
//!   badge; hard offset shadow (`4px 4px 0`) reserved for overlays/confirmations.

mod chrome;
mod fields;
mod surfaces;
mod tokens;
mod triggers;

#[cfg(test)]
mod tests;

pub use chrome::{
    brand_mark, hairline_rule_style, meter_bar_style, sidebar_rule_style, status_dot, title_rule,
};
pub use fields::{editor_style, input_style, scrollable_style, sidebar_scrollable_style};
pub use kiln_ui_core::identity::SignalTone;
pub use surfaces::{
    canvas_style, confirm_banner_style, connection_pill_style, container_style,
    error_banner_style, framed_panel_style, notice_banner_style, sidebar_style,
    signal_badge_style, table_head_style, terminal_panel_style,
};
pub use tokens::{
    BRAND_RED, EDITOR_FG, EDITOR_MUTED, KilnPalette, SIDEBAR_BG, SIDEBAR_FG, SIDEBAR_MUTED,
    aligned_canvas_text, canvas_text, hex, hex_alpha, no_shadow, solid_stroke, square_border,
};
pub use triggers::{
    action_button_style, button_style, danger_button_style, ghost_button_style,
    primary_button_style, row_select_button_style, secondary_button_style,
    sidebar_control_button_style, sidebar_nav_button_style,
};
