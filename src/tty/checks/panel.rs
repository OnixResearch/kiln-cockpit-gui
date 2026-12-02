//! Canvas mouse click, initial resize, and Ctrl+Shift copy/paste tests.

use iced::widget::canvas::Program;

pub(super) fn make_canvas(
    session: &crate::tty::HcRioSession,
    is_interactive: bool,
    is_focused: bool,
) -> crate::tty::RioTerminalCanvas<'_, crate::tty::RioTerminalAction> {
    crate::tty::RioTerminalCanvas {
        grid: &session.grid,
        history_size: session.history_size,
        display_offset: session.display_offset,
        interactive: is_interactive,
        focused: is_focused,
        cursor_blink_on: true,
        font_normal: iced::Font::MONOSPACE,
        font_bold: iced::Font::MONOSPACE,
        font_italic: iced::Font::MONOSPACE,
        font_bold_italic: iced::Font::MONOSPACE,
        on_action: |a| a,
    }
}

pub(super) fn send_key(
    prog: &crate::tty::RioTerminalCanvas<'_, crate::tty::RioTerminalAction>,
    state: &mut crate::tty::RioCanvasState,
    key: iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> (
    iced::widget::canvas::event::Status,
    Option<crate::tty::RioTerminalAction>,
) {
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(900.0, 460.0));
    let cursor = iced::mouse::Cursor::Available(iced::Point::new(100.0, 100.0));
    prog.update(
        state,
        iced::widget::canvas::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers,
            text: None,
        }),
        bounds,
        cursor,
    )
}

pub(super) fn make_sample_session(sample_output: &str) -> Result<crate::tty::HcRioSession, String> {
    crate::tty::HcRioSession::new_headless_http_snapshot(&crate::tty::HeadlessSnapshotSpec {
        machine: "britton-desktop",
        pane_id: "t11",
        connection_id: "all",
        cols: 80,
        rows: 24,
        sample_output,
    })
}

#[test]
fn canvas_update_never_drops_click_or_key_on_initial_resize() -> Result<(), String> {
    let session = make_sample_session("hello world\r\n")?;
    let program = make_canvas(&session, true, false);
    let mut state = crate::tty::RioCanvasState::default();
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(900.0, 460.0));
    let cursor = iced::mouse::Cursor::Available(iced::Point::new(100.0, 100.0));

    // First event is a click while state.last_cols == 0: MUST deliver FocusChanged(true), not swallow it!
    let (status, msg) = program.update(
        &mut state,
        iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        )),
        bounds,
        cursor,
    );
    assert_eq!(status, iced::widget::canvas::event::Status::Captured);
    assert_eq!(msg, Some(crate::tty::RioTerminalAction::FocusChanged(true)));

    // Release mouse so subsequent CursorMoved isn't captured by drag selection.
    let (_rel_status, _rel_msg) = program.update(
        &mut state,
        iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
        bounds,
        cursor,
    );

    // Subsequent non-input event emits the pending Resized action cleanly.
    let (_move_status, resize_msg) = program.update(
        &mut state,
        iced::widget::canvas::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: iced::Point::new(100.0, 100.0),
        }),
        bounds,
        cursor,
    );
    let Some(crate::tty::RioTerminalAction::Resized { cols, rows }) = resize_msg else {
        return Err(format!("expected Resized action, got {resize_msg:?}"));
    };
    assert!(cols >= 100);
    assert!(rows >= 20);
    Ok(())
}

#[test]
fn canvas_ctrl_shift_copy_paste_never_leaks_sigint() -> Result<(), String> {
    let session = make_sample_session("alpha beta\r\ngamma delta\r\n")?;
    let interactive_prog = make_canvas(&session, true, true);
    let mut state = crate::tty::RioCanvasState::default();

    let (st, msg) = send_key(
        &interactive_prog,
        &mut state,
        iced::keyboard::Key::Character("c".into()),
        iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT,
    );
    assert_eq!(st, iced::widget::canvas::event::Status::Captured);
    assert_eq!(
        msg,
        Some(crate::tty::RioTerminalAction::CopyRequested(None))
    );

    let (st, msg) = send_key(
        &interactive_prog,
        &mut state,
        iced::keyboard::Key::Character("v".into()),
        iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT,
    );
    assert_eq!(st, iced::widget::canvas::event::Status::Captured);
    assert_eq!(msg, Some(crate::tty::RioTerminalAction::PasteRequested));

    // Bare Ctrl+V sends literal 0x16; bare Ctrl+C sends 0x03.
    assert_eq!(
        send_key(
            &interactive_prog,
            &mut state,
            iced::keyboard::Key::Character("v".into()),
            iced::keyboard::Modifiers::CTRL,
        ),
        (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::tty::RioTerminalAction::KeyInput(vec![0x16])),
        )
    );
    assert_eq!(
        send_key(
            &interactive_prog,
            &mut state,
            iced::keyboard::Key::Character("c".into()),
            iced::keyboard::Modifiers::CTRL,
        ),
        (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::tty::RioTerminalAction::KeyInput(vec![0x03])),
        )
    );
    Ok(())
}
