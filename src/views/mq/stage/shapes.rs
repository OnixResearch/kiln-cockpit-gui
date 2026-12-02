//! Reusable 0px square canvas drawing primitives for the speculative merge-train strip.

pub(super) struct HeaderStripSpec<'a> {
    pub(super) pos: iced::Point,
    pub(super) width: f32,
    pub(super) title: &'a str,
    pub(super) accent: Option<iced::Color>,
}

pub(super) fn draw_panel_box(
    frame: &mut iced::widget::canvas::Frame,
    pos: iced::Point,
    size: iced::Size,
    fill: iced::Color,
    border: iced::Color,
) {
    frame.fill_rectangle(pos, size, fill);
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(pos, size),
        crate::theme::solid_stroke(border, 1.0),
    );
}

pub(super) fn draw_header_strip(
    frame: &mut iced::widget::canvas::Frame,
    spec: &HeaderStripSpec<'_>,
    p: crate::theme::KilnPalette,
) {
    let strip_h = 22.0;
    frame.fill_rectangle(spec.pos, iced::Size::new(spec.width, strip_h), p.accent);
    if let Some(acc) = spec.accent {
        frame.fill_rectangle(spec.pos, iced::Size::new(3.0, strip_h), acc);
    }
    frame.stroke(
        &iced::widget::canvas::Path::line(
            iced::Point::new(spec.pos.x, spec.pos.y + strip_h),
            iced::Point::new(spec.pos.x + spec.width, spec.pos.y + strip_h),
        ),
        crate::theme::solid_stroke(p.border, 1.0),
    );
    frame.fill_text(crate::theme::aligned_canvas_text(
        crate::theme::canvas_text(
            spec.title.to_owned(),
            iced::Point::new(spec.pos.x + 8.0, spec.pos.y + strip_h * 0.5),
            p.foreground,
            iced::Pixels(9.5),
            crate::views::FONT_MONO_BOLD,
        ),
        iced::alignment::Horizontal::Left,
        iced::alignment::Vertical::Center,
    ));
}

pub(super) fn draw_mono_text(
    frame: &mut iced::widget::canvas::Frame,
    content: &str,
    pos: iced::Point,
    style: (f32, bool),
    color: iced::Color,
) {
    let (size, is_bold) = style;
    let font = if is_bold {
        crate::views::FONT_MONO_BOLD
    } else {
        crate::views::FONT_MONO
    };
    frame.fill_text(crate::theme::aligned_canvas_text(
        crate::theme::canvas_text(content.to_owned(), pos, color, iced::Pixels(size), font),
        iced::alignment::Horizontal::Left,
        iced::alignment::Vertical::Center,
    ));
}

pub(super) fn draw_arrow(
    frame: &mut iced::widget::canvas::Frame,
    x1: f32,
    x2: f32,
    y: f32,
    color: iced::Color,
) {
    frame.stroke(
        &iced::widget::canvas::Path::line(iced::Point::new(x1, y), iced::Point::new(x2, y)),
        crate::theme::solid_stroke(color, 1.5),
    );
    let tip = iced::widget::canvas::Path::new(|b| {
        b.move_to(iced::Point::new(x2 - 5.0, y - 4.0));
        b.line_to(iced::Point::new(x2, y));
        b.line_to(iced::Point::new(x2 - 5.0, y + 4.0));
    });
    frame.stroke(&tip, crate::theme::solid_stroke(color, 1.5));
}
