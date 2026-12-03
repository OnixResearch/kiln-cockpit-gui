//! Command palette modal: query input, ranked proof-gated rows, keyboard footer.
//!
//! Rendered as the top layer of the shell `stack!` only while `hud.palette_open`
//! (or `hud.help_open` for the keyboard reference card in [`help`]).

pub(crate) mod help;

const MODAL_WIDTH: f32 = 640.0;
const LIST_MAX_HEIGHT: f32 = 420.0;

/// Overlay card: panel fill, 1px ink frame, hard 4px offset shadow.
fn modal_style(
    p: crate::theme::KilnPalette,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_theme| iced::widget::container::Style {
        text_color: Some(p.foreground),
        background: Some(iced::Background::Color(p.background)),
        border: iced::Border {
            color: p.frame,
            width: 1.0,
            radius: iced::border::Radius::from(0.0),
        },
        shadow: iced::Shadow {
            color: p.shadow_color,
            offset: iced::Vector::new(4.0, 4.0),
            blur_radius: 0.0,
        },
    }
}

fn mono<'a>(value: String, size: u16, color: iced::Color) -> iced::widget::Text<'a> {
    iced::widget::text(value)
        .font(crate::views::FONT_MONO)
        .size(size)
        .color(color)
}

fn mono_bold<'a>(value: String, size: u16, color: iced::Color) -> iced::widget::Text<'a> {
    mono(value, size, color).font(crate::views::FONT_MONO_BOLD)
}

const fn category_label(category: crate::core::upgrade::PaletteCategory) -> &'static str {
    match category {
        crate::core::upgrade::PaletteCategory::View => "VIEW",
        crate::core::upgrade::PaletteCategory::Host => "HOST",
        crate::core::upgrade::PaletteCategory::Cairn => "CAIRN",
        crate::core::upgrade::PaletteCategory::Slurm => "SLURM",
        crate::core::upgrade::PaletteCategory::Claim => "CLAIM",
        crate::core::upgrade::PaletteCategory::Pane => "PANE",
        crate::core::upgrade::PaletteCategory::Action => "ACTION",
    }
}

/// Read-only / disconnected refusals are advisory (warning); proof failures are danger.
fn blocked_tone(p: crate::theme::KilnPalette, reason: &str) -> iced::Color {
    let lower = reason.to_ascii_lowercase();
    let is_advisory = ["read-only", "read only", "readonly", "not connected", "disconnected"]
        .iter()
        .any(|needle| lower.contains(needle));
    if is_advisory { p.warning } else { p.danger }
}

fn category_pill<'a>(
    p: crate::theme::KilnPalette,
    category: crate::core::upgrade::PaletteCategory,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        mono_bold(category_label(category).to_owned(), 9, p.foreground)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .center_x(iced::Length::Fixed(56.0))
    .padding([2, 4])
    .style(crate::theme::framed_panel_style(p))
    .into()
}

fn entry_row<'a>(
    p: crate::theme::KilnPalette,
    index: usize,
    entry: crate::core::upgrade::PaletteEntry,
    is_selected: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let is_blocked = entry.blocked_reason.is_some();
    let title_color = if is_blocked {
        p.muted_foreground
    } else {
        p.foreground
    };
    let mut detail = iced::widget::column![
        mono(entry.title, 12, title_color).wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(2)
    .width(iced::Length::Fill);
    if !entry.subtitle.is_empty() {
        detail = detail.push(mono(entry.subtitle, 10, p.muted_foreground));
    }
    if let Some(reason) = entry.blocked_reason {
        let tone = blocked_tone(p, &reason);
        detail = detail.push(mono_bold(format!("BLOCKED · {reason}"), 10, tone));
    }
    iced::widget::button(
        iced::widget::row![category_pill(p, entry.category), detail]
            .spacing(10)
            .align_y(iced::Alignment::Center)
            .width(iced::Length::Fill),
    )
    .style(crate::theme::row_select_button_style(p, is_selected))
    .padding([6, 10])
    .width(iced::Length::Fill)
    .on_press(crate::shell::Message::Ui(
        crate::shell::UiMsg::PaletteExecute(index),
    ))
    .into()
}

fn entry_list<'a>(
    p: crate::theme::KilnPalette,
    entries: Vec<crate::core::upgrade::PaletteEntry>,
    selected: usize,
) -> iced::Element<'a, crate::shell::Message> {
    if entries.is_empty() {
        return iced::widget::container(mono_bold("NO MATCHES".to_owned(), 11, p.muted_foreground))
            .padding([18, 12])
            .center_x(iced::Length::Fill)
            .into();
    }
    let rows = entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| entry_row(p, index, entry, index == selected));
    let list = iced::widget::column(rows).spacing(2).width(iced::Length::Fill);
    iced::widget::container(
        iced::widget::scrollable(list)
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::new()
                    .width(4)
                    .scroller_width(4)
                    .spacing(2),
            ))
            .style(crate::theme::scrollable_style(p))
            .width(iced::Length::Fill),
    )
    .max_height(LIST_MAX_HEIGHT)
    .width(iced::Length::Fill)
    .into()
}

pub(crate) fn command_modal(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let entries = app.palette_matches();
    let count = entries.len();
    let selected = app.hud.palette_selected.min(count.saturating_sub(1));
    let header = iced::widget::row![
        mono_bold("COMMAND PALETTE".to_owned(), 11, p.foreground),
        iced::widget::horizontal_space(),
        mono(format!("{count} MATCHES"), 10, p.muted_foreground),
    ]
    .align_y(iced::Alignment::Center);
    let input = iced::widget::text_input(
        "Type a host, change, Slurm job, view, or command…",
        &app.hud.palette_query,
    )
    .id(crate::shell::palette_input_id())
    .font(crate::views::FONT_MONO)
    .style(crate::theme::input_style(p))
    .on_input(|q| crate::shell::Message::Ui(crate::shell::UiMsg::PaletteQueryChanged(q)))
    .on_submit(crate::shell::Message::Ui(crate::shell::UiMsg::PaletteSubmit))
    .padding([8, 10])
    .size(13)
    .width(iced::Length::Fill);
    let body = iced::widget::column![
        header,
        input,
        entry_list(p, entries, selected),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        mono("▲/▼ SELECT · ENTER RUN · ESC CLOSE".to_owned(), 9, p.muted_foreground),
    ]
    .spacing(10)
    .width(iced::Length::Fill);
    iced::widget::container(body)
        .padding(14)
        .width(iced::Length::Fill)
        .max_width(MODAL_WIDTH)
        .style(modal_style(p))
        .into()
}
