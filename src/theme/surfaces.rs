//! Container and panel surface styles with fully explicit fields.

/// Transparent borderless container style with zero shadow.
#[must_use]
pub fn plain_container_style() -> iced::widget::container::Style {
    container_style(
        None,
        None,
        super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
        super::tokens::no_shadow(),
    )
}

/// Construct an [`iced::widget::container::Style`] with every field explicitly specified.
#[must_use]
pub const fn container_style(
    background: Option<iced::Background>,
    text_color: Option<iced::Color>,
    border: iced::Border,
    shadow: iced::Shadow,
) -> iced::widget::container::Style {
    iced::widget::container::Style {
        text_color,
        background,
        border,
        shadow,
    }
}

pub fn canvas_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.background)),
            Some(p.foreground),
            super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
            super::tokens::no_shadow(),
        )
    }
}

pub fn sidebar_style() -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    |_theme| {
        container_style(
            Some(iced::Background::Color(super::tokens::SIDEBAR_BG)),
            Some(super::tokens::SIDEBAR_FG),
            super::tokens::square_border(super::tokens::SIDEBAR_BORDER, 0.0),
            super::tokens::no_shadow(),
        )
    }
}

pub fn framed_panel_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.secondary)),
            Some(p.foreground),
            super::tokens::rounded_border(p.frame, 1.0, super::tokens::PANEL_RADIUS),
            super::tokens::no_shadow(),
        )
    }
}

pub fn table_head_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.muted)),
            Some(p.muted_foreground),
            iced::Border {
                color: iced::Color::TRANSPARENT,
                width: 0.0,
                radius: iced::border::Radius {
                    top_left: 5.0,
                    top_right: 5.0,
                    bottom_right: 0.0,
                    bottom_left: 0.0,
                },
            },
            super::tokens::no_shadow(),
        )
    }
}

pub fn signal_badge_style(
    p: super::tokens::KilnPalette,
    tone: kiln_ui_core::identity::SignalTone,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    let (fg, bg) = p.signal(tone);
    let border_color = iced::Color { a: 0.45, ..fg };
    move |_theme| {
        container_style(
            Some(iced::Background::Color(bg)),
            Some(fg),
            super::tokens::rounded_border(border_color, 1.0, super::tokens::CONTROL_RADIUS),
            super::tokens::no_shadow(),
        )
    }
}

pub fn connection_pill_style(
    p: super::tokens::KilnPalette,
    live: bool,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    let fg = if live { p.success } else { p.danger };
    let border_color = iced::Color { a: 0.5, ..fg };
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.secondary)),
            Some(fg),
            super::tokens::rounded_border(border_color, 1.0, super::tokens::CONTROL_RADIUS),
            super::tokens::no_shadow(),
        )
    }
}

pub fn confirm_banner_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.warning_bg)),
            Some(p.warning),
            super::tokens::rounded_border(p.warning, 1.0, super::tokens::PANEL_RADIUS),
            iced::Shadow {
                color: p.shadow_color,
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 10.0,
            },
        )
    }
}

pub fn error_banner_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.danger_bg)),
            Some(p.danger),
            super::tokens::rounded_border(p.danger, 1.0, super::tokens::PANEL_RADIUS),
            super::tokens::no_shadow(),
        )
    }
}

pub fn notice_banner_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.info_bg)),
            Some(p.info),
            super::tokens::rounded_border(p.info, 1.0, super::tokens::PANEL_RADIUS),
            super::tokens::no_shadow(),
        )
    }
}

pub fn terminal_panel_style() -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    |_theme| {
        container_style(
            Some(iced::Background::Color(super::tokens::EDITOR_BG)),
            Some(super::tokens::EDITOR_FG),
            super::tokens::rounded_border(
                super::tokens::EDITOR_BORDER,
                1.0,
                super::tokens::PANEL_RADIUS,
            ),
            super::tokens::no_shadow(),
        )
    }
}
