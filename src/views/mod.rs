//! Modular view layer for `kiln-cockpit-gui`.
//!
//! Each cockpit view lives in its own focused submodule (`machines`, `claims`,
//! `work`, `panes`, `cairn`, `editor`, `egglog`). This module hosts the shared NASA-1975
//! UI primitives, the runtime module-toggle drawer, and the active-view router.

pub mod cairn;
pub mod claims;
pub mod editor;
pub mod egglog;
pub mod machines;
pub mod merge_queue;
pub mod panes;
pub mod work;

use iced::font::{Family, Style as FontStyle, Weight};
use iced::widget::{
    Row, button, column, container, horizontal_rule, horizontal_space, progress_bar, row,
    scrollable, text,
};
use iced::{Alignment, Color, Element, Font, Length};

use crate::core::{COCKPIT_MODULES, CockpitTab};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::{CockpitApp, Message};

pub(crate) const RIO_VIEWPORT_HEIGHT: f32 = 460.0;

pub(crate) const FONT_MONO: Font = Font {
    family: Family::Name("Berkeley Mono"),
    ..Font::MONOSPACE
};
pub(crate) const FONT_MONO_BOLD: Font = Font {
    family: Family::Name("Berkeley Mono"),
    weight: Weight::Bold,
    ..Font::MONOSPACE
};
pub(crate) const FONT_MONO_ITALIC: Font = Font {
    family: Family::Name("Berkeley Mono"),
    style: FontStyle::Italic,
    ..Font::MONOSPACE
};
pub(crate) const FONT_MONO_BOLD_ITALIC: Font = Font {
    family: Family::Name("Berkeley Mono"),
    weight: Weight::Bold,
    style: FontStyle::Italic,
    ..Font::MONOSPACE
};
pub(crate) const FONT_SANS: Font = Font {
    family: Family::Name("Liberation Sans"),
    ..Font::DEFAULT
};
pub(crate) const FONT_SANS_BOLD: Font = Font {
    family: Family::Name("Liberation Sans"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};
pub(crate) const FONT_SANS_SEMI: Font = Font {
    family: Family::Name("Liberation Sans"),
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

/// Dispatch rendering of the active cockpit view to its dedicated submodule.
pub(crate) fn render_active_view(app: &CockpitApp, p: KilnPalette) -> Element<'_, Message> {
    match app.tab {
        CockpitTab::Machines => app.view_machines(p),
        CockpitTab::Claims => app.view_claims(p),
        CockpitTab::Work => app.view_work(p),
        CockpitTab::MergeQueue => app.view_merge_queue(p),
        CockpitTab::Panes => app.view_panes(p),
        CockpitTab::Cairn => app.view_cairn(p),
        CockpitTab::Editor => app.view_editor(p),
        CockpitTab::Egglog => app.view_egglog(p),
    }
}

/// Render the inline cockpit module configuration drawer opened by the header `MODULES` button.
pub(crate) fn render_modules_drawer(app: &CockpitApp, p: KilnPalette) -> Element<'_, Message> {
    let enabled_tabs = app.modules.enabled_tabs();
    let enabled_count = enabled_tabs.len();

    let header = container(
        row![
            text("COCKPIT MODULES")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(text::Wrapping::None),
            signal_badge(
                p,
                SignalTone::Info,
                format!("{enabled_count}/{} ENABLED", COCKPIT_MODULES.len()),
            ),
            horizontal_space(),
            button(
                text("RESET DEFAULTS")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([4, 10])
            .on_press(Message::ResetModulesDefault),
            button(
                text("×")
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::ghost_button_style(p))
            .padding([3, 8])
            .on_press(Message::ToggleModulesDrawer),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 14])
    .width(Length::Fill)
    .style(theme::table_head_style(p));

    let mut chips = row![].spacing(8).align_y(Alignment::Center);
    let mut rows = column![].spacing(6);
    let mut chip_count = 0usize;

    for spec in COCKPIT_MODULES {
        let enabled = app.modules.is_enabled(spec.tab);
        let is_last_enabled = enabled && enabled_count <= 1;
        let hotkey_label = enabled_tabs
            .iter()
            .position(|candidate| *candidate == spec.tab)
            .map_or_else(|| "OFF".to_owned(), |idx| format!("0{}", idx + 1));

        let display_name = if spec.default_enabled {
            spec.label.to_owned()
        } else {
            format!("{} (optional)", spec.label)
        };
        let state_text = if is_last_enabled {
            "ON · MIN 1"
        } else if enabled {
            "ON"
        } else {
            "OFF"
        };

        let chip = button(
            row![
                text(hotkey_label)
                    .font(FONT_MONO)
                    .size(10)
                    .color(if enabled {
                        p.primary
                    } else {
                        p.muted_foreground
                    })
                    .wrapping(text::Wrapping::None),
                text(display_name)
                    .font(if enabled { FONT_MONO_BOLD } else { FONT_MONO })
                    .size(11)
                    .color(if enabled {
                        p.foreground
                    } else {
                        p.muted_foreground
                    })
                    .wrapping(text::Wrapping::None),
                horizontal_space(),
                text(state_text)
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(if enabled {
                        p.success
                    } else {
                        p.muted_foreground
                    })
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .style(theme::action_button_style(p, enabled))
        .padding([7, 10])
        .width(Length::FillPortion(1))
        .on_press_maybe((!is_last_enabled).then_some(Message::ToggleModule(spec.tab)));

        chips = chips.push(chip);
        chip_count += 1;
        if chip_count.is_multiple_of(3) {
            rows = rows.push(chips);
            chips = row![].spacing(8).align_y(Alignment::Center);
        }
    }
    if !chip_count.is_multiple_of(3) {
        rows = rows.push(chips);
    }

    let hint = text(
        "Click a module to toggle visibility in the navigation rail and shortcuts. Saved to modules.json.",
    )
    .font(FONT_MONO)
    .size(10)
    .color(p.muted_foreground);

    container(column![
        header,
        horizontal_rule(1).style(theme::hairline_rule_style(p)),
        container(column![rows, hint].spacing(8)).padding([10, 14]),
    ])
    .width(Length::Fill)
    .style(theme::framed_panel_style(p))
    .into()
}

pub(crate) fn panel_header<'a, M: 'a>(
    p: KilnPalette,
    title: &'a str,
    subtitle: impl text::IntoFragment<'a>,
) -> Element<'a, M> {
    let subtitle_strip = chip_strip(
        p,
        row![
            text(subtitle)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
        ]
        .align_y(Alignment::Center),
    );
    container(
        row![
            text(title)
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(text::Wrapping::None),
            subtitle_strip,
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([8, 16])
    .width(Length::Fill)
    .style(theme::table_head_style(p))
    .into()
}

pub(crate) fn metric_cell<'a, M: 'a>(
    p: KilnPalette,
    label: &'a str,
    value: String,
    value_color: Color,
) -> Element<'a, M> {
    container(
        column![
            text(label)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
            text(value)
                .font(FONT_MONO_BOLD)
                .size(16)
                .color(value_color)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(4),
    )
    .padding([9, 12])
    .width(Length::FillPortion(1))
    .clip(true)
    .into()
}

pub(crate) fn signal_badge<'a, M: 'a>(
    p: KilnPalette,
    tone: SignalTone,
    label: String,
) -> Element<'a, M> {
    let (fg, _bg) = p.signal(tone);
    container(
        text(label)
            .font(FONT_MONO_BOLD)
            .size(10)
            .color(fg)
            .wrapping(text::Wrapping::None),
    )
    .padding([3, 7])
    .style(theme::signal_badge_style(p, tone))
    .into()
}

/// Wrap a variable-length horizontal strip of pills, chips, or toolbar buttons in a sleek
/// horizontal scrollable so items never collapse into 1-char-wide vertical columns or clip
/// past the right edge of narrow viewports.
///
/// Callers must pass a `Row` containing only shrink-width children (never `horizontal_space()`).
pub(crate) fn chip_strip<'a, M: 'a>(p: KilnPalette, row_content: Row<'a, M>) -> Element<'a, M> {
    scrollable(row_content.width(Length::Shrink))
        .id(scrollable::Id::new("cockpit-hscroll"))
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .spacing(2),
        ))
        .style(theme::chip_strip_scrollable_style(p))
        .width(Length::Fill)
        .into()
}

pub(crate) fn meter_block<'a, M: 'a>(p: KilnPalette, label: &'a str, pct: f32) -> Element<'a, M> {
    let clamped = pct.clamp(0.0, 100.0);
    let pct_color = if clamped >= 90.0 {
        p.danger
    } else if clamped >= 75.0 {
        p.warning
    } else {
        p.foreground
    };

    column![
        row![
            text(label)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            horizontal_space(),
            text(format!("{clamped:>3.0}%"))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(pct_color),
        ],
        progress_bar(0.0..=100.0, clamped)
            .style(theme::meter_bar_style(p, clamped))
            .height(Length::Fixed(10.0)),
    ]
    .spacing(4)
    .width(Length::FillPortion(1))
    .into()
}
