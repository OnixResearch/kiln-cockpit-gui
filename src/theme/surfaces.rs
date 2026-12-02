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
            super::tokens::square_border(p.frame, 1.0),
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
            super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
            super::tokens::no_shadow(),
        )
    }
}

pub fn signal_badge_style(
    p: super::tokens::KilnPalette,
    tone: kiln_ui_core::identity::SignalTone,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    let (fg, bg) = p.signal(tone);
    move |_theme| {
        container_style(
            Some(iced::Background::Color(bg)),
            Some(fg),
            super::tokens::square_border(fg, 1.0),
            super::tokens::no_shadow(),
        )
    }
}

pub fn connection_pill_style(
    p: super::tokens::KilnPalette,
    live: bool,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    let fg = if live { p.success } else { p.danger };
    move |_theme| {
        container_style(
            Some(iced::Background::Color(p.secondary)),
            Some(fg),
            super::tokens::square_border(p.border_emphasis, 1.0),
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
            super::tokens::square_border(p.warning, 1.0),
            iced::Shadow {
                color: p.shadow_color,
                offset: iced::Vector::new(4.0, 4.0),
                blur_radius: 0.0,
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
            super::tokens::square_border(p.danger, 1.0),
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
            super::tokens::square_border(p.info, 1.0),
            super::tokens::no_shadow(),
        )
    }
}

pub fn terminal_panel_style() -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    |_theme| {
        container_style(
            Some(iced::Background::Color(super::tokens::EDITOR_BG)),
            Some(super::tokens::EDITOR_FG),
            super::tokens::square_border(super::tokens::EDITOR_BORDER, 1.0),
            super::tokens::no_shadow(),
        )
    }
}
