//! ANSI color, text attribute, selection extraction, and scrollbar metrics tests.

const ANSI_SAMPLE: &str = concat!(
    "\x1b[1;31mB\x1b[0m",
    "\x1b[2;32mD\x1b[0m",
    "\x1b[3;4;9mS\x1b[0m",
    "\x1b[38;5;196;48;5;21m8\x1b[0m",
    "\x1b[38;2;12;34;56;48;2;78;90;12mT\x1b[0m",
    "\x1b[7mI\x1b[0m\r\n",
    "line-2\r\nline-3\r\nline-4\r\nline-5",
);

fn sample_session() -> Result<crate::tty::HcRioSession, String> {
    crate::tty::HcRioSession::new_headless_http_snapshot(&crate::tty::HeadlessSnapshotSpec {
        machine: "aspen3",
        pane_id: "t2p",
        connection_id: "all",
        cols: 30,
        rows: 3,
        sample_output: ANSI_SAMPLE,
    })
}

#[test]
fn ansi_scrollback_cursor_and_scrollbar_metrics() -> Result<(), String> {
    let mut session = sample_session()?;

    assert!(session.history_size >= 2);
    assert_eq!(session.display_offset, 0);
    let bottom_thumb =
        crate::tty::ui::layout::scrollbar_thumb_metrics(200.0, 3, session.history_size, 0);
    let Some((bottom_y, _bottom_h)) = bottom_thumb else {
        return Err("expected bottom scrollbar thumb metrics".to_owned());
    };

    session.scroll(2);
    assert_eq!(session.display_offset, 2);
    let top_thumb =
        crate::tty::ui::layout::scrollbar_thumb_metrics(200.0, 3, session.history_size, 2);
    let Some((top_y, _top_h)) = top_thumb else {
        return Err("expected top scrollbar thumb metrics".to_owned());
    };
    assert!(
        top_y < bottom_y,
        "scrolling up must move thumb toward top: top={top_y} bottom={bottom_y}"
    );

    // Scroll back to bottom restores cursor visibility.
    session.scroll_to_bottom();
    assert_eq!(session.display_offset, 0);
    assert!(session.grid.cursor.is_some());
    Ok(())
}

#[test]
fn ansi_colors_attributes_and_selection_extraction() -> Result<(), String> {
    let mut session = sample_session()?;
    session.scroll(2);

    let Some(c0) = session.grid.cell(0, 0) else {
        return Err("missing cell (0, 0)".to_owned());
    };
    assert!(c0.bold);
    assert_eq!(
        Some(c0.fg),
        kiln_rio_terminal::CATPPUCCIN_ANSI.get(9).copied()
    );

    let Some(c1) = session.grid.cell(0, 1) else {
        return Err("missing cell (0, 1)".to_owned());
    };
    assert!(c1.dim);

    let Some(c2) = session.grid.cell(0, 2) else {
        return Err("missing cell (0, 2)".to_owned());
    };
    assert!(c2.italic);
    assert!(c2.underline);
    assert!(c2.strikethrough);

    let Some(c3) = session.grid.cell(0, 3) else {
        return Err("missing cell (0, 3)".to_owned());
    };
    assert_eq!(c3.fg, [255, 0, 0]);
    assert_eq!(c3.bg, [0, 0, 255]);

    let Some(c4) = session.grid.cell(0, 4) else {
        return Err("missing cell (0, 4)".to_owned());
    };
    assert_eq!(c4.fg, [12, 34, 56]);
    assert_eq!(c4.bg, [78, 90, 12]);

    let Some(c5) = session.grid.cell(0, 5) else {
        return Err("missing cell (0, 5)".to_owned());
    };
    assert_eq!(c5.fg, kiln_rio_terminal::DEFAULT_BG);
    assert_eq!(c5.bg, kiln_rio_terminal::DEFAULT_FG);

    // Forward and reverse selection extraction.
    assert_eq!(
        crate::tty::extract_selection_text(&session.grid, (0, 0), (0, 5)),
        "BDS8TI"
    );
    assert_eq!(
        crate::tty::extract_selection_text(&session.grid, (0, 5), (0, 0)),
        "BDS8TI"
    );
    assert_eq!(
        crate::tty::extract_selection_text(&session.grid, (0, 0), (1, 5)),
        "BDS8TI\nline-2"
    );
    Ok(())
}

#[test]
fn non_finite_bounds_and_zero_history_fall_back_cleanly() {
    assert_eq!(
        crate::tty::grid_size_for_bounds(iced::Size::new(f32::NAN, f32::INFINITY)),
        (
            kiln_rio_terminal::DEFAULT_COLUMNS,
            kiln_rio_terminal::DEFAULT_ROWS,
        )
    );
    assert_eq!(
        crate::tty::ui::layout::scrollbar_thumb_metrics(200.0, 24, 0, 0),
        None
    );
}
