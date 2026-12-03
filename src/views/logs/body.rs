//! Windowed ANSI log body: line-number selectors and styled span rows on the dark
//! terminal surface.

type LogSpan<'a> = iced::widget::text::Span<'a, crate::shell::Message, iced::Font>;

/// Opacity applied to SGR-dim spans.
const DIM_ALPHA: f32 = 0.6;
/// Terminal surface color used as ink on the inverted selected gutter.
const TERMINAL_INK: iced::Color = crate::theme::hex(kiln_ui_core::identity::EDITOR_BG);

fn in_range(range: Option<(u32, u32)>, line_no: u32) -> bool {
    range.is_some_and(|(a, b)| (a.min(b)..=a.max(b)).contains(&line_no))
}

fn rgb(color: crate::core::AnsiRgb) -> iced::Color {
    iced::Color::from_rgb8(color.r, color.g, color.b)
}

fn span_font(is_bold: bool, is_italic: bool) -> iced::Font {
    match (is_bold, is_italic) {
        (true, true) => crate::views::FONT_MONO_BOLD_ITALIC,
        (true, false) => crate::views::FONT_MONO_BOLD,
        (false, true) => crate::views::FONT_MONO_ITALIC,
        (false, false) => crate::views::FONT_MONO,
    }
}

fn styled_span<'a>(styled: &crate::core::StyledSpan, is_header: bool) -> LogSpan<'a> {
    let base = styled.fg.map_or(crate::theme::EDITOR_FG, rgb);
    let fg = if styled.dim {
        iced::Color {
            a: DIM_ALPHA,
            ..base
        }
    } else {
        base
    };
    iced::widget::span(styled.text.clone())
        .color(fg)
        .font(span_font(styled.bold || is_header, styled.italic))
        .background_maybe(styled.bg.map(rgb))
}

fn line_spans<'a>(line: &crate::core::upgrade::LogLineView) -> Vec<LogSpan<'a>> {
    let mut spans: Vec<LogSpan<'a>> = line
        .spans
        .iter()
        .map(|styled| styled_span(styled, line.is_section_header))
        .collect();
    if spans.is_empty() {
        spans.push(iced::widget::span(" ".to_owned()));
    }
    spans
}

/// Line-number gutter style: muted at rest, inverted while inside the selected range.
fn gutter_style(
    is_selected: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        let is_hovered = matches!(status, iced::widget::button::Status::Hovered);
        let (background, text_color) = if is_selected {
            (Some(crate::theme::EDITOR_FG), TERMINAL_INK)
        } else if is_hovered {
            (
                Some(iced::Color {
                    a: 0.12,
                    ..crate::theme::EDITOR_FG
                }),
                crate::theme::EDITOR_FG,
            )
        } else {
            (None, crate::theme::EDITOR_MUTED)
        };
        iced::widget::button::Style {
            background: background.map(iced::Background::Color),
            text_color,
            border: crate::theme::square_border(iced::Color::TRANSPARENT, 0.0),
            shadow: crate::theme::no_shadow(),
        }
    }
}

fn row_highlight(_theme: &iced::Theme) -> iced::widget::container::Style {
    crate::theme::container_style(
        Some(iced::Background::Color(iced::Color {
            a: 0.10,
            ..crate::theme::EDITOR_FG
        })),
        None,
        crate::theme::square_border(iced::Color::TRANSPARENT, 0.0),
        crate::theme::no_shadow(),
    )
}

fn line_row<'a>(
    line: &crate::core::upgrade::LogLineView,
    range: Option<(u32, u32)>,
) -> iced::Element<'a, crate::shell::Message> {
    let is_selected = in_range(range, line.line_no);
    let gutter = iced::widget::button(
        iced::widget::text(format!("L{}", line.line_no))
            .font(crate::views::FONT_MONO)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(gutter_style(is_selected))
    .padding([1, 4])
    .width(iced::Length::Fixed(58.0))
    .on_press(crate::shell::Message::Ui(
        crate::shell::UiMsg::LogSelectLine(line.line_no),
    ));
    let content: iced::widget::text::Rich<'a, crate::shell::Message> =
        iced::widget::rich_text(line_spans(line))
            .size(11)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill);
    let row = iced::widget::row![gutter, content]
        .spacing(8)
        .align_y(iced::Alignment::Start)
        .width(iced::Length::Fill);
    let boxed = iced::widget::container(row).width(iced::Length::Fill);
    if is_selected {
        boxed.style(row_highlight).into()
    } else {
        boxed.into()
    }
}

fn no_match_note<'a>() -> iced::Element<'a, crate::shell::Message> {
    iced::widget::text("NO MATCHING LOG LINES")
        .font(crate::views::FONT_MONO_BOLD)
        .size(10)
        .color(crate::theme::EDITOR_MUTED)
        .into()
}

/// Dark scrollable terminal surface rendering `lines` (already windowed).
pub(super) fn viewport<'a>(
    lines: &[&crate::core::upgrade::LogLineView],
    range: Option<(u32, u32)>,
) -> iced::Element<'a, crate::shell::Message> {
    let content: iced::Element<'a, crate::shell::Message> = if lines.is_empty() {
        no_match_note()
    } else {
        iced::widget::Column::with_children(lines.iter().map(|line| line_row(line, range)))
            .spacing(1)
            .width(iced::Length::Fill)
            .into()
    };
    iced::widget::container(
        iced::widget::scrollable(
            iced::widget::container(content)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 10.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .width(iced::Length::Fill),
        )
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .spacing(2),
        ))
        .style(crate::theme::sidebar_scrollable_style())
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(340.0)),
    )
    .padding(10)
    .width(iced::Length::Fill)
    .style(crate::theme::terminal_panel_style())
    .into()
}
