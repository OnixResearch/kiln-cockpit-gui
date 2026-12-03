//! Modular view layer for `kiln-cockpit-gui`.
//!
//! Each cockpit view lives in its own focused submodule (`machines`, `claims`,
//! `work`, `mq`, `panes`, `cairn`, `editor`, `egglog`). This module hosts the
//! typography tokens, re-exported shared NASA-1975 UI primitives, the runtime
//! module-toggle drawer entry point, and the active-view router.

pub mod cairn;
pub(crate) mod chrome;
pub mod claims;
pub mod editor;
pub mod egglog;
pub(crate) mod factory;
pub(crate) mod inbox;
pub(crate) mod logs;
pub mod machines;
pub mod mq;
pub(crate) mod palette;
pub mod panes;
mod selector;
mod widgets;
pub mod work;

pub use widgets::{
    AdaptiveSplitRatio, ClippedCanvasProgram, adaptive_split, clipped_canvas, meter_block,
    metric_cell, panel_header, signal_badge, width_switch, wrap_row,
};

pub const RIO_VIEWPORT_HEIGHT: f32 = 460.0;

#[cfg(not(target_arch = "wasm32"))]
const MONO_FAMILY: iced::font::Family = iced::font::Family::Name("Berkeley Mono");
#[cfg(target_arch = "wasm32")]
const MONO_FAMILY: iced::font::Family = iced::font::Family::Name("Liberation Mono");

const SANS_FAMILY: iced::font::Family = iced::font::Family::Name("Liberation Sans");

#[cfg(not(target_arch = "wasm32"))]
const SANS_SEMI_WEIGHT: iced::font::Weight = iced::font::Weight::Semibold;
#[cfg(target_arch = "wasm32")]
const SANS_SEMI_WEIGHT: iced::font::Weight = iced::font::Weight::Bold;

/// Native bundles ship true italic Mono faces; the subsetted wasm font bundle
/// carries only Regular/Bold Liberation Mono, so italic cells render upright.
#[cfg(not(target_arch = "wasm32"))]
const MONO_ITALIC_STYLE: iced::font::Style = iced::font::Style::Italic;
#[cfg(target_arch = "wasm32")]
const MONO_ITALIC_STYLE: iced::font::Style = iced::font::Style::Normal;

pub const FONT_MONO: iced::Font = iced::Font {
    family: MONO_FAMILY,
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const FONT_MONO_BOLD: iced::Font = iced::Font {
    family: MONO_FAMILY,
    weight: iced::font::Weight::Bold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const FONT_MONO_ITALIC: iced::Font = iced::Font {
    family: MONO_FAMILY,
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: MONO_ITALIC_STYLE,
};

pub const FONT_MONO_BOLD_ITALIC: iced::Font = iced::Font {
    family: MONO_FAMILY,
    weight: iced::font::Weight::Bold,
    stretch: iced::font::Stretch::Normal,
    style: MONO_ITALIC_STYLE,
};

pub const FONT_SANS: iced::Font = iced::Font {
    family: SANS_FAMILY,
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const FONT_SANS_BOLD: iced::Font = iced::Font {
    family: SANS_FAMILY,
    weight: iced::font::Weight::Bold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const FONT_SANS_SEMI: iced::Font = iced::Font {
    family: SANS_FAMILY,
    weight: SANS_SEMI_WEIGHT,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

/// Dispatch rendering of the active cockpit view to its dedicated submodule.
pub(crate) fn render_active_view(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    match app.tab {
        crate::core::CockpitTab::Factory => app.render_factory_hud(p),
        crate::core::CockpitTab::Machines => app.view_machines(p),
        crate::core::CockpitTab::Inbox => inbox::render_board(app, p),
        crate::core::CockpitTab::Claims => app.view_claims(p),
        crate::core::CockpitTab::Work => app.view_work(p),
        crate::core::CockpitTab::MergeQueue => app.view_merge_queue(p),
        crate::core::CockpitTab::Panes => app.view_panes(p),
        crate::core::CockpitTab::Cairn => app.view_cairn(p),
        crate::core::CockpitTab::Editor => app.view_editor(p),
        crate::core::CockpitTab::Egglog => app.view_egglog(p),
    }
}

/// Render the inline cockpit module configuration drawer opened by the header `MODULES` button.
pub(crate) fn render_modules_drawer(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    selector::render_modules_drawer(app, p)
}
