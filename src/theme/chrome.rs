//! Brand geometry, rules, status indicators, and telemetry meter styles.

/// Draw Kiln's iconic `.brand-mark` (`32×32` NASA Red square with centered arched door).
/// Door is `#0b0b0b` ink when idle and `#ffc23d` amber when live work is running.
pub fn brand_mark<'a, M: 'a>(firing: bool, size: f32) -> iced::Element<'a, M> {
    let door_w = (size * 0.375).round();
    let door_h = (size * 0.625).round();
    let arch_r = (door_w * 0.5).round();
    let door_color = if firing {
        super::tokens::BRAND_DOOR_LIVE
    } else {
        super::tokens::BRAND_DOOR_IDLE
    };

    let door = iced::widget::container(iced::widget::Space::new(
        iced::Length::Fixed(door_w),
        iced::Length::Fixed(door_h),
    ))
    .style(move |_theme: &iced::Theme| {
        super::surfaces::container_style(
            Some(iced::Background::Color(door_color)),
            None,
            iced::Border {
                color: iced::Color::TRANSPARENT,
                width: 0.0,
                radius: iced::border::Radius {
                    top_left: arch_r,
                    top_right: arch_r,
                    bottom_right: 0.0,
                    bottom_left: 0.0,
                },
            },
            super::tokens::no_shadow(),
        )
    });

    iced::widget::container(door)
        .width(iced::Length::Fixed(size))
        .height(iced::Length::Fixed(size))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Bottom)
        .style(|_theme: &iced::Theme| {
            super::surfaces::container_style(
                Some(iced::Background::Color(super::tokens::BRAND_ORANGE)),
                None,
                super::tokens::rounded_border(
                    iced::Color::TRANSPARENT,
                    0.0,
                    super::tokens::PANEL_RADIUS,
                ),
                super::tokens::no_shadow(),
            )
        })
        .into()
}

/// Draw Kiln's `.kiln-rule`: subtle 1px hairline anchored left by a 40×4px Kiln-orange pill.
pub fn title_rule<'a, M: 'a>(p: super::tokens::KilnPalette) -> iced::Element<'a, M> {
    let accent_pill = iced::widget::container(iced::widget::Space::new(
        iced::Length::Fixed(40.0),
        iced::Length::Fixed(4.0),
    ))
    .style(|_theme: &iced::Theme| {
        super::surfaces::container_style(
            Some(iced::Background::Color(super::tokens::BRAND_ORANGE)),
            None,
            super::tokens::rounded_border(iced::Color::TRANSPARENT, 0.0, 2.0),
            super::tokens::no_shadow(),
        )
    });

    let hairline_bar = iced::widget::container(iced::widget::Space::new(
        iced::Length::Fill,
        iced::Length::Fixed(1.0),
    ))
    .style(move |_theme: &iced::Theme| {
        super::surfaces::container_style(
            Some(iced::Background::Color(p.border)),
            None,
            super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
            super::tokens::no_shadow(),
        )
    });

    iced::widget::row![
        accent_pill,
        iced::widget::column![iced::widget::Space::with_height(3.0), hairline_bar]
            .width(iced::Length::Fill),
    ]
    .align_y(iced::Alignment::End)
    .width(iced::Length::Fill)
    .into()
}

/// Small circular signal indicator dot (used inside `.fleet-connection` live badge).
pub fn status_dot<'a, M: 'a>(color: iced::Color, size: f32) -> iced::Element<'a, M> {
    iced::widget::container(iced::widget::Space::new(
        iced::Length::Fixed(size),
        iced::Length::Fixed(size),
    ))
    .style(move |_theme: &iced::Theme| {
        super::surfaces::container_style(
            Some(iced::Background::Color(color)),
            None,
            iced::Border {
                color: iced::Color::TRANSPARENT,
                width: 0.0,
                radius: iced::border::Radius::from(size * 0.5),
            },
            super::tokens::no_shadow(),
        )
    })
    .into()
}

pub fn hairline_rule_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::rule::Style {
    move |_theme| iced::widget::rule::Style {
        color: p.border,
        width: 1,
        radius: iced::border::Radius::from(0.0),
        fill_mode: iced::widget::rule::FillMode::Full,
    }
}

pub fn sidebar_rule_style() -> impl Fn(&iced::Theme) -> iced::widget::rule::Style {
    |_theme| iced::widget::rule::Style {
        color: super::tokens::SIDEBAR_BORDER,
        width: 1,
        radius: iced::border::Radius::from(0.0),
        fill_mode: iced::widget::rule::FillMode::Full,
    }
}

/// Rounded `.fleet-mix-bar` style: `--info` normally, `--warning` >= 75%, `--danger` >= 90%.
pub fn meter_bar_style(
    p: super::tokens::KilnPalette,
    pct: f32,
) -> impl Fn(&iced::Theme) -> iced::widget::progress_bar::Style {
    let fill = if pct >= 90.0 {
        p.danger
    } else if pct >= 75.0 {
        p.warning
    } else {
        p.info
    };
    move |_theme| iced::widget::progress_bar::Style {
        background: iced::Background::Color(p.muted),
        bar: iced::Background::Color(fill),
        border: super::tokens::rounded_border(p.border, 1.0, 3.0),
    }
}
