//! Shared NASA-1975 panel headers, metric cells, signal badges, and telemetry meters.

pub fn panel_header<'a, M: 'a>(
    p: crate::theme::KilnPalette,
    title: &'a str,
    subtitle: impl iced::widget::text::IntoFragment<'a>,
) -> iced::Element<'a, M> {
    iced::widget::container(
        super::ribbon::wrap_row(vec![
            iced::widget::text(title)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into(),
            iced::widget::text(subtitle)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(12.0)
        .line_spacing(4.0)
        .justify_between(true),
    )
    .padding([8, 16])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

pub fn metric_cell<'a, M: 'a>(
    p: crate::theme::KilnPalette,
    label: &'a str,
    value: String,
    value_color: iced::Color,
) -> iced::Element<'a, M> {
    iced::widget::container(
        iced::widget::column![
            iced::widget::text(label)
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::text(value)
                .font(crate::views::FONT_MONO_BOLD)
                .size(14)
                .color(value_color)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(4),
    )
    .padding([7, 9])
    .width(iced::Length::FillPortion(1))
    .into()
}

pub fn signal_badge<'a, M: 'a>(
    p: crate::theme::KilnPalette,
    tone: crate::theme::SignalTone,
    label: String,
) -> iced::Element<'a, M> {
    let (fg, _bg) = p.signal(tone);
    iced::widget::container(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(fg)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([3, 7])
    .style(crate::theme::signal_badge_style(p, tone))
    .into()
}

pub fn meter_block<'a, M: 'a>(
    p: crate::theme::KilnPalette,
    label: &'a str,
    pct: f32,
) -> iced::Element<'a, M> {
    let clamped = pct.clamp(0.0, 100.0);
    let pct_color = if clamped >= 90.0 {
        p.danger
    } else if clamped >= 75.0 {
        p.warning
    } else {
        p.foreground
    };

    iced::widget::column![
        iced::widget::row![
            iced::widget::text(label)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            iced::widget::horizontal_space(),
            iced::widget::text(format!("{clamped:>3.0}%"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(pct_color),
        ],
        iced::widget::progress_bar(0.0..=100.0, clamped)
            .style(crate::theme::meter_bar_style(p, clamped))
            .height(iced::Length::Fixed(10.0)),
    ]
    .spacing(4)
    .width(iced::Length::FillPortion(1))
    .into()
}
