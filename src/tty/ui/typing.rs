//! Keyboard event dispatch and terminal shortcut routing for [`super::RioTerminalCanvas`].

pub(super) fn handle_keyboard_event<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &super::RioCanvasState,
    kbd_event: iced::keyboard::Event,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    match kbd_event {
        iced::keyboard::Event::KeyPressed {
            key,
            modifiers,
            text,
            ..
        } => {
            if !canvas.focused {
                return None;
            }
            handle_key_pressed(canvas, state, &key, modifiers, text.as_deref())
        }
        iced::keyboard::Event::KeyReleased { .. } | iced::keyboard::Event::ModifiersChanged(_) => {
            None
        }
    }
}

fn handle_key_pressed<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &super::RioCanvasState,
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
    text: Option<&str>,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    // Ctrl+Shift+C copies selection (or visible viewport) in BOTH Observe & Interactive
    // modes, and NEVER leaks SIGINT (0x03) to the terminal!
    if modifiers.control()
        && modifiers.shift()
        && matches!(key, iced::keyboard::Key::Character(ch) if ch.eq_ignore_ascii_case("c"))
    {
        let copied = state
            .active_selection()
            .map(|(a, b)| super::layout::extract_selection_text(canvas.grid, a, b))
            .filter(|s| !s.is_empty());
        return Some((
            iced::widget::canvas::event::Status::Captured,
            Some((canvas.on_action)(
                crate::tty::model::RioTerminalAction::CopyRequested(copied),
            )),
        ));
    }
    if canvas.interactive
        && modifiers.control()
        && modifiers.shift()
        && matches!(key, iced::keyboard::Key::Character(ch) if ch.eq_ignore_ascii_case("v"))
    {
        return Some((
            iced::widget::canvas::event::Status::Captured,
            Some((canvas.on_action)(
                crate::tty::model::RioTerminalAction::PasteRequested,
            )),
        ));
    }
    if let Some(action) = scroll_action_for_key(canvas.interactive, key, modifiers) {
        return Some((
            iced::widget::canvas::event::Status::Captured,
            Some((canvas.on_action)(action)),
        ));
    }
    if !canvas.interactive {
        return None;
    }
    crate::tty::encode_iced_key_to_vt(key, modifiers, text).map(|bytes| {
        (
            iced::widget::canvas::event::Status::Captured,
            Some((canvas.on_action)(
                crate::tty::model::RioTerminalAction::KeyInput(bytes),
            )),
        )
    })
}

fn scroll_action_for_key(
    is_interactive: bool,
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<crate::tty::model::RioTerminalAction> {
    if (modifiers.shift() || !is_interactive)
        && matches!(
            key,
            iced::keyboard::Key::Named(iced::keyboard::key::Named::PageUp)
        )
    {
        return Some(crate::tty::model::RioTerminalAction::ScrollLines(
            crate::tty::model::PAGE_SCROLL_LINES,
        ));
    }
    if (modifiers.shift() || !is_interactive)
        && matches!(
            key,
            iced::keyboard::Key::Named(iced::keyboard::key::Named::PageDown)
        )
    {
        return Some(crate::tty::model::RioTerminalAction::ScrollLines(
            -crate::tty::model::PAGE_SCROLL_LINES,
        ));
    }
    if modifiers.shift()
        && matches!(
            key,
            iced::keyboard::Key::Named(iced::keyboard::key::Named::End)
        )
    {
        return Some(crate::tty::model::RioTerminalAction::ScrollToBottom);
    }
    None
}
