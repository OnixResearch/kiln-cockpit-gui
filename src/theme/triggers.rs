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

/// Solid ink primary action (`--primary` / `--primary-foreground`, square 0 radius).
pub fn primary_button_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| match status {
        iced::widget::button::Status::Disabled => button_style(
            Some(iced::Background::Color(p.muted)),
            p.muted_foreground,
            super::tokens::square_border(p.border, 1.0),
        ),
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
            button_style(
                Some(iced::Background::Color(p.primary_hover)),
                p.primary_foreground,
                super::tokens::square_border(p.primary, 1.0),
            )
        }
        iced::widget::button::Status::Active => button_style(
            Some(iced::Background::Color(p.primary)),
            p.primary_foreground,
            super::tokens::square_border(p.primary, 1.0),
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
                super::tokens::square_border(p.border, 1.0),
            );
        }
        if primary {
            let bg =
                match status {
                    iced::widget::button::Status::Hovered
                    | iced::widget::button::Status::Pressed => p.primary_hover,
                    iced::widget::button::Status::Active
                    | iced::widget::button::Status::Disabled => p.primary,
                };
            button_style(
                Some(iced::Background::Color(bg)),
                p.primary_foreground,
                super::tokens::square_border(p.primary, 1.0),
            )
        } else {
            let bg = match status {
                iced::widget::button::Status::Hovered => p.muted,
                iced::widget::button::Status::Pressed => p.accent,
                iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                    p.secondary
                }
            };
            button_style(
                Some(iced::Background::Color(bg)),
                p.foreground,
                super::tokens::square_border(p.frame, 1.0),
            )
        }
    }
}

/// Paper secondary action (`--secondary` with 1px `--frame` border).
pub fn secondary_button_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| match status {
        iced::widget::button::Status::Disabled => button_style(
            Some(iced::Background::Color(p.muted)),
            p.muted_foreground,
            super::tokens::square_border(p.border, 1.0),
        ),
        iced::widget::button::Status::Hovered => button_style(
            Some(iced::Background::Color(p.muted)),
            p.foreground,
            super::tokens::square_border(p.frame, 1.0),
        ),
        iced::widget::button::Status::Pressed => button_style(
            Some(iced::Background::Color(p.accent)),
            p.foreground,
            super::tokens::square_border(p.frame, 1.0),
        ),
        iced::widget::button::Status::Active => button_style(
            Some(iced::Background::Color(p.secondary)),
            p.foreground,
            super::tokens::square_border(p.frame, 1.0),
        ),
    }
}

/// Signal-crimson destructive action (`--danger` on `--danger-background`).
pub fn danger_button_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| match status {
        iced::widget::button::Status::Disabled => button_style(
            Some(iced::Background::Color(p.muted)),
            p.muted_foreground,
            super::tokens::square_border(p.border, 1.0),
        ),
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
            button_style(
                Some(iced::Background::Color(p.danger)),
                p.primary_foreground,
                super::tokens::square_border(p.danger, 1.0),
            )
        }
        iced::widget::button::Status::Active => button_style(
            Some(iced::Background::Color(p.danger_bg)),
            p.danger,
            super::tokens::square_border(p.danger, 1.0),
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
            super::tokens::square_border(p.border, 1.0),
        ),
        iced::widget::button::Status::Hovered => button_style(
            Some(iced::Background::Color(p.list_hover)),
            p.foreground,
            super::tokens::square_border(p.border, 1.0),
        ),
        iced::widget::button::Status::Pressed => button_style(
            Some(iced::Background::Color(p.accent)),
            p.foreground,
            super::tokens::square_border(p.border, 1.0),
        ),
        iced::widget::button::Status::Active => button_style(
            None,
            p.muted_foreground,
            super::tokens::square_border(p.border, 1.0),
        ),
    }
}

/// Flat square table-row selector (`selected` highlights `--accent` with 1px `--frame` border).
pub fn row_select_button_style(
    p: super::tokens::KilnPalette,
    selected: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        let (bg, border_color) = if selected {
            (Some(iced::Background::Color(p.accent)), p.frame)
        } else {
            match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                    (Some(iced::Background::Color(p.list_hover)), p.border)
                }
                iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                    (None, iced::Color::TRANSPARENT)
                }
            }
        };
        button_style(
            bg,
            p.foreground,
            super::tokens::square_border(border_color, if selected { 1.0 } else { 0.0 }),
        )
    }
}

/// Pitch-black sidebar navigation item (`active` highlights `#141414` + `#f0f0f0`).
pub fn sidebar_nav_button_style(
    active: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        let bg = if active {
            Some(iced::Background::Color(super::tokens::SIDEBAR_SURFACE))
        } else {
            match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                    Some(iced::Background::Color(super::tokens::SIDEBAR_HOVER))
                }
                iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                    None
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
            super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
        )
    }
}

/// Pitch-black sidebar utility control (endpoint toggle, sync, paper/ink switch).
pub fn sidebar_control_button_style()
-> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    |_theme, status| {
        let bg = match status {
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                super::tokens::SIDEBAR_HOVER
            }
            iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                super::tokens::SIDEBAR_SURFACE
            }
        };
        button_style(
            Some(iced::Background::Color(bg)),
            super::tokens::SIDEBAR_FG,
            super::tokens::square_border(super::tokens::SIDEBAR_BORDER, 1.0),
        )
    }
}
