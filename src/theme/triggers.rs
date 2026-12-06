//! Button styles with explicit enum matching and zero implicit defaults.

/// Construct an [`iced::widget::button::Style`] with zero shadow and explicit fields.
#[must_use]
pub const fn button_style(
    background: Option<iced::Background>,
    text_color: iced::Color,
    border: iced::Border,
) -> iced::widget::button::Style {
    iced::widget::button::Style {
        background,
        text_color,
        border,
        shadow: super::tokens::no_shadow(),
    }
}

/// Solid high-contrast primary action with crisp 4px rounded corners.
pub fn primary_button_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| match status {
        iced::widget::button::Status::Disabled => button_style(
            Some(iced::Background::Color(p.muted)),
            p.muted_foreground,
            super::tokens::rounded_border(p.border, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Hovered => button_style(
            Some(iced::Background::Color(p.primary_hover)),
            p.primary_foreground,
            super::tokens::rounded_border(p.info, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Pressed => button_style(
            Some(iced::Background::Color(p.primary_hover)),
            p.primary_foreground,
            super::tokens::rounded_border(p.info, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Active => button_style(
            Some(iced::Background::Color(p.primary)),
            p.primary_foreground,
            super::tokens::rounded_border(p.primary, 1.0, super::tokens::CONTROL_RADIUS),
        ),
    }
}

/// Unified primary/secondary button selector (avoids distinct opaque `impl Fn` types).
pub fn action_button_style(
    p: super::tokens::KilnPalette,
    primary: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        if matches!(status, iced::widget::button::Status::Disabled) {
            return button_style(
                Some(iced::Background::Color(p.muted)),
                p.muted_foreground,
                super::tokens::rounded_border(p.border, 1.0, super::tokens::CONTROL_RADIUS),
            );
        }
        if primary {
            let (bg, border_color) = match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                    (p.primary_hover, p.info)
                }
                iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                    (p.primary, p.primary)
                }
            };
            button_style(
                Some(iced::Background::Color(bg)),
                p.primary_foreground,
                super::tokens::rounded_border(border_color, 1.0, super::tokens::CONTROL_RADIUS),
            )
        } else {
            let (bg, border_color) = match status {
                iced::widget::button::Status::Hovered => (p.muted, p.border_emphasis),
                iced::widget::button::Status::Pressed => (p.accent, p.info),
                iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                    (p.secondary, p.frame)
                }
            };
            button_style(
                Some(iced::Background::Color(bg)),
                p.foreground,
                super::tokens::rounded_border(border_color, 1.0, super::tokens::CONTROL_RADIUS),
            )
        }
    }
}

/// Elevated secondary action (`--secondary` with subtle hairline border and tactile hover).
pub fn secondary_button_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| match status {
        iced::widget::button::Status::Disabled => button_style(
            Some(iced::Background::Color(p.muted)),
            p.muted_foreground,
            super::tokens::rounded_border(p.border, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Hovered => button_style(
            Some(iced::Background::Color(p.muted)),
            p.foreground,
            super::tokens::rounded_border(p.border_emphasis, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Pressed => button_style(
            Some(iced::Background::Color(p.accent)),
            p.foreground,
            super::tokens::rounded_border(p.info, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Active => button_style(
            Some(iced::Background::Color(p.secondary)),
            p.foreground,
            super::tokens::rounded_border(p.frame, 1.0, super::tokens::CONTROL_RADIUS),
        ),
    }
}

/// Signal-coral destructive action (`--danger` on `--danger-background`).
pub fn danger_button_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| match status {
        iced::widget::button::Status::Disabled => button_style(
            Some(iced::Background::Color(p.muted)),
            p.muted_foreground,
            super::tokens::rounded_border(p.border, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
            button_style(
                Some(iced::Background::Color(p.danger)),
                p.primary_foreground,
                super::tokens::rounded_border(p.danger, 1.0, super::tokens::CONTROL_RADIUS),
            )
        }
        iced::widget::button::Status::Active => button_style(
            Some(iced::Background::Color(p.danger_bg)),
            p.danger,
            super::tokens::rounded_border(p.danger, 1.0, super::tokens::CONTROL_RADIUS),
        ),
    }
}

/// Subtle ghost button (samples / secondary toggles).
pub fn ghost_button_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| match status {
        iced::widget::button::Status::Disabled => button_style(
            None,
            p.border_emphasis,
            super::tokens::rounded_border(p.border, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Hovered => button_style(
            Some(iced::Background::Color(p.list_hover)),
            p.foreground,
            super::tokens::rounded_border(p.border_emphasis, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Pressed => button_style(
            Some(iced::Background::Color(p.accent)),
            p.foreground,
            super::tokens::rounded_border(p.info, 1.0, super::tokens::CONTROL_RADIUS),
        ),
        iced::widget::button::Status::Active => button_style(
            None,
            p.muted_foreground,
            super::tokens::rounded_border(p.border, 1.0, super::tokens::CONTROL_RADIUS),
        ),
    }
}

/// Rounded table-row selector (`selected` highlights `--accent` with luminous focus border).
pub fn row_select_button_style(
    p: super::tokens::KilnPalette,
    selected: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        let (bg, border_color, border_width) = if selected {
            (Some(iced::Background::Color(p.accent)), p.info, 1.0)
        } else {
            match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => (
                    Some(iced::Background::Color(p.list_hover)),
                    p.border,
                    1.0,
                ),
                iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                    (None, iced::Color::TRANSPARENT, 0.0)
                }
            }
        };
        button_style(
            bg,
            p.foreground,
            super::tokens::rounded_border(border_color, border_width, super::tokens::CONTROL_RADIUS),
        )
    }
}

/// Carbon-Obsidian sidebar navigation item (`active` elevates `#171E2C` + crisp border).
pub fn sidebar_nav_button_style(
    active: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        let (bg, border_color, border_width) = if active {
            (
                Some(iced::Background::Color(super::tokens::SIDEBAR_SURFACE)),
                super::tokens::SIDEBAR_BORDER,
                1.0,
            )
        } else {
            match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => (
                    Some(iced::Background::Color(super::tokens::SIDEBAR_HOVER)),
                    super::tokens::SIDEBAR_BORDER,
                    1.0,
                ),
                iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                    (None, iced::Color::TRANSPARENT, 0.0)
                }
            }
        };
        button_style(
            bg,
            if active {
                super::tokens::SIDEBAR_FG
            } else {
                super::tokens::SIDEBAR_MUTED
            },
            super::tokens::rounded_border(border_color, border_width, super::tokens::CONTROL_RADIUS),
        )
    }
}

/// Carbon-Obsidian sidebar utility control (endpoint toggle, sync, paper/dark switch).
pub fn sidebar_control_button_style()
-> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    |_theme, status| {
        let (bg, border_color) = match status {
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => (
                super::tokens::SIDEBAR_HOVER,
                super::tokens::SIDEBAR_MUTED,
            ),
            iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => (
                super::tokens::SIDEBAR_SURFACE,
                super::tokens::SIDEBAR_BORDER,
            ),
        };
        button_style(
            Some(iced::Background::Color(bg)),
            super::tokens::SIDEBAR_FG,
            super::tokens::rounded_border(border_color, 1.0, super::tokens::CONTROL_RADIUS),
        )
    }
}
