//! Pure cell-grid geometry, selection normalization/extraction, and scrollbar thumb math.

/// Compute `(cols, rows)` cell geometry from canvas pixel dimensions,
/// reserving a right gutter for the scrollback scrollbar.
#[must_use]
pub fn grid_size_for_bounds(size: iced::Size) -> (u16, u16) {
    if !size.width.is_finite() || !size.height.is_finite() {
        return (
            kiln_rio_terminal::DEFAULT_COLUMNS,
            kiln_rio_terminal::DEFAULT_ROWS,
        );
    }
    let usable_w = (size.width
        - 2.0 * crate::tty::CANVAS_PADDING_X
        - crate::tty::model::SCROLLBAR_GUTTER_WIDTH)
        .max(crate::tty::CELL_WIDTH * f32::from(kiln_rio_terminal::MIN_SIDE));
    let usable_h = (size.height - 2.0 * crate::tty::CANVAS_PADDING_Y)
        .max(crate::tty::CELL_HEIGHT * f32::from(kiln_rio_terminal::MIN_SIDE));
    let cols_clamped = (usable_w / crate::tty::CELL_WIDTH).floor().clamp(
        f32::from(kiln_rio_terminal::MIN_SIDE),
        f32::from(kiln_rio_terminal::MAX_COLUMNS),
    );
    let rows_clamped = (usable_h / crate::tty::CELL_HEIGHT).floor().clamp(
        f32::from(kiln_rio_terminal::MIN_SIDE),
        f32::from(kiln_rio_terminal::MAX_ROWS),
    );
    let Ok(cols) = u16::try_from(cols_clamped as u32) else {
        return (
            kiln_rio_terminal::DEFAULT_COLUMNS,
            kiln_rio_terminal::DEFAULT_ROWS,
        );
    };
    let Ok(rows) = u16::try_from(rows_clamped as u32) else {
        return (
            kiln_rio_terminal::DEFAULT_COLUMNS,
            kiln_rio_terminal::DEFAULT_ROWS,
        );
    };
    (cols, rows)
}

/// Convert a canvas-local pixel point into a clamped `(row, col)` cell coordinate.
#[must_use]
pub fn point_to_cell(
    pos: iced::Point,
    grid: &kiln_rio_terminal::TerminalGrid,
) -> Option<(u16, u16)> {
    if grid.columns == 0 || grid.rows == 0 || !pos.x.is_finite() || !pos.y.is_finite() {
        return None;
    }
    let col_f = ((pos.x - crate::tty::model::CANVAS_PADDING_X) / crate::tty::model::CELL_WIDTH)
        .floor()
        .clamp(0.0, f32::from(grid.columns.saturating_sub(1)));
    let row_f = ((pos.y - crate::tty::model::CANVAS_PADDING_Y) / crate::tty::model::CELL_HEIGHT)
        .floor()
        .clamp(0.0, f32::from(grid.rows.saturating_sub(1)));
    let col = u16::try_from(col_f as u32).ok()?;
    let row = u16::try_from(row_f as u32).ok()?;
    Some((row, col))
}

/// Normalize two `(row, col)` selection endpoints into `(start, end)` in reading order.
#[must_use]
pub fn normalize_selection(a: (u16, u16), b: (u16, u16)) -> ((u16, u16), (u16, u16)) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Return whether `(row, col)` lies inclusively inside the normalized selection `(start, end)`.
#[must_use]
pub(super) fn cell_in_selection(row: u16, col: u16, start: (u16, u16), end: (u16, u16)) -> bool {
    let pos = (row, col);
    pos >= start && pos <= end
}

/// Extract plain text across the inclusive `(anchor..=end)` cell range of `grid`,
/// skipping wide-character spacers and trimming trailing spaces on each line.
#[must_use]
pub fn extract_selection_text(
    grid: &kiln_rio_terminal::TerminalGrid,
    anchor: (u16, u16),
    end: (u16, u16),
) -> String {
    if grid.columns == 0 || grid.rows == 0 {
        return String::new();
    }
    let ((start_row, start_col), (end_row, end_col)) = normalize_selection(anchor, end);
    let max_row = grid.rows.saturating_sub(1);
    let max_col = grid.columns.saturating_sub(1);
    let r0 = start_row.min(max_row);
    let r1 = end_row.min(max_row);
    let mut lines = Vec::with_capacity(usize::from(r1.saturating_sub(r0)) + 1);
    for row in r0..=r1 {
        let c0 = if row == r0 { start_col.min(max_col) } else { 0 };
        let c1 = if row == r1 {
            end_col.min(max_col)
        } else {
            max_col
        };
        let mut line = String::with_capacity(usize::from(c1.saturating_sub(c0)) + 1);
        for col in c0..=c1 {
            let Some(cell) = grid.cell(row, col) else {
                break;
            };
            if cell.wide_spacer {
                continue;
            }
            line.push_str(&cell.text);
        }
        line.truncate(line.trim_end().len());
        lines.push(line);
    }
    lines.join("\n")
}

/// Compute `(thumb_offset_y, thumb_height)` along a scrollbar track of `track_height` pixels.
/// Returns `None` when there is no scrollback history (`history_size == 0`).
#[must_use]
pub(crate) fn scrollbar_thumb_metrics(
    track_height: f32,
    rows: u16,
    history_size: usize,
    display_offset: usize,
) -> Option<(f32, f32)> {
    if history_size == 0
        || !track_height.is_finite()
        || track_height <= crate::tty::model::SCROLLBAR_MIN_THUMB_HEIGHT
    {
        return None;
    }
    let visible = usize::from(rows.max(1));
    let total = visible.saturating_add(history_size);
    let thumb_h = ((visible as f32 / total as f32) * track_height)
        .clamp(crate::tty::model::SCROLLBAR_MIN_THUMB_HEIGHT, track_height);
    let max_travel = (track_height - thumb_h).max(0.0);
    let clamped_offset = display_offset.min(history_size);
    // display_offset == 0 -> bottom of track; display_offset == history_size -> top of track.
    let frac_from_top = 1.0 - (clamped_offset as f32 / history_size as f32);
    let thumb_y = (frac_from_top * max_travel).clamp(0.0, max_travel);
    Some((thumb_y, thumb_h))
}

pub(super) fn is_over_scrollbar(
    pos: iced::Point,
    bounds: iced::Rectangle,
    history_size: usize,
) -> bool {
    history_size > 0
        && pos.x >= (bounds.width - crate::tty::model::SCROLLBAR_GUTTER_WIDTH - 4.0).max(0.0)
}

pub(super) fn scroll_delta_for_track_y(
    local_y: f32,
    bounds_h: f32,
    history_size: usize,
    current_offset: usize,
) -> i32 {
    if history_size == 0 {
        return 0;
    }
    let track_h = (bounds_h - 2.0 * crate::tty::model::CANVAS_PADDING_Y).max(1.0);
    let frac = ((local_y - crate::tty::model::CANVAS_PADDING_Y) / track_h).clamp(0.0, 1.0);
    // Top of track (frac=0) -> history_size; bottom (frac=1) -> 0.
    let target_offset = ((1.0 - frac) * history_size as f32).round() as usize;
    let clamped_target = target_offset.min(history_size);
    let abs_diff = clamped_target
        .abs_diff(current_offset)
        .min(kiln_rio_terminal::MAX_SCROLLBACK_LINES);
    let Ok(magnitude) = i32::try_from(abs_diff) else {
        return 0;
    };
    if clamped_target >= current_offset {
        magnitude
    } else {
        -magnitude
    }
}
