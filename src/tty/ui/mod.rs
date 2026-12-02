//! `iced::widget::canvas::Program` implementation for the embedded Rio terminal grid.

mod codec;
mod dispatch;
pub(crate) mod layout;
mod paint;
mod typing;

pub use codec::encode_iced_key_to_vt;
pub use layout::{
    extract_selection_text, grid_size_for_bounds, normalize_selection, point_to_cell,
};

/// Internal state stored by `iced::widget::canvas` to detect resize transitions,
/// text drag selection, and scrollbar drags.
#[derive(Debug, Default)]
pub struct RioCanvasState {
    last_cols: u16,
    last_rows: u16,
    selection_anchor: Option<(u16, u16)>,
    selection_end: Option<(u16, u16)>,
    is_selecting: bool,
    is_dragging_scrollbar: bool,
}

impl RioCanvasState {
    fn active_selection(&self) -> Option<((u16, u16), (u16, u16))> {
        match (self.selection_anchor, self.selection_end) {
            (Some(a), Some(b)) if a != b => Some(crate::tty::normalize_selection(a, b)),
            _ => None,
        }
    }
}

/// Crisp Catppuccin Mocha `#11111B` Berkeley Mono cell-grid canvas renderer for
/// [`kiln_rio_terminal::TerminalGrid`].
pub struct RioTerminalCanvas<'a, Message> {
    pub grid: &'a kiln_rio_terminal::TerminalGrid,
    pub history_size: usize,
    pub display_offset: usize,
    pub interactive: bool,
    pub focused: bool,
    pub cursor_blink_on: bool,
    pub font_normal: iced::Font,
    pub font_bold: iced::Font,
    pub font_italic: iced::Font,
    pub font_bold_italic: iced::Font,
    pub on_action: fn(crate::tty::model::RioTerminalAction) -> Message,
}

impl<Message> iced::widget::canvas::Program<Message> for RioTerminalCanvas<'_, Message> {
    type State = RioCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: iced::widget::canvas::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> (iced::widget::canvas::event::Status, Option<Message>) {
        // Process interactive mouse/keyboard input FIRST so a layout resize never drops
        // a user click, scroll, or keystroke.
        if let Some(res) = dispatch::handle_event(self, state, event, bounds, cursor) {
            return res;
        }
        let (cols, rows) = crate::tty::grid_size_for_bounds(bounds.size());
        if cols != state.last_cols || rows != state.last_rows {
            state.last_cols = cols;
            state.last_rows = rows;
            return (
                iced::widget::canvas::event::Status::Ignored,
                Some((self.on_action)(
                    crate::tty::model::RioTerminalAction::Resized { cols, rows },
                )),
            );
        }
        (iced::widget::canvas::event::Status::Ignored, None)
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        paint::render_terminal(self, state, renderer, bounds)
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if state.is_dragging_scrollbar {
            return iced::mouse::Interaction::Grabbing;
        }
        if let Some(pos) = cursor.position_in(bounds) {
            if layout::is_over_scrollbar(pos, bounds, self.history_size) {
                iced::mouse::Interaction::Pointer
            } else {
                iced::mouse::Interaction::Text
            }
        } else {
            iced::mouse::Interaction::None
        }
    }
}
