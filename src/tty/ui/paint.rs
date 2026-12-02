//! Canvas cell-grid, cursor, decoration, and scrollbar rendering helpers.

#[derive(Clone, Copy)]
struct CellRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn rgb_color(rgb: [u8; 3], alpha: f32) -> iced::Color {
    iced::Color {
        r: f32::from(rgb[0]) / 255.0,
        g: f32::from(rgb[1]) / 255.0,
        b: f32::from(rgb[2]) / 255.0,
        a: alpha,
    }
}

fn solid_stroke(color: iced::Color, width: f32) -> iced::widget::canvas::Stroke<'static> {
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

pub(super) fn render_terminal<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &super::RioCanvasState,
    renderer: &iced::Renderer,
    bounds: iced::Rectangle,
) -> Vec<iced::widget::canvas::Geometry> {
    let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
    // Crisp Catppuccin Mocha #11111B surface background & border frame.
    let bg_color = rgb_color(canvas.grid.default_bg, 1.0);
    frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), bg_color);
    draw_border(canvas, &mut frame, bounds);
    draw_grid_cells(canvas, state, &mut frame, bounds);
    draw_scrollbar(canvas, &mut frame, bounds);
    vec![frame.into_geometry()]
}

fn draw_border<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    frame: &mut iced::widget::canvas::Frame,
    bounds: iced::Rectangle,
) {
    let border_color = if canvas.interactive && canvas.focused {
        rgb_color(kiln_rio_terminal::CATPPUCCIN_BLUE, 0.95)
    } else if canvas.focused {
        rgb_color(kiln_rio_terminal::CATPPUCCIN_OVERLAY0, 0.9)
    } else {
        rgb_color(kiln_rio_terminal::CATPPUCCIN_SURFACE0, 1.0)
    };
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(
            iced::Point::new(0.5, 0.5),
            iced::Size::new(
                (bounds.width - 1.0).max(1.0),
                (bounds.height - 1.0).max(1.0),
            ),
        ),
        solid_stroke(border_color, 1.0),
    );
}

fn draw_grid_cells<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &super::RioCanvasState,
    frame: &mut iced::widget::canvas::Frame,
    bounds: iced::Rectangle,
) {
    let (visible_cols, visible_rows) = super::layout::grid_size_for_bounds(bounds.size());
    let cols_to_draw = canvas.grid.columns.min(visible_cols);
    let rows_to_draw = canvas.grid.rows.min(visible_rows);
    let selection = state.active_selection();

    for row in 0..rows_to_draw {
        for col in 0..cols_to_draw {
            let Some(cell) = canvas.grid.cell(row, col) else {
                continue;
            };
            if cell.wide_spacer {
                continue;
            }
            draw_single_cell(canvas, frame, cell, (row, col), selection);
        }
    }
}

fn draw_single_cell<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    frame: &mut iced::widget::canvas::Frame,
    cell: &kiln_rio_terminal::GridCell,
    pos: (u16, u16),
    selection: Option<((u16, u16), (u16, u16))>,
) {
    let (row, col) = pos;
    let span_cols = if cell.wide { 2.0 } else { 1.0 };
    let rect = CellRect {
        x: (crate::tty::model::CANVAS_PADDING_X + f32::from(col) * crate::tty::model::CELL_WIDTH)
            .floor(),
        y: (crate::tty::model::CANVAS_PADDING_Y + f32::from(row) * crate::tty::model::CELL_HEIGHT)
            .floor(),
        w: (crate::tty::model::CELL_WIDTH * span_cols).ceil(),
        h: crate::tty::model::CELL_HEIGHT.ceil(),
    };
    if cell.bg != canvas.grid.default_bg {
        frame.fill_rectangle(
            iced::Point::new(rect.x, rect.y),
            iced::Size::new(rect.w, rect.h),
            rgb_color(cell.bg, 1.0),
        );
    }
    if let Some((sel_start, sel_end)) = selection
        && super::layout::cell_in_selection(row, col, sel_start, sel_end)
    {
        frame.fill_rectangle(
            iced::Point::new(rect.x, rect.y),
            iced::Size::new(rect.w, rect.h),
            rgb_color(kiln_rio_terminal::CATPPUCCIN_BLUE, 0.30),
        );
    }
    let is_cursor_cell = canvas
        .grid
        .cursor
        .is_some_and(|cur| cur.visible && cur.row == row && cur.col == col);
    // `kiln-rio-terminal` already resolves SGR dim + inverse on `cell.fg`, so avoid double-dimming.
    let mut fg_color = rgb_color(cell.fg, 1.0);
    if is_cursor_cell {
        fg_color = draw_cell_cursor(canvas, frame, rect, fg_color);
    }
    draw_cell_text(canvas, frame, cell, rect, fg_color);
    draw_cell_decorations(frame, cell, rect, fg_color);
}

fn draw_cell_cursor<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    frame: &mut iced::widget::canvas::Frame,
    rect: CellRect,
    fg_color: iced::Color,
) -> iced::Color {
    if canvas.interactive && canvas.focused && canvas.cursor_blink_on {
        frame.fill_rectangle(
            iced::Point::new(rect.x, rect.y),
            iced::Size::new(rect.w, rect.h),
            rgb_color(kiln_rio_terminal::CATPPUCCIN_BLUE, 1.0),
        );
        return rgb_color(canvas.grid.default_bg, 1.0);
    }
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(
            iced::Point::new(rect.x + 0.5, rect.y + 0.5),
            iced::Size::new((rect.w - 1.0).max(1.0), (rect.h - 1.0).max(1.0)),
        ),
        solid_stroke(rgb_color(kiln_rio_terminal::CATPPUCCIN_BLUE, 0.72), 1.0),
    );
    fg_color
}

fn draw_cell_text<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    frame: &mut iced::widget::canvas::Frame,
    cell: &kiln_rio_terminal::GridCell,
    rect: CellRect,
    fg_color: iced::Color,
) {
    if cell.text == " " || cell.text.is_empty() {
        return;
    }
    let font = match (cell.bold, cell.italic) {
        (true, true) => canvas.font_bold_italic,
        (true, false) => canvas.font_bold,
        (false, true) => canvas.font_italic,
        (false, false) => canvas.font_normal,
    };
    frame.fill_text(iced::widget::canvas::Text {
        content: cell.text.clone(),
        position: iced::Point::new(rect.x, rect.y),
        color: fg_color,
        size: iced::Pixels(crate::tty::TERMINAL_FONT_SIZE),
        line_height: iced::widget::text::LineHeight::Absolute(iced::Pixels(
            crate::tty::model::CELL_HEIGHT,
        )),
        font,
        horizontal_alignment: iced::alignment::Horizontal::Left,
        vertical_alignment: iced::alignment::Vertical::Top,
        shaping: iced::widget::text::Shaping::Advanced,
    });
}

fn draw_cell_decorations(
    frame: &mut iced::widget::canvas::Frame,
    cell: &kiln_rio_terminal::GridCell,
    rect: CellRect,
    fg_color: iced::Color,
) {
    if cell.underline {
        frame.fill_rectangle(
            iced::Point::new(rect.x, rect.y + crate::tty::model::CELL_HEIGHT - 2.0),
            iced::Size::new(rect.w, 1.0),
            fg_color,
        );
    }
    if cell.strikethrough {
        frame.fill_rectangle(
            iced::Point::new(rect.x, rect.y + crate::tty::model::CELL_HEIGHT * 0.52),
            iced::Size::new(rect.w, 1.0),
            fg_color,
        );
    }
}

fn draw_scrollbar<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    frame: &mut iced::widget::canvas::Frame,
    bounds: iced::Rectangle,
) {
    let track_h = (bounds.height - 2.0 * crate::tty::model::CANVAS_PADDING_Y).max(0.0);
    let Some((thumb_y, thumb_h)) = super::layout::scrollbar_thumb_metrics(
        track_h,
        canvas.grid.rows,
        canvas.history_size,
        canvas.display_offset,
    ) else {
        return;
    };
    let track_x = (bounds.width - crate::tty::model::SCROLLBAR_TRACK_WIDTH - 4.0).max(1.0);
    frame.fill_rectangle(
        iced::Point::new(track_x, crate::tty::model::CANVAS_PADDING_Y),
        iced::Size::new(crate::tty::model::SCROLLBAR_TRACK_WIDTH, track_h),
        rgb_color(kiln_rio_terminal::CATPPUCCIN_SURFACE0, 0.55),
    );
    let thumb_color = if canvas.display_offset > 0 {
        rgb_color(kiln_rio_terminal::CATPPUCCIN_BLUE, 0.90)
    } else {
        rgb_color(kiln_rio_terminal::CATPPUCCIN_OVERLAY0, 0.80)
    };
    frame.fill_rectangle(
        iced::Point::new(track_x, crate::tty::model::CANVAS_PADDING_Y + thumb_y),
        iced::Size::new(crate::tty::model::SCROLLBAR_TRACK_WIDTH, thumb_h),
        thumb_color,
    );
}
