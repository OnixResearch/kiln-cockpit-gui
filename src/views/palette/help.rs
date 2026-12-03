//! Two-column keyboard reference card (`?`) rendered in the shell overlay layer.

const CARD_WIDTH: f32 = 560.0;
const KEY_COLUMN_WIDTH: f32 = 180.0;

/// Shortcuts available on every target (browser and native).
fn hud_bindings() -> Vec<(String, &'static str)> {
    vec![
        (
            crate::views::chrome::PALETTE_KEY_LABEL.to_owned(),
            "Command palette",
        ),
        ("/".to_owned(), "Focus filter"),
        (
            "G M/I/C/W/Q/P/A/E/V".to_owned(),
            "Jump to Machines, Inbox, Claims, Work, Merge queue, Panes, Cairn, Editor, Egglog",
        ),
        ("ENTER".to_owned(), "Confirm staged mutation"),
        ("ESC".to_owned(), "Abort / close"),
        ("?".to_owned(), "Toggle this help"),
    ]
}

/// Ctrl chords handled by the native desktop keyboard subscription.
fn desktop_bindings(tab_count: usize) -> Vec<(String, &'static str)> {
    vec![
        (format!("CTRL+1..{}", tab_count.clamp(1, 9)), "Select view tab"),
        ("CTRL+TAB".to_owned(), "Cycle views"),
        ("CTRL+M".to_owned(), "Modules drawer"),
        ("CTRL+F".to_owned(), "Focus filter"),
        ("CTRL+R".to_owned(), "Refresh now"),
        ("CTRL+D".to_owned(), "Toggle paper / dark theme"),
    ]
}

fn section_label<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![
        super::mono_bold(label.to_owned(), 10, p.muted_foreground),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ]
    .spacing(4)
    .into()
}

/// One reference line: framed mono key chip (left) and description (right).
fn binding_row<'a>(
    p: crate::theme::KilnPalette,
    key: String,
    description: &'static str,
) -> iced::Element<'a, crate::shell::Message> {
    let chip = iced::widget::container(
        super::mono_bold(key, 10, p.foreground).wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([2, 6])
    .style(crate::theme::framed_panel_style(p));
    iced::widget::row![
        iced::widget::container(chip).width(iced::Length::Fixed(KEY_COLUMN_WIDTH)),
        iced::widget::text(description)
            .font(crate::views::FONT_SANS)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    ]
    .spacing(12)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn push_section<'a>(
    mut col: iced::widget::Column<'a, crate::shell::Message>,
    p: crate::theme::KilnPalette,
    label: &'static str,
    bindings: Vec<(String, &'static str)>,
) -> iced::widget::Column<'a, crate::shell::Message> {
    col = col.push(section_label(p, label));
    for (key, description) in bindings {
        col = col.push(binding_row(p, key, description));
    }
    col
}

/// Keyboard reference card; closes via `ESC CLOSE`, `?`, or a backdrop click.
pub(crate) fn reference_card(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let header = iced::widget::row![
        super::mono_bold("KEYBOARD REFERENCE".to_owned(), 11, p.foreground),
        iced::widget::horizontal_space(),
        iced::widget::button(
            super::mono_bold("ESC CLOSE".to_owned(), 10, p.foreground)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 10])
        .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::ToggleHelp)),
    ]
    .align_y(iced::Alignment::Center);
    let mut body = iced::widget::column![header].spacing(8).width(iced::Length::Fill);
    body = push_section(body, p, "TACTICAL HUD", hud_bindings());
    body = push_section(
        body,
        p,
        "NATIVE DESKTOP",
        desktop_bindings(app.modules.enabled_tabs().len()),
    );
    iced::widget::container(body)
        .padding(16)
        .width(iced::Length::Fill)
        .max_width(CARD_WIDTH)
        .style(super::modal_style(p))
        .into()
}
