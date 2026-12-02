//! Text input, code editor, and scrollable styles.

pub fn input_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    move |_theme, status| {
        let border_color = match status {
            iced::widget::text_input::Status::Focused => p.foreground,
            iced::widget::text_input::Status::Hovered => p.frame,
            iced::widget::text_input::Status::Active
            | iced::widget::text_input::Status::Disabled => p.border_emphasis,
        };
        iced::widget::text_input::Style {
            background: iced::Background::Color(p.secondary),
            border: super::tokens::square_border(border_color, 1.0),
            icon: p.muted_foreground,
            placeholder: p.muted_foreground,
            value: p.foreground,
            selection: super::tokens::hex_alpha(p.identity.code_selection.to_hex(), 0.55),
        }
    }
}

pub fn editor_style()
-> impl Fn(&iced::Theme, iced::widget::text_editor::Status) -> iced::widget::text_editor::Style {
    |_theme, status| {
        let border_color = match status {
            iced::widget::text_editor::Status::Focused => super::tokens::SIDEBAR_FG,
            iced::widget::text_editor::Status::Active
            | iced::widget::text_editor::Status::Hovered
            | iced::widget::text_editor::Status::Disabled => super::tokens::EDITOR_BORDER,
        };
        iced::widget::text_editor::Style {
            background: iced::Background::Color(super::tokens::EDITOR_BG),
            border: super::tokens::square_border(border_color, 1.0),
            icon: super::tokens::EDITOR_MUTED,
            placeholder: super::tokens::EDITOR_MUTED,
            value: super::tokens::EDITOR_FG,
            selection: super::tokens::from_kiln_rgb(
                kiln_ui_core::identity::DARK_PALETTE.code_selection,
            ),
        }
    }
}

fn axis_activity(status: iced::widget::scrollable::Status) -> (bool, bool) {
    match status {
        iced::widget::scrollable::Status::Active => (false, false),
        iced::widget::scrollable::Status::Hovered {
            is_horizontal_scrollbar_hovered,
            is_vertical_scrollbar_hovered,
        } => (
            is_vertical_scrollbar_hovered,
            is_horizontal_scrollbar_hovered,
        ),
        iced::widget::scrollable::Status::Dragged {
            is_horizontal_scrollbar_dragged,
            is_vertical_scrollbar_dragged,
        } => (
            is_vertical_scrollbar_dragged,
            is_horizontal_scrollbar_dragged,
        ),
    }
}

/// NASA-1975 0px square scrollable style for main viewports.
pub fn scrollable_style(
    p: super::tokens::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::scrollable::Status) -> iced::widget::scrollable::Style {
    move |_theme, status| {
        let (is_v_active, is_h_active) = axis_activity(status);
        let make_rail = |is_engaged: bool| iced::widget::scrollable::Rail {
            background: Some(iced::Background::Color(p.muted)),
            border: super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
            scroller: iced::widget::scrollable::Scroller {
                color: if is_engaged {
                    p.foreground
                } else {
                    p.border_emphasis
                },
                border: super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
            },
        };
        iced::widget::scrollable::Style {
            container: super::surfaces::plain_container_style(),
            vertical_rail: make_rail(is_v_active),
            horizontal_rail: make_rail(is_h_active),
            gap: None,
        }
    }
}

/// Dark-surface 0px square scrollable style for pitch-black sidebar & terminal panels
/// so Paper mode never renders a bright white scrollbar rail inside dark chrome.
pub fn sidebar_scrollable_style()
-> impl Fn(&iced::Theme, iced::widget::scrollable::Status) -> iced::widget::scrollable::Style {
    |_theme, status| {
        let (is_v_active, is_h_active) = axis_activity(status);
        let make_rail = |is_engaged: bool| iced::widget::scrollable::Rail {
            background: None,
            border: super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
            scroller: iced::widget::scrollable::Scroller {
                color: if is_engaged {
                    super::tokens::SIDEBAR_MUTED
                } else {
                    super::tokens::SIDEBAR_BORDER
                },
                border: super::tokens::square_border(iced::Color::TRANSPARENT, 0.0),
            },
        };
        iced::widget::scrollable::Style {
            container: super::surfaces::plain_container_style(),
            vertical_rail: make_rail(is_v_active),
            horizontal_rail: make_rail(is_h_active),
            gap: None,
        }
    }
}
