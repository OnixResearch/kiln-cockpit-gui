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

use iced::border::{self, Radius};
use iced::widget::{button, container, progress_bar, rule, scrollable, text_editor, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Theme, Vector};
use kiln_ui_core::identity::{self, DARK_PALETTE, KilnIdentityPalette, KilnRgb, LIGHT_PALETTE};

pub use kiln_ui_core::identity::SignalTone;

/// Convert a [`KilnRgb`] from `kiln-ui-core` into an `iced::Color`.
#[must_use]
pub const fn from_kiln_rgb(rgb: KilnRgb) -> Color {
    Color {
        r: rgb.r as f32 / 255.0,
        g: rgb.g as f32 / 255.0,
        b: rgb.b as f32 / 255.0,
        a: 1.0,
    }
}

/// Convert a 24-bit RGB hex literal (`0xRRGGBB`) into an `iced::Color`.
#[must_use]
pub const fn hex(rgb: u32) -> Color {
    from_kiln_rgb(KilnRgb::from_hex(rgb))
}

/// Convert a 24-bit RGB hex literal with explicit alpha (`0.0..=1.0`).
#[must_use]
pub const fn hex_alpha(rgb: u32, a: f32) -> Color {
    let mut c = hex(rgb);
    c.a = a;
    c
}

/// NASA Red (PMS 179) — strictly reserved for brand mark, title rule, and active rail mark.
pub const BRAND_RED: Color = hex(identity::BRAND_RED);
/// Brand mark kiln door (idle).
pub const BRAND_DOOR_IDLE: Color = hex(identity::BRAND_DOOR_IDLE);
/// Brand mark kiln door (live firing work).
pub const BRAND_DOOR_LIVE: Color = hex(identity::BRAND_DOOR_LIVE);

/// Always-dark navigation rail tokens (`--sidebar`).
pub const SIDEBAR_BG: Color = hex(identity::SIDEBAR_BG);
pub const SIDEBAR_SURFACE: Color = hex(0x141414);
pub const SIDEBAR_HOVER: Color = hex(0x1D1D1D);
pub const SIDEBAR_BORDER: Color = hex(0x262626);
pub const SIDEBAR_FG: Color = from_kiln_rgb(DARK_PALETTE.foreground);
pub const SIDEBAR_MUTED: Color = hex(0x9A9A9A);

/// Always-dark log/terminal/code editor tokens (`--editor-*`).
pub const EDITOR_BG: Color = hex(identity::EDITOR_BG);
pub const EDITOR_FG: Color = hex(identity::EDITOR_FG);
pub const EDITOR_MUTED: Color = hex(identity::EDITOR_MUTED_FG);
pub const EDITOR_BORDER: Color = from_kiln_rgb(DARK_PALETTE.border);

/// Complete semantic palette sourced from `kiln_ui_core::identity`.
#[derive(Clone, Copy, Debug)]
pub struct KilnPalette {
    pub dark: bool,
    identity: &'static KilnIdentityPalette,
    pub background: Color,
    pub foreground: Color,
    pub muted: Color,
    pub muted_foreground: Color,
    pub secondary: Color,
    pub accent: Color,
    pub list_hover: Color,
    pub border: Color,
    pub border_emphasis: Color,
    pub frame: Color,
    pub primary: Color,
    pub primary_hover: Color,
    pub primary_foreground: Color,
    pub success: Color,
    pub danger: Color,
    pub danger_bg: Color,
    pub info: Color,
    pub info_bg: Color,
    pub warning: Color,
    pub warning_bg: Color,
    pub shadow_color: Color,
}

impl KilnPalette {
    #[must_use]
    const fn from_identity(
        dark: bool,
        pal: &'static KilnIdentityPalette,
        shadow_alpha: f32,
    ) -> Self {
        Self {
            dark,
            identity: pal,
            background: from_kiln_rgb(pal.background),
            foreground: from_kiln_rgb(pal.foreground),
            muted: from_kiln_rgb(pal.muted),
            muted_foreground: from_kiln_rgb(pal.muted_foreground),
            secondary: from_kiln_rgb(pal.secondary),
            accent: from_kiln_rgb(pal.accent),
            list_hover: from_kiln_rgb(pal.list_hover),
            border: from_kiln_rgb(pal.border),
            border_emphasis: from_kiln_rgb(pal.border_emphasis),
            frame: from_kiln_rgb(pal.frame),
            primary: from_kiln_rgb(pal.primary),
            primary_hover: from_kiln_rgb(pal.primary_hover),
            primary_foreground: from_kiln_rgb(pal.primary_foreground),
            success: from_kiln_rgb(pal.success),
            danger: from_kiln_rgb(pal.danger),
            danger_bg: from_kiln_rgb(pal.danger_background),
            info: from_kiln_rgb(pal.info),
            info_bg: from_kiln_rgb(pal.info_background),
            warning: from_kiln_rgb(pal.warning),
            warning_bg: from_kiln_rgb(pal.warning_background),
            shadow_color: hex_alpha(0x000000, shadow_alpha),
        }
    }

    /// Light mode: crisp ink on white paper panels over `#ececec` canvas.
    #[must_use]
    pub const fn light() -> Self {
        Self::from_identity(false, &LIGHT_PALETTE, 0.16)
    }

    /// Dark mode: exact `identity.css` dark inversion (`#0a0a0a` canvas / `#121212` panels).
    #[must_use]
    pub const fn dark() -> Self {
        Self::from_identity(true, &DARK_PALETTE, 0.72)
    }

    #[must_use]
    pub const fn for_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }

    #[must_use]
    pub const fn signal(self, tone: SignalTone) -> (Color, Color) {
        let (fg, bg) = self.identity.signal_pair(tone);
        (from_kiln_rgb(fg), from_kiln_rgb(bg))
    }

    /// Build the root `iced::Theme` so default text/background inherit exact tokens.
    #[must_use]
    pub fn iced_theme(self) -> Theme {
        Theme::custom(
            if self.dark {
                "Kiln Dark".to_owned()
            } else {
                "Kiln Paper".to_owned()
            },
            iced::theme::Palette {
                background: self.background,
                text: self.foreground,
                primary: self.primary,
                success: self.success,
                danger: self.danger,
            },
        )
    }
}

/// Square zero-radius border helper (`identity.css`: every radius tier is 0).
#[must_use]
pub fn square_border(color: Color, width: f32) -> Border {
    Border {
        color,
        width,
        radius: Radius::from(0.0),
    }
}

/// Draw Kiln's iconic `.brand-mark` (`32×32` NASA Red square with centered arched door).
/// Door is `#0b0b0b` ink when idle and `#ffc23d` amber when live work is running.
pub fn brand_mark<'a, M: 'a>(firing: bool, size: f32) -> Element<'a, M> {
    let door_w = (size * 0.375).round();
    let door_h = (size * 0.625).round();
    let arch_r = (door_w * 0.5).round();
    let door_color = if firing {
        BRAND_DOOR_LIVE
    } else {
        BRAND_DOOR_IDLE
    };

    let door = container(iced::widget::Space::new(
        Length::Fixed(door_w),
        Length::Fixed(door_h),
    ))
    .style(move |_theme: &Theme| container::Style {
        background: Some(Background::Color(door_color)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: border::Radius {
                top_left: arch_r,
                top_right: arch_r,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
        },
        ..Default::default()
    });

    container(door)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Bottom)
        .style(|_theme: &Theme| container::Style {
            background: Some(Background::Color(BRAND_RED)),
            border: square_border(Color::TRANSPARENT, 0.0),
            ..Default::default()
        })
        .into()
}

/// Draw Kiln's `.kiln-rule`: heavy 2px ink rule anchored left by a 40×6px NASA Red block.
pub fn title_rule<'a, M: 'a>(p: KilnPalette) -> Element<'a, M> {
    let red_block = container(iced::widget::Space::new(
        Length::Fixed(40.0),
        Length::Fixed(6.0),
    ))
    .style(|_theme: &Theme| container::Style {
        background: Some(Background::Color(BRAND_RED)),
        ..Default::default()
    });

    let ink_bar = container(iced::widget::Space::new(Length::Fill, Length::Fixed(2.0))).style(
        move |_theme: &Theme| container::Style {
            background: Some(Background::Color(p.foreground)),
            ..Default::default()
        },
    );

    iced::widget::row![
        red_block,
        iced::widget::column![iced::widget::Space::with_height(4.0), ink_bar].width(Length::Fill),
    ]
    .align_y(Alignment::End)
    .width(Length::Fill)
    .into()
}

/// Small circular signal indicator dot (used inside `.fleet-connection` live badge).
pub fn status_dot<'a, M: 'a>(color: Color, size: f32) -> Element<'a, M> {
    container(iced::widget::Space::new(
        Length::Fixed(size),
        Length::Fixed(size),
    ))
    .style(move |_theme: &Theme| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(size * 0.5),
        },
        ..Default::default()
    })
    .into()
}

// ---------- Container styles ----------

pub fn canvas_style(p: KilnPalette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(p.background)),
        text_color: Some(p.foreground),
        ..Default::default()
    }
}

pub fn sidebar_style() -> impl Fn(&Theme) -> container::Style {
    |_theme| container::Style {
        background: Some(Background::Color(SIDEBAR_BG)),
        text_color: Some(SIDEBAR_FG),
        border: Border {
            color: SIDEBAR_BORDER,
            width: 0.0,
            radius: Radius::from(0.0),
        },
        ..Default::default()
    }
}

pub fn framed_panel_style(p: KilnPalette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(p.secondary)),
        text_color: Some(p.foreground),
        border: square_border(p.frame, 1.0),
        ..Default::default()
    }
}

pub fn table_head_style(p: KilnPalette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(p.muted)),
        text_color: Some(p.muted_foreground),
        border: square_border(Color::TRANSPARENT, 0.0),
        ..Default::default()
    }
}

pub fn signal_badge_style(p: KilnPalette, tone: SignalTone) -> impl Fn(&Theme) -> container::Style {
    let (fg, bg) = p.signal(tone);
    move |_theme| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(fg),
        border: square_border(fg, 1.0),
        ..Default::default()
    }
}

pub fn connection_pill_style(p: KilnPalette, live: bool) -> impl Fn(&Theme) -> container::Style {
    let fg = if live { p.success } else { p.danger };
    move |_theme| container::Style {
        background: Some(Background::Color(p.secondary)),
        text_color: Some(fg),
        border: square_border(p.border_emphasis, 1.0),
        ..Default::default()
    }
}

pub fn confirm_banner_style(p: KilnPalette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(p.warning_bg)),
        text_color: Some(p.warning),
        border: square_border(p.warning, 1.0),
        shadow: Shadow {
            color: p.shadow_color,
            offset: Vector::new(4.0, 4.0),
            blur_radius: 0.0,
        },
    }
}

pub fn error_banner_style(p: KilnPalette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(p.danger_bg)),
        text_color: Some(p.danger),
        border: square_border(p.danger, 1.0),
        ..Default::default()
    }
}

pub fn notice_banner_style(p: KilnPalette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(p.info_bg)),
        text_color: Some(p.info),
        border: square_border(p.info, 1.0),
        ..Default::default()
    }
}

pub fn terminal_panel_style() -> impl Fn(&Theme) -> container::Style {
    |_theme| container::Style {
        background: Some(Background::Color(EDITOR_BG)),
        text_color: Some(EDITOR_FG),
        border: square_border(EDITOR_BORDER, 1.0),
        ..Default::default()
    }
}

// ---------- Rule styles ----------

pub fn hairline_rule_style(p: KilnPalette) -> impl Fn(&Theme) -> rule::Style {
    move |_theme| rule::Style {
        color: p.border,
        width: 1,
        radius: Radius::from(0.0),
        fill_mode: rule::FillMode::Full,
    }
}

pub fn sidebar_rule_style() -> impl Fn(&Theme) -> rule::Style {
    |_theme| rule::Style {
        color: SIDEBAR_BORDER,
        width: 1,
        radius: Radius::from(0.0),
        fill_mode: rule::FillMode::Full,
    }
}

// ---------- Button styles ----------

/// Solid ink primary action (`--primary` / `--primary-foreground`, square 0 radius).
pub fn primary_button_style(p: KilnPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| match status {
        button::Status::Disabled => button::Style {
            background: Some(Background::Color(p.muted)),
            text_color: p.muted_foreground,
            border: square_border(p.border, 1.0),
            ..Default::default()
        },
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(p.primary_hover)),
            text_color: p.primary_foreground,
            border: square_border(p.primary, 1.0),
            ..Default::default()
        },
        button::Status::Active => button::Style {
            background: Some(Background::Color(p.primary)),
            text_color: p.primary_foreground,
            border: square_border(p.primary, 1.0),
            ..Default::default()
        },
    }
}

/// Unified primary/secondary button selector (avoids distinct opaque `impl Fn` types).
pub fn action_button_style(
    p: KilnPalette,
    primary: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        if matches!(status, button::Status::Disabled) {
            return button::Style {
                background: Some(Background::Color(p.muted)),
                text_color: p.muted_foreground,
                border: square_border(p.border, 1.0),
                ..Default::default()
            };
        }
        if primary {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => p.primary_hover,
                _ => p.primary,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: p.primary_foreground,
                border: square_border(p.primary, 1.0),
                ..Default::default()
            }
        } else {
            let bg = match status {
                button::Status::Hovered => p.muted,
                button::Status::Pressed => p.accent,
                _ => p.secondary,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: p.foreground,
                border: square_border(p.frame, 1.0),
                ..Default::default()
            }
        }
    }
}

/// Paper secondary action (`--secondary` with 1px `--frame` border).
pub fn secondary_button_style(p: KilnPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| match status {
        button::Status::Disabled => button::Style {
            background: Some(Background::Color(p.muted)),
            text_color: p.muted_foreground,
            border: square_border(p.border, 1.0),
            ..Default::default()
        },
        button::Status::Hovered => button::Style {
            background: Some(Background::Color(p.muted)),
            text_color: p.foreground,
            border: square_border(p.frame, 1.0),
            ..Default::default()
        },
        button::Status::Pressed => button::Style {
            background: Some(Background::Color(p.accent)),
            text_color: p.foreground,
            border: square_border(p.frame, 1.0),
            ..Default::default()
        },
        button::Status::Active => button::Style {
            background: Some(Background::Color(p.secondary)),
            text_color: p.foreground,
            border: square_border(p.frame, 1.0),
            ..Default::default()
        },
    }
}

/// Signal-crimson destructive action (`--danger` on `--danger-background`).
pub fn danger_button_style(p: KilnPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| match status {
        button::Status::Disabled => button::Style {
            background: Some(Background::Color(p.muted)),
            text_color: p.muted_foreground,
            border: square_border(p.border, 1.0),
            ..Default::default()
        },
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(p.danger)),
            text_color: p.primary_foreground,
            border: square_border(p.danger, 1.0),
            ..Default::default()
        },
        button::Status::Active => button::Style {
            background: Some(Background::Color(p.danger_bg)),
            text_color: p.danger,
            border: square_border(p.danger, 1.0),
            ..Default::default()
        },
    }
}

/// Subtle ghost button (samples / secondary toggles).
pub fn ghost_button_style(p: KilnPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| match status {
        button::Status::Disabled => button::Style {
            background: None,
            text_color: p.border_emphasis,
            border: square_border(p.border, 1.0),
            ..Default::default()
        },
        button::Status::Hovered => button::Style {
            background: Some(Background::Color(p.list_hover)),
            text_color: p.foreground,
            border: square_border(p.border, 1.0),
            ..Default::default()
        },
        button::Status::Pressed => button::Style {
            background: Some(Background::Color(p.accent)),
            text_color: p.foreground,
            border: square_border(p.border, 1.0),
            ..Default::default()
        },
        button::Status::Active => button::Style {
            background: None,
            text_color: p.muted_foreground,
            border: square_border(p.border, 1.0),
            ..Default::default()
        },
    }
}

/// Flat square table-row selector (`selected` highlights `--accent` with 1px `--frame` border).
pub fn row_select_button_style(
    p: KilnPalette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (bg, border_color) = if selected {
            (Some(Background::Color(p.accent)), p.frame)
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    (Some(Background::Color(p.list_hover)), p.border)
                }
                _ => (None, Color::TRANSPARENT),
            }
        };
        button::Style {
            background: bg,
            text_color: p.foreground,
            border: square_border(border_color, if selected { 1.0 } else { 0.0 }),
            ..Default::default()
        }
    }
}

/// Pitch-black sidebar navigation item (`active` highlights `#141414` + `#f0f0f0`).
pub fn sidebar_nav_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(SIDEBAR_SURFACE))
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(SIDEBAR_HOVER))
                }
                _ => None,
            }
        };
        button::Style {
            background: bg,
            text_color: if active { SIDEBAR_FG } else { SIDEBAR_MUTED },
            border: square_border(Color::TRANSPARENT, 0.0),
            ..Default::default()
        }
    }
}

/// Pitch-black sidebar utility control (endpoint toggle, sync, paper/ink switch).
pub fn sidebar_control_button_style() -> impl Fn(&Theme, button::Status) -> button::Style {
    |_theme, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => SIDEBAR_HOVER,
            _ => SIDEBAR_SURFACE,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: SIDEBAR_FG,
            border: square_border(SIDEBAR_BORDER, 1.0),
            ..Default::default()
        }
    }
}

// ---------- Progress bar / telemetry meter ----------

/// Flat square `.fleet-mix-bar` style: `--foreground` ink normally, `--warning` >= 75%, `--danger` >= 90%.
pub fn meter_bar_style(p: KilnPalette, pct: f32) -> impl Fn(&Theme) -> progress_bar::Style {
    let fill = if pct >= 90.0 {
        p.danger
    } else if pct >= 75.0 {
        p.warning
    } else {
        p.foreground
    };
    move |_theme| progress_bar::Style {
        background: Background::Color(p.muted),
        bar: Background::Color(fill),
        border: square_border(p.border_emphasis, 1.0),
    }
}

// ---------- Inputs & Editor ----------

pub fn input_style(p: KilnPalette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let border_color = match status {
            text_input::Status::Focused => p.foreground,
            text_input::Status::Hovered => p.frame,
            _ => p.border_emphasis,
        };
        text_input::Style {
            background: Background::Color(p.secondary),
            border: square_border(border_color, 1.0),
            icon: p.muted_foreground,
            placeholder: p.muted_foreground,
            value: p.foreground,
            selection: hex_alpha(p.identity.code_selection.to_hex(), 0.55),
        }
    }
}

pub fn editor_style() -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    |_theme, status| {
        let border_color = match status {
            text_editor::Status::Focused => SIDEBAR_FG,
            _ => EDITOR_BORDER,
        };
        text_editor::Style {
            background: Background::Color(EDITOR_BG),
            border: square_border(border_color, 1.0),
            icon: EDITOR_MUTED,
            placeholder: EDITOR_MUTED,
            value: EDITOR_FG,
            selection: from_kiln_rgb(DARK_PALETTE.code_selection),
        }
    }
}

// ---------- Scrollables ----------

/// NASA-1975 0px square scrollable style for main viewports.
pub fn scrollable_style(
    p: KilnPalette,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_theme, status| {
        let (v_active, h_active) = match status {
            scrollable::Status::Active => (false, false),
            scrollable::Status::Hovered {
                is_horizontal_scrollbar_hovered,
                is_vertical_scrollbar_hovered,
            } => (
                is_vertical_scrollbar_hovered,
                is_horizontal_scrollbar_hovered,
            ),
            scrollable::Status::Dragged {
                is_horizontal_scrollbar_dragged,
                is_vertical_scrollbar_dragged,
            } => (
                is_vertical_scrollbar_dragged,
                is_horizontal_scrollbar_dragged,
            ),
        };
        let make_rail = |engaged: bool| scrollable::Rail {
            background: Some(Background::Color(p.muted)),
            border: square_border(Color::TRANSPARENT, 0.0),
            scroller: scrollable::Scroller {
                color: if engaged {
                    p.foreground
                } else {
                    p.border_emphasis
                },
                border: square_border(Color::TRANSPARENT, 0.0),
            },
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: make_rail(v_active),
            horizontal_rail: make_rail(h_active),
            gap: None,
        }
    }
}

/// Dark-surface 0px square scrollable style for pitch-black sidebar & terminal panels
/// so Paper mode never renders a bright white scrollbar rail inside dark chrome.
pub fn sidebar_scrollable_style() -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    |_theme, status| {
        let (v_active, h_active) = match status {
            scrollable::Status::Active => (false, false),
            scrollable::Status::Hovered {
                is_horizontal_scrollbar_hovered,
                is_vertical_scrollbar_hovered,
            } => (
                is_vertical_scrollbar_hovered,
                is_horizontal_scrollbar_hovered,
            ),
            scrollable::Status::Dragged {
                is_horizontal_scrollbar_dragged,
                is_vertical_scrollbar_dragged,
            } => (
                is_vertical_scrollbar_dragged,
                is_horizontal_scrollbar_dragged,
            ),
        };
        let make_rail = |engaged: bool| scrollable::Rail {
            background: None,
            border: square_border(Color::TRANSPARENT, 0.0),
            scroller: scrollable::Scroller {
                color: if engaged {
                    SIDEBAR_MUTED
                } else {
                    SIDEBAR_BORDER
                },
                border: square_border(Color::TRANSPARENT, 0.0),
            },
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: make_rail(v_active),
            horizontal_rail: make_rail(h_active),
            gap: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(c: Color) -> f32 {
        fn channel(v: f32) -> f32 {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    }

    fn contrast_ratio(a: Color, b: Color) -> f32 {
        let l1 = relative_luminance(a);
        let l2 = relative_luminance(b);
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn identity_palettes_meet_wcag_aa_contrast_and_square_geometry() {
        for p in [KilnPalette::light(), KilnPalette::dark()] {
            assert!(contrast_ratio(p.foreground, p.secondary) >= 12.0);
            assert!(contrast_ratio(p.muted_foreground, p.secondary) >= 4.5);
            assert!(contrast_ratio(p.primary_foreground, p.primary) >= 12.0);
            for tone in [
                SignalTone::Success,
                SignalTone::Danger,
                SignalTone::Info,
                SignalTone::Warning,
                SignalTone::Queued,
            ] {
                let (fg, bg) = p.signal(tone);
                assert!(
                    contrast_ratio(fg, bg) >= 4.5,
                    "tone {tone:?} failed 4.5:1 contrast in dark={}",
                    p.dark
                );
                // NASA identity red is never used as a status tone.
                assert_ne!(fg, BRAND_RED);
                assert_ne!(bg, BRAND_RED);
            }
        }
        // Square geometry: border radius is strictly 0.
        let b = square_border(BRAND_RED, 1.0);
        assert_eq!(b.radius, Radius::from(0.0));
    }
}
