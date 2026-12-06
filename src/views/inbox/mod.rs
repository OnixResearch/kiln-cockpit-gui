//! Operator inbox tab: the NEEDS ATTENTION queue beside the session MUTATION AUDIT
//! timeline.

mod audit;
mod decisions;
mod pulse_summary;

fn ui(msg: crate::shell::UiMsg) -> crate::shell::Message {
    crate::shell::Message::Ui(msg)
}

fn mono_label<'a>(label: String, size: u16) -> iced::widget::Text<'a> {
    iced::widget::text(label)
        .font(crate::views::FONT_MONO_BOLD)
        .size(size)
        .wrapping(iced::widget::text::Wrapping::None)
}

/// Inbox tab body: urgency queue + fleet pulse summary (left/top) and mutation audit
/// timeline (right/bottom).
pub(crate) fn render_board(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let left_col: iced::Element<'_, crate::shell::Message> = iced::widget::column![
        decisions::queue(app, p),
        pulse_summary::card(app, p),
    ]
    .spacing(12)
    .width(iced::Length::Fill)
    .into();
    crate::views::adaptive_split(left_col, audit::timeline(app, p))
        .min_row_width(760.0)
        .spacing(12.0)
        .ratio(crate::views::AdaptiveSplitRatio::Portions(11, 9))
        .into()
}
