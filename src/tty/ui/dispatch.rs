//! Mouse and canvas event routing for [`super::RioTerminalCanvas`].

pub(super) fn handle_event<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &mut crate::tty::RioCanvasState,
    event: iced::widget::canvas::Event,
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    match event {
        iced::widget::canvas::Event::Mouse(mouse_event) => {
            handle_mouse_event(canvas, state, mouse_event, bounds, cursor)
        }
        iced::widget::canvas::Event::Keyboard(kbd_event) => {
            super::typing::handle_keyboard_event(canvas, state, kbd_event)
        }
        iced::widget::canvas::Event::Touch(_) => None,
    }
}

fn handle_mouse_event<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &mut super::RioCanvasState,
    mouse_event: iced::mouse::Event,
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    match mouse_event {
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left) => {
            handle_left_press(canvas, state, bounds, cursor)
        }
        iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right
            | iced::mouse::Button::Middle
            | iced::mouse::Button::Back
            | iced::mouse::Button::Forward
            | iced::mouse::Button::Other(_),
        ) => None,
        iced::mouse::Event::CursorMoved { .. } => {
            handle_cursor_moved(canvas, state, bounds, cursor)
        }
        iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left) => {
            handle_left_release(canvas, state)
        }
        iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Right
            | iced::mouse::Button::Middle
            | iced::mouse::Button::Back
            | iced::mouse::Button::Forward
            | iced::mouse::Button::Other(_),
        ) => None,
        iced::mouse::Event::WheelScrolled { delta } => {
            handle_wheel_scroll(canvas, delta, bounds, cursor)
        }
        iced::mouse::Event::CursorEntered | iced::mouse::Event::CursorLeft => None,
    }
}

fn handle_left_press<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &mut super::RioCanvasState,
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    if let Some(pos) = cursor.position_in(bounds) {
        if super::layout::is_over_scrollbar(pos, bounds, canvas.history_size) {
            state.is_dragging_scrollbar = true;
            let delta = super::layout::scroll_delta_for_track_y(
                pos.y,
                bounds.height,
                canvas.history_size,
                canvas.display_offset,
            );
            let msg = (delta != 0).then(|| {
                (canvas.on_action)(crate::tty::model::RioTerminalAction::ScrollLines(delta))
            });
            return Some((iced::widget::canvas::event::Status::Captured, msg));
        }
        state.selection_anchor = crate::tty::point_to_cell(pos, canvas.grid);
        state.selection_end = state.selection_anchor;
        state.is_selecting = true;
        return Some((
            iced::widget::canvas::event::Status::Captured,
            Some((canvas.on_action)(
                crate::tty::model::RioTerminalAction::FocusChanged(true),
            )),
        ));
    }
    if canvas.focused {
        state.is_selecting = false;
        state.is_dragging_scrollbar = false;
        return Some((
            iced::widget::canvas::event::Status::Ignored,
            Some((canvas.on_action)(
                crate::tty::model::RioTerminalAction::FocusChanged(false),
            )),
        ));
    }
    None
}

fn handle_cursor_moved<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &mut super::RioCanvasState,
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    if state.is_dragging_scrollbar {
        let global_pos = cursor.position()?;
        let local_y = global_pos.y - bounds.y;
        let delta = super::layout::scroll_delta_for_track_y(
            local_y,
            bounds.height,
            canvas.history_size,
            canvas.display_offset,
        );
        let msg = (delta != 0)
            .then(|| (canvas.on_action)(crate::tty::model::RioTerminalAction::ScrollLines(delta)));
        return Some((iced::widget::canvas::event::Status::Captured, msg));
    }
    if state.is_selecting {
        if let Some(global_pos) = cursor.position() {
            let local = iced::Point::new(
                (global_pos.x - bounds.x).clamp(0.0, bounds.width),
                (global_pos.y - bounds.y).clamp(0.0, bounds.height),
            );
            state.selection_end = super::layout::point_to_cell(local, canvas.grid);
        }
        return Some((iced::widget::canvas::event::Status::Captured, None));
    }
    None
}

fn handle_left_release<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    state: &mut super::RioCanvasState,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    if state.is_dragging_scrollbar {
        state.is_dragging_scrollbar = false;
        return Some((iced::widget::canvas::event::Status::Captured, None));
    }
    if !state.is_selecting {
        return None;
    }
    state.is_selecting = false;
    let selected = state
        .active_selection()
        .map(|(a, b)| crate::tty::extract_selection_text(canvas.grid, a, b))
        .filter(|s| !s.is_empty());
    if selected.is_none() {
        state.selection_anchor = None;
        state.selection_end = None;
    }
    Some((
        iced::widget::canvas::event::Status::Captured,
        Some((canvas.on_action)(
            crate::tty::model::RioTerminalAction::SelectionChanged(selected),
        )),
    ))
}

fn handle_wheel_scroll<Message>(
    canvas: &super::RioTerminalCanvas<'_, Message>,
    delta: iced::mouse::ScrollDelta,
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
) -> Option<(iced::widget::canvas::event::Status, Option<Message>)> {
    if !cursor.is_over(bounds) {
        return None;
    }
    let lines = wheel_scroll_lines(delta);
    if lines == 0 {
        return None;
    }
    Some((
        iced::widget::canvas::event::Status::Captured,
        Some((canvas.on_action)(
            crate::tty::model::RioTerminalAction::ScrollLines(lines),
        )),
    ))
}

fn wheel_scroll_lines(delta: iced::mouse::ScrollDelta) -> i32 {
    match delta {
        iced::mouse::ScrollDelta::Lines { y, .. } => {
            if y.abs() < 0.01 {
                return 0;
            }
            let scaled = (y * crate::tty::model::WHEEL_LINES_PER_NOTCH).round() as i32;
            non_zero_scroll_step(scaled, y)
        }
        iced::mouse::ScrollDelta::Pixels { y, .. } => {
            if y.abs() < 0.5 {
                return 0;
            }
            let scaled = (y / crate::tty::model::CELL_HEIGHT).round() as i32;
            non_zero_scroll_step(scaled, y)
        }
    }
}

fn non_zero_scroll_step(scaled: i32, raw_y: f32) -> i32 {
    if scaled != 0 {
        scaled
    } else if raw_y > 0.0 {
        1
    } else {
        -1
    }
}
