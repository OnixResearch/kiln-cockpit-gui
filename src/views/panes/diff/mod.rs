//! Pane-capture unified diff view for the Live Panes Rio inspector (`TERMINAL | DIFF`).

const MAX_RENDERED_LINES: usize = 1_500;
const MAX_FILE_CHIPS: usize = 30;
const EMPTY_LABEL: &str =
    "NO UNIFIED DIFF IN PANE CAPTURE — run `git diff` / `git show` in the pane";

/// Parse the attached pane's visible Rio grid text as a unified diff.
fn capture_patch(
    session: &crate::tty::HcRioSession,
) -> Option<crate::core::upgrade::AttemptDiffView> {
    let grid = &session.grid;
    if grid.rows == 0 || grid.columns == 0 {
        return None;
    }
    let text = crate::tty::extract_selection_text(
        grid,
        (0, 0),
        (grid.rows.saturating_sub(1), grid.columns.saturating_sub(1)),
    );
    crate::core::upgrade::extract_diff_from_capture(&text).or_else(|| {
        let parsed = crate::core::upgrade::parse_unified_diff(&text, None);
        (!parsed.files.is_empty()).then_some(parsed)
    })
}

/// Diff view (or muted empty state) derived from the attached pane's current screen.
pub(super) fn render_capture<'a>(
    p: crate::theme::KilnPalette,
    session: &crate::tty::HcRioSession,
) -> iced::Element<'a, crate::shell::Message> {
    match capture_patch(session) {
        Some(view) => attempt_panel(p, &view),
        None => empty_state(p),
    }
}

/// Header (commit chip, totals, copy), per-file summary chips, and colored line body.
fn attempt_panel<'a>(
    p: crate::theme::KilnPalette,
    diff: &crate::core::upgrade::AttemptDiffView,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![
        header_row(p, diff),
        file_chips(p, &diff.files),
        line_body(&diff.lines),
    ]
    .spacing(8)
    .width(iced::Length::Fill)
    .into()
}

fn empty_state<'a>(p: crate::theme::KilnPalette) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text(EMPTY_LABEL)
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .padding(16)
    .width(iced::Length::Fill)
    .height(iced::Length::Fixed(crate::views::RIO_VIEWPORT_HEIGHT))
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Center)
    .style(crate::theme::terminal_panel_style())
    .into()
}

fn header_row<'a>(
    p: crate::theme::KilnPalette,
    diff: &crate::core::upgrade::AttemptDiffView,
) -> iced::Element<'a, crate::shell::Message> {
    let added: usize = diff.files.iter().map(|f| f.added).sum();
    let removed: usize = diff.files.iter().map(|f| f.removed).sum();
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        iced::widget::text("PANE DIFF")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(crate::theme::EDITOR_FG)
            .into(),
    ];
    if let Some(sha) = &diff.commit {
        let abbrev: String = sha.chars().take(8).collect();
        items.push(crate::views::chrome::copy_chip(p, abbrev, sha.clone()));
    }
    items.push(
        iced::widget::text(format!(
            "{} FILES · +{added} / -{removed} · {} LINES",
            diff.files.len(),
            diff.lines.len()
        ))
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground)
        .into(),
    );
    items.push(copy_button(diff));
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn copy_button<'a>(
    diff: &crate::core::upgrade::AttemptDiffView,
) -> iced::Element<'a, crate::shell::Message> {
    let value = diff
        .lines
        .iter()
        .map(|(_, line)| line.as_str())
        .collect::<Vec<&str>>()
        .join("\n");
    iced::widget::button(
        iced::widget::text("COPY DIFF")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::sidebar_control_button_style())
    .padding([3, 8])
    .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::CopyText {
        label: "diff".to_owned(),
        value,
    }))
    .into()
}

fn file_chips<'a>(
    p: crate::theme::KilnPalette,
    files: &[crate::core::upgrade::DiffFileSummary],
) -> iced::Element<'a, crate::shell::Message> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = files
        .iter()
        .take(MAX_FILE_CHIPS)
        .map(|file| file_chip(p, file))
        .collect();
    let hidden = files.len().saturating_sub(MAX_FILE_CHIPS);
    if hidden > 0 {
        items.push(
            iced::widget::text(format!("+{hidden} MORE"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .into(),
        );
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn file_chip<'a>(
    p: crate::theme::KilnPalette,
    file: &crate::core::upgrade::DiffFileSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let mono = |label: String, color: iced::Color| {
        iced::widget::text(label)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(color)
            .wrapping(iced::widget::text::Wrapping::None)
    };
    let border = p.border;
    iced::widget::container(
        iced::widget::row![
            mono(file.path.clone(), crate::theme::EDITOR_FG),
            mono(format!("+{}", file.added), p.success),
            mono(format!("/-{}", file.removed), p.danger),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center),
    )
    .padding([2, 6])
    .style(move |_theme: &iced::Theme| {
        crate::theme::container_style(
            None,
            None,
            crate::theme::square_border(border, 1.0),
            crate::theme::no_shadow(),
        )
    })
    .into()
}

fn line_color(kind: crate::core::upgrade::DiffLineKind, line: &str) -> iced::Color {
    let dark = crate::theme::KilnPalette::dark();
    match kind {
        crate::core::upgrade::DiffLineKind::Added => dark.success,
        crate::core::upgrade::DiffLineKind::Removed => dark.danger,
        crate::core::upgrade::DiffLineKind::HunkHeader => dark.info,
        crate::core::upgrade::DiffLineKind::FileHeader => crate::theme::EDITOR_FG,
        crate::core::upgrade::DiffLineKind::Context if line.starts_with('\\') => {
            crate::theme::EDITOR_MUTED
        }
        crate::core::upgrade::DiffLineKind::Context => crate::theme::EDITOR_FG,
    }
}

fn styled_line<'a>(
    kind: crate::core::upgrade::DiffLineKind,
    line: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let font = if kind == crate::core::upgrade::DiffLineKind::FileHeader {
        crate::views::FONT_MONO_BOLD
    } else {
        crate::views::FONT_MONO
    };
    let content = if line.is_empty() {
        " ".to_owned()
    } else {
        line.to_owned()
    };
    iced::widget::text(content)
        .font(font)
        .size(11)
        .color(line_color(kind, line))
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .width(iced::Length::Fill)
        .into()
}

fn line_body<'a>(
    lines: &[(crate::core::upgrade::DiffLineKind, String)],
) -> iced::Element<'a, crate::shell::Message> {
    let mut col = iced::widget::column![].width(iced::Length::Fill);
    for (kind, line) in lines.iter().take(MAX_RENDERED_LINES) {
        col = col.push(styled_line(*kind, line));
    }
    let hidden = lines.len().saturating_sub(MAX_RENDERED_LINES);
    if hidden > 0 {
        col = col.push(
            iced::widget::text(format!("… {hidden} MORE LINES"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(crate::theme::EDITOR_MUTED),
        );
    }
    iced::widget::container(
        iced::widget::scrollable(
            iced::widget::container(col)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 10.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .width(iced::Length::Fill),
        )
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .spacing(2),
        ))
        .style(crate::theme::sidebar_scrollable_style())
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(crate::views::RIO_VIEWPORT_HEIGHT)),
    )
    .padding(10)
    .width(iced::Length::Fill)
    .style(crate::theme::terminal_panel_style())
    .into()
}
