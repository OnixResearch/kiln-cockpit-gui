//! Authoritative Kiln Carbon-Obsidian Swiss-Industrial design system for `iced 0.13`.
//!
//! - Carbon-Obsidian dark default (`#0B0E14` canvas, `#121722` elevated panels,
//!   `#171E2C` recessed strips, `#232D40` subtle hairlines) and refined Alabaster
//!   light mode (`#F6F8FB` canvas, `#FFFFFF` cards, `#D4DCE8` slate hairlines).
//! - Always-dark Carbon-Obsidian navigation rail (`#080B10`) and terminal/log
//!   panels (`#090C12`).
//! - Kiln Brand Orange (`#F97316`) reserved for the brand mark, title accent
//!   pill, and active rail indicator.
//! - Subtle rounded corners (`6px` panels/inputs, `4px` buttons/badges) with
//!   tactile hover and focus highlights.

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
    BRAND_ORANGE, BRAND_RED, CONTROL_RADIUS, EDITOR_FG, EDITOR_MUTED, INPUT_RADIUS, KilnPalette,
    PANEL_RADIUS, SIDEBAR_BG, SIDEBAR_FG, SIDEBAR_MUTED, aligned_canvas_text, canvas_text, hex,
    hex_alpha, no_shadow, rounded_border, solid_stroke, square_border,
};
pub use triggers::{
    action_button_style, button_style, danger_button_style, ghost_button_style,
    primary_button_style, row_select_button_style, secondary_button_style,
    sidebar_control_button_style, sidebar_nav_button_style,
};
