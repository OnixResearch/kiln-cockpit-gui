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

/// NASA Red (PMS 179) — strictly reserved for brand mark, title rule, and active rail mark.
pub const BRAND_RED: iced::Color = hex(kiln_ui_core::identity::BRAND_RED);
/// Brand mark kiln door (idle).
pub const BRAND_DOOR_IDLE: iced::Color = hex(kiln_ui_core::identity::BRAND_DOOR_IDLE);
/// Brand mark kiln door (live firing work).
pub const BRAND_DOOR_LIVE: iced::Color = hex(kiln_ui_core::identity::BRAND_DOOR_LIVE);

/// Always-dark navigation rail tokens (`--sidebar`).
pub const SIDEBAR_BG: iced::Color = hex(kiln_ui_core::identity::SIDEBAR_BG);
pub const SIDEBAR_SURFACE: iced::Color = hex(0x141414);
pub const SIDEBAR_HOVER: iced::Color = hex(0x1D1D1D);
pub const SIDEBAR_BORDER: iced::Color = hex(0x262626);
pub const SIDEBAR_FG: iced::Color = from_kiln_rgb(kiln_ui_core::identity::DARK_PALETTE.foreground);
pub const SIDEBAR_MUTED: iced::Color = hex(0x9A9A9A);

/// Always-dark log/terminal/code editor tokens (`--editor-*`).
pub const EDITOR_BG: iced::Color = hex(kiln_ui_core::identity::EDITOR_BG);
pub const EDITOR_FG: iced::Color = hex(kiln_ui_core::identity::EDITOR_FG);
pub const EDITOR_MUTED: iced::Color = hex(kiln_ui_core::identity::EDITOR_MUTED_FG);
pub const EDITOR_BORDER: iced::Color = from_kiln_rgb(kiln_ui_core::identity::DARK_PALETTE.border);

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
    #[must_use]
    const fn from_identity(
        dark: bool,
        pal: &'static kiln_ui_core::identity::KilnIdentityPalette,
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
        Self::from_identity(false, &kiln_ui_core::identity::LIGHT_PALETTE, 0.16)
    }

    /// Dark mode: exact `identity.css` dark inversion (`#0a0a0a` canvas / `#121212` panels).
    #[must_use]
    pub const fn dark() -> Self {
        Self::from_identity(true, &kiln_ui_core::identity::DARK_PALETTE, 0.72)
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
        let (fg, bg) = self.identity.signal_pair(tone);
        (from_kiln_rgb(fg), from_kiln_rgb(bg))
    }

    /// Build the root `iced::Theme` so default text/background inherit exact tokens.
    #[must_use]
    pub fn iced_theme(self) -> iced::Theme {
        iced::Theme::custom(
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
pub fn square_border(color: iced::Color, width: f32) -> iced::Border {
    iced::Border {
        color,
        width,
        radius: iced::border::Radius::from(0.0),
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
