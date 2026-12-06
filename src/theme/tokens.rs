//! Color tokens, identity palette, borders, shadows, and canvas drawing primitives.

/// Convert a [`kiln_ui_core::identity::KilnRgb`] into an [`iced::Color`].
#[must_use]
pub const fn from_kiln_rgb(rgb: kiln_ui_core::identity::KilnRgb) -> iced::Color {
    iced::Color {
        r: rgb.r as f32 / 255.0,
        g: rgb.g as f32 / 255.0,
        b: rgb.b as f32 / 255.0,
        a: 1.0,
    }
}

/// Convert a 24-bit RGB hex literal (`0xRRGGBB`) into an [`iced::Color`].
#[must_use]
pub const fn hex(rgb: u32) -> iced::Color {
    from_kiln_rgb(kiln_ui_core::identity::KilnRgb::from_hex(rgb))
}

/// Convert a 24-bit RGB hex literal with explicit alpha (`0.0..=1.0`).
#[must_use]
pub const fn hex_alpha(rgb: u32, alpha: f32) -> iced::Color {
    let mut color = hex(rgb);
    color.a = alpha;
    color
}

/// Kiln Brand Orange (`#F97316`) — reserved for brand mark, title accent, and active rail pill.
pub const BRAND_ORANGE: iced::Color = hex(0xF97316);
/// Legacy alias kept for view compatibility; unified on Kiln Brand Orange (`#F97316`).
pub const BRAND_RED: iced::Color = BRAND_ORANGE;
/// Brand mark kiln door (idle).
pub const BRAND_DOOR_IDLE: iced::Color = hex(0x0B0E14);
/// Brand mark kiln door (live firing work).
pub const BRAND_DOOR_LIVE: iced::Color = hex(0xFDE047);

/// Always-dark Carbon-Obsidian navigation rail tokens.
pub const SIDEBAR_BG: iced::Color = hex(0x080B10);
pub const SIDEBAR_SURFACE: iced::Color = hex(0x171E2C);
pub const SIDEBAR_HOVER: iced::Color = hex(0x121722);
pub const SIDEBAR_BORDER: iced::Color = hex(0x232D40);
pub const SIDEBAR_FG: iced::Color = hex(0xF1F5F9);
pub const SIDEBAR_MUTED: iced::Color = hex(0x94A3B8);

/// Always-dark log/terminal/code editor tokens.
pub const EDITOR_BG: iced::Color = hex(0x090C12);
pub const EDITOR_FG: iced::Color = hex(0xF1F5F9);
pub const EDITOR_MUTED: iced::Color = hex(0x94A3B8);
pub const EDITOR_BORDER: iced::Color = hex(0x232D40);

/// Soft corner radii for Swiss-Industrial Mission Control surfaces.
pub const PANEL_RADIUS: f32 = 6.0;
pub const CONTROL_RADIUS: f32 = 4.0;
pub const INPUT_RADIUS: f32 = 6.0;

/// Complete semantic palette sourced from `kiln_ui_core::identity`.
#[derive(Clone, Copy, Debug)]
pub struct KilnPalette {
    pub dark: bool,
    pub(crate) identity: &'static kiln_ui_core::identity::KilnIdentityPalette,
    pub background: iced::Color,
    pub foreground: iced::Color,
    pub muted: iced::Color,
    pub muted_foreground: iced::Color,
    pub secondary: iced::Color,
    pub accent: iced::Color,
    pub list_hover: iced::Color,
    pub border: iced::Color,
    pub border_emphasis: iced::Color,
    pub frame: iced::Color,
    pub primary: iced::Color,
    pub primary_hover: iced::Color,
    pub primary_foreground: iced::Color,
    pub success: iced::Color,
    pub danger: iced::Color,
    pub danger_bg: iced::Color,
    pub info: iced::Color,
    pub info_bg: iced::Color,
    pub warning: iced::Color,
    pub warning_bg: iced::Color,
    pub shadow_color: iced::Color,
}

impl KilnPalette {
    /// Light mode: refined warm alabaster (`#F6F8FB`) canvas, crisp `#FFFFFF` cards,
    /// soft slate `#D4DCE8` hairlines, and high-contrast slate ink.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            dark: false,
            identity: &kiln_ui_core::identity::LIGHT_PALETTE,
            background: hex(0xF6F8FB),
            foreground: hex(0x0F172A),
            muted: from_kiln_rgb(kiln_ui_core::identity::LIGHT_PALETTE.muted),
            muted_foreground: hex(0x475569),
            secondary: hex(0xFFFFFF),
            accent: hex(0xE2E8F0),
            list_hover: hex(0xF1F5F9),
            border: hex(0xD4DCE8),
            border_emphasis: hex(0x94A3B8),
            frame: hex(0xD4DCE8),
            primary: hex(0x0F172A),
            primary_hover: hex(0x1E293B),
            primary_foreground: hex(0xFFFFFF),
            success: hex(0x166534),
            danger: hex(0xBE123C),
            danger_bg: hex(0xFFF1F2),
            info: hex(0x0369A1),
            info_bg: hex(0xF0F9FF),
            warning: hex(0xB45309),
            warning_bg: hex(0xFFFBEB),
            shadow_color: hex_alpha(0x0F172A, 0.12),
        }
    }

    /// Dark mode: Carbon-Obsidian Mission Control (`#0B0E14` canvas, `#121722` elevated panels,
    /// `#171E2C` recessed strips, `#232D40` subtle hairlines, luminous semantic accents).
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            dark: true,
            identity: &kiln_ui_core::identity::DARK_PALETTE,
            background: hex(0x0B0E14),
            foreground: hex(0xF1F5F9),
            muted: hex(0x171E2C),
            muted_foreground: hex(0x94A3B8),
            secondary: hex(0x121722),
            accent: hex(0x1E2738),
            list_hover: hex(0x1A2233),
            border: hex(0x232D40),
            border_emphasis: hex(0x64748B),
            frame: hex(0x232D40),
            primary: hex(0xF1F5F9),
            primary_hover: hex(0xFFFFFF),
            primary_foreground: hex(0x0B0E14),
            success: hex(0x22C55E),
            danger: hex(0xF43F5E),
            danger_bg: hex(0x240D15),
            info: hex(0x38BDF8),
            info_bg: hex(0x0B2030),
            warning: hex(0xF59E0B),
            warning_bg: hex(0x261A09),
            shadow_color: hex_alpha(0x000000, 0.55),
        }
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
    pub const fn signal(
        self,
        tone: kiln_ui_core::identity::SignalTone,
    ) -> (iced::Color, iced::Color) {
        if self.dark {
            match tone {
                kiln_ui_core::identity::SignalTone::Success => (self.success, hex(0x0D2618)),
                kiln_ui_core::identity::SignalTone::Danger => (self.danger, self.danger_bg),
                kiln_ui_core::identity::SignalTone::Info => (self.info, self.info_bg),
                kiln_ui_core::identity::SignalTone::Warning => (self.warning, self.warning_bg),
                kiln_ui_core::identity::SignalTone::Queued
                | kiln_ui_core::identity::SignalTone::Cancelled
                | kiln_ui_core::identity::SignalTone::Unknown => {
                    (self.muted_foreground, self.muted)
                }
            }
        } else {
            match tone {
                kiln_ui_core::identity::SignalTone::Success => (self.success, hex(0xECFDF5)),
                kiln_ui_core::identity::SignalTone::Danger => (self.danger, self.danger_bg),
                kiln_ui_core::identity::SignalTone::Info => (self.info, self.info_bg),
                kiln_ui_core::identity::SignalTone::Warning => (self.warning, self.warning_bg),
                kiln_ui_core::identity::SignalTone::Queued
                | kiln_ui_core::identity::SignalTone::Cancelled
                | kiln_ui_core::identity::SignalTone::Unknown => {
                    (self.muted_foreground, self.muted)
                }
            }
        }
    }

    /// Build the root `iced::Theme` so default text/background inherit exact tokens.
    #[must_use]
    pub fn iced_theme(self) -> iced::Theme {
        iced::Theme::custom(
            if self.dark {
                "Kiln Carbon Obsidian".to_owned()
            } else {
                "Kiln Alabaster".to_owned()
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

/// Square zero-radius border helper.
#[must_use]
pub fn square_border(color: iced::Color, width: f32) -> iced::Border {
    iced::Border {
        color,
        width,
        radius: iced::border::Radius::from(0.0),
    }
}

/// Rounded border helper for Mission Control panels, controls, and inputs.
#[must_use]
pub fn rounded_border(color: iced::Color, width: f32, radius: f32) -> iced::Border {
    iced::Border {
        color,
        width,
        radius: iced::border::Radius::from(radius),
    }
}

/// Explicit transparent zero-offset shadow.
#[must_use]
pub const fn no_shadow() -> iced::Shadow {
    iced::Shadow {
        color: iced::Color::TRANSPARENT,
        offset: iced::Vector::ZERO,
        blur_radius: 0.0,
    }
}

/// Explicit solid canvas stroke without implicit defaults.
#[must_use]
pub const fn solid_stroke(color: iced::Color, width: f32) -> iced::widget::canvas::Stroke<'static> {
    iced::widget::canvas::Stroke {
        style: iced::widget::canvas::Style::Solid(color),
        width,
        line_cap: iced::widget::canvas::LineCap::Butt,
        line_join: iced::widget::canvas::LineJoin::Miter,
        line_dash: iced::widget::canvas::LineDash {
            segments: &[],
            offset: 0,
        },
    }
}

/// Explicit canvas text constructor (left/top aligned, basic shaping, 1.2 relative line height).
#[must_use]
pub const fn canvas_text(
    content: String,
    position: iced::Point,
    color: iced::Color,
    size: iced::Pixels,
    font: iced::Font,
) -> iced::widget::canvas::Text {
    iced::widget::canvas::Text {
        content,
        position,
        color,
        size,
        line_height: iced::widget::text::LineHeight::Relative(1.2),
        font,
        horizontal_alignment: iced::alignment::Horizontal::Left,
        vertical_alignment: iced::alignment::Vertical::Top,
        shaping: iced::widget::text::Shaping::Basic,
    }
}

/// Override horizontal and vertical alignment on a canvas text value.
#[must_use]
pub const fn aligned_canvas_text(
    mut label: iced::widget::canvas::Text,
    horizontal_alignment: iced::alignment::Horizontal,
    vertical_alignment: iced::alignment::Vertical,
) -> iced::widget::canvas::Text {
    label.horizontal_alignment = horizontal_alignment;
    label.vertical_alignment = vertical_alignment;
    label
}
