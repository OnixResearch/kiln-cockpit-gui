//! Terminal control key capture, navigation keys, and Observe mode shortcut tests.

#[test]
fn canvas_captures_terminal_control_keys() -> Result<(), String> {
    let session = super::panel::make_sample_session("alpha beta\r\ngamma delta\r\n")?;
    let interactive_prog = super::panel::make_canvas(&session, true, true);
    let mut state = crate::tty::RioCanvasState::default();

    let control_cases = [
        ("d", vec![0x04]),
        ("r", vec![0x12]),
        ("f", vec![0x06]),
        ("z", vec![0x1a]),
    ];
    for (ch, expected) in control_cases {
        assert_eq!(
            super::panel::send_key(
                &interactive_prog,
                &mut state,
                iced::keyboard::Key::Character(ch.into()),
                iced::keyboard::Modifiers::CTRL,
            ),
            (
                iced::widget::canvas::event::Status::Captured,
                Some(crate::tty::RioTerminalAction::KeyInput(expected)),
            )
        );
    }
    Ok(())
}

#[test]
fn canvas_captures_terminal_editing_keys() -> Result<(), String> {
    let session = super::panel::make_sample_session("alpha beta\r\ngamma delta\r\n")?;
    let interactive_prog = super::panel::make_canvas(&session, true, true);
    let mut state = crate::tty::RioCanvasState::default();

    let editing_cases = [
        (iced::keyboard::key::Named::Tab, b"\t".as_slice()),
        (iced::keyboard::key::Named::Escape, b"\x1b".as_slice()),
        (iced::keyboard::key::Named::Backspace, b"\x7f".as_slice()),
        (iced::keyboard::key::Named::Enter, b"\r".as_slice()),
    ];
    for (named, expected) in editing_cases {
        assert_eq!(
            super::panel::send_key(
                &interactive_prog,
                &mut state,
                iced::keyboard::Key::Named(named),
                iced::keyboard::Modifiers::empty(),
            ),
            (
                iced::widget::canvas::event::Status::Captured,
                Some(crate::tty::RioTerminalAction::KeyInput(expected.to_vec())),
            )
        );
    }
    Ok(())
}

#[test]
fn canvas_captures_terminal_nav_and_scroll_keys() -> Result<(), String> {
    let session = super::panel::make_sample_session("alpha beta\r\ngamma delta\r\n")?;
    let interactive_prog = super::panel::make_canvas(&session, true, true);
    let mut state = crate::tty::RioCanvasState::default();

    let nav_cases = [
        (
            iced::keyboard::key::Named::ArrowLeft,
            iced::keyboard::Modifiers::CTRL,
            b"\x1b[1;5D".as_slice(),
        ),
        (
            iced::keyboard::key::Named::Home,
            iced::keyboard::Modifiers::empty(),
            b"\x1b[H".as_slice(),
        ),
        (
            iced::keyboard::key::Named::End,
            iced::keyboard::Modifiers::empty(),
            b"\x1b[F".as_slice(),
        ),
        (
            iced::keyboard::key::Named::PageUp,
            iced::keyboard::Modifiers::empty(),
            b"\x1b[5~".as_slice(),
        ),
        (
            iced::keyboard::key::Named::PageDown,
            iced::keyboard::Modifiers::empty(),
            b"\x1b[6~".as_slice(),
        ),
    ];
    for (named, mods, expected) in nav_cases {
        assert_eq!(
            super::panel::send_key(
                &interactive_prog,
                &mut state,
                iced::keyboard::Key::Named(named),
                mods,
            ),
            (
                iced::widget::canvas::event::Status::Captured,
                Some(crate::tty::RioTerminalAction::KeyInput(expected.to_vec())),
            )
        );
    }

    // Shift+PageUp scrolls local scrollback in Interactive mode.
    assert_eq!(
        super::panel::send_key(
            &interactive_prog,
            &mut state,
            iced::keyboard::Key::Named(iced::keyboard::key::Named::PageUp),
            iced::keyboard::Modifiers::SHIFT,
        ),
        (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::tty::RioTerminalAction::ScrollLines(
                crate::tty::model::PAGE_SCROLL_LINES,
            )),
        )
    );
    Ok(())
}

#[test]
fn canvas_observe_mode_scrolls_and_blocks_paste() -> Result<(), String> {
    let session = super::panel::make_sample_session("alpha beta\r\ngamma delta\r\n")?;
    let observe_prog = super::panel::make_canvas(&session, false, true);
    let mut state = crate::tty::RioCanvasState::default();

    assert_eq!(
        super::panel::send_key(
            &observe_prog,
            &mut state,
            iced::keyboard::Key::Character("c".into()),
            iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT,
        ),
        (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::tty::RioTerminalAction::CopyRequested(None)),
        )
    );
    assert_eq!(
        super::panel::send_key(
            &observe_prog,
            &mut state,
            iced::keyboard::Key::Named(iced::keyboard::key::Named::PageUp),
            iced::keyboard::Modifiers::empty(),
        ),
        (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::tty::RioTerminalAction::ScrollLines(
                crate::tty::model::PAGE_SCROLL_LINES,
            )),
        )
    );
    let (obs_status, obs_msg) = super::panel::send_key(
        &observe_prog,
        &mut state,
        iced::keyboard::Key::Character("v".into()),
        iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT,
    );
    assert_eq!(obs_status, iced::widget::canvas::event::Status::Ignored);
    assert!(
        !matches!(
            obs_msg,
            Some(
                crate::tty::RioTerminalAction::PasteRequested
                    | crate::tty::RioTerminalAction::KeyInput(_)
            )
        ),
        "observe mode must not paste or forward key input: {obs_msg:?}"
    );
    Ok(())
}
