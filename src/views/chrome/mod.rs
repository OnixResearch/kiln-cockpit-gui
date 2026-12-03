//! Shared tactical HUD chrome: 60s sparklines and click-to-copy ID/SHA chips.
//!
//! Mono glyphs stay inside the bundled Liberation subset and Berkeley Mono coverage:
//! ASCII, Latin-1 (`· « » ×`), `▲ ► ▼ ◄`, `■ □`, `…`. Arrows (`→ ↑ ↓`), `●`, and
//! `○` are forbidden in mono UI text (see the probe glyph invariant); use `->`.

mod spark;

pub use spark::render_sparkline;

/// Platform label for the command palette shortcut.
#[cfg(target_os = "macos")]
pub(crate) const PALETTE_KEY_LABEL: &str = "⌘K";
/// Platform label for the command palette shortcut.
#[cfg(not(target_os = "macos"))]
pub(crate) const PALETTE_KEY_LABEL: &str = "CTRL+K";

/// Compact keyboard hint shown in the rail footer.
#[must_use]
pub(crate) fn shortcut_hint() -> String {
    format!("{PALETTE_KEY_LABEL} · / · G+KEY · ?")
}

/// Flat monospace chip: transparent at rest, hairline-framed list-hover highlight under
/// the pointer, ink-pressed feedback on click.
fn chip_style(
    p: crate::theme::KilnPalette,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        let (background, border_color) = match status {
            iced::widget::button::Status::Hovered => (Some(p.list_hover), p.border_emphasis),
            iced::widget::button::Status::Pressed => (Some(p.accent), p.frame),
            iced::widget::button::Status::Active | iced::widget::button::Status::Disabled => {
                (None, p.border)
            }
        };
        iced::widget::button::Style {
            background: background.map(iced::Background::Color),
            text_color: p.foreground,
            border: iced::Border {
                color: border_color,
                width: 1.0,
                radius: iced::border::Radius::new(0.0),
            },
            shadow: iced::Shadow {
                color: iced::Color::TRANSPARENT,
                offset: iced::Vector::new(0.0, 0.0),
                blur_radius: 0.0,
            },
        }
    }
}

/// Monospace chip showing `display_label`; clicking copies `full_value` and toasts
/// `Copied <display_label>`.
pub(crate) fn copy_chip<'a>(
    p: crate::theme::KilnPalette,
    display_label: impl Into<String>,
    full_value: impl Into<String>,
) -> iced::Element<'a, crate::shell::Message> {
    let label: String = display_label.into();
    let value: String = full_value.into();
    iced::widget::button(
        iced::widget::text(label.clone())
            .font(crate::views::FONT_MONO)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(chip_style(p))
    .padding([2, 6])
    .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::CopyText {
        label,
        value,
    }))
    .into()
}
