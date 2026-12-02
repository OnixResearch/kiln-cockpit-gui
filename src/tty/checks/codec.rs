//! VT/ANSI keyboard encoding unit tests.

#[test]
fn encodes_printable_and_ctrl_keys() {
    // Printable ASCII & UTF-8.
    assert_eq!(
        crate::tty::encode_iced_key_to_vt(
            &iced::keyboard::Key::Character("a".into()),
            iced::keyboard::Modifiers::empty(),
            Some("a"),
        ),
        Some(b"a".to_vec())
    );
    assert_eq!(
        crate::tty::encode_iced_key_to_vt(
            &iced::keyboard::Key::Character("x".into()),
            iced::keyboard::Modifiers::ALT,
            Some("x"),
        ),
        Some(b"\x1bx".to_vec())
    );

    // Ctrl+A .. Ctrl+Z -> 0x01 .. 0x1A.
    assert_eq!(
        crate::tty::encode_iced_key_to_vt(
            &iced::keyboard::Key::Character("a".into()),
            iced::keyboard::Modifiers::CTRL,
            None,
        ),
        Some(vec![0x01])
    );
    assert_eq!(
        crate::tty::encode_iced_key_to_vt(
            &iced::keyboard::Key::Character("c".into()),
            iced::keyboard::Modifiers::CTRL,
            None,
        ),
        Some(vec![0x03])
    );
    assert_eq!(
        crate::tty::encode_iced_key_to_vt(
            &iced::keyboard::Key::Character("z".into()),
            iced::keyboard::Modifiers::CTRL,
            None,
        ),
        Some(vec![0x1a])
    );
}

#[test]
fn encodes_named_editing_keys() {
    let cases = [
        (
            iced::keyboard::key::Named::Enter,
            iced::keyboard::Modifiers::empty(),
            b"\r".as_slice(),
        ),
        (
            iced::keyboard::key::Named::Backspace,
            iced::keyboard::Modifiers::empty(),
            b"\x7f".as_slice(),
        ),
        (
            iced::keyboard::key::Named::Tab,
            iced::keyboard::Modifiers::empty(),
            b"\t".as_slice(),
        ),
        (
            iced::keyboard::key::Named::Tab,
            iced::keyboard::Modifiers::SHIFT,
            b"\x1b[Z".as_slice(),
        ),
        (
            iced::keyboard::key::Named::Escape,
            iced::keyboard::Modifiers::empty(),
            b"\x1b".as_slice(),
        ),
    ];
    for (named, mods, expected) in cases {
        assert_eq!(
            crate::tty::encode_iced_key_to_vt(&iced::keyboard::Key::Named(named), mods, None),
            Some(expected.to_vec())
        );
    }
}

#[test]
fn encodes_named_navigation_keys() {
    let cases = [
        (iced::keyboard::key::Named::ArrowUp, b"\x1b[A".as_slice()),
        (iced::keyboard::key::Named::ArrowDown, b"\x1b[B".as_slice()),
        (iced::keyboard::key::Named::ArrowRight, b"\x1b[C".as_slice()),
        (iced::keyboard::key::Named::ArrowLeft, b"\x1b[D".as_slice()),
        (iced::keyboard::key::Named::Home, b"\x1b[H".as_slice()),
        (iced::keyboard::key::Named::End, b"\x1b[F".as_slice()),
        (iced::keyboard::key::Named::PageUp, b"\x1b[5~".as_slice()),
        (iced::keyboard::key::Named::PageDown, b"\x1b[6~".as_slice()),
    ];
    for (named, expected) in cases {
        assert_eq!(
            crate::tty::encode_iced_key_to_vt(
                &iced::keyboard::Key::Named(named),
                iced::keyboard::Modifiers::empty(),
                None,
            ),
            Some(expected.to_vec())
        );
    }
}

#[test]
fn rejects_unidentified_and_unmapped_ctrl_keys() {
    // Negative cases: Unidentified or bare Ctrl+number without mapping returns None.
    assert_eq!(
        crate::tty::encode_iced_key_to_vt(
            &iced::keyboard::Key::Unidentified,
            iced::keyboard::Modifiers::empty(),
            None,
        ),
        None
    );
    assert_eq!(
        crate::tty::encode_iced_key_to_vt(
            &iced::keyboard::Key::Character("1".into()),
            iced::keyboard::Modifiers::CTRL,
            None,
        ),
        None
    );
}
