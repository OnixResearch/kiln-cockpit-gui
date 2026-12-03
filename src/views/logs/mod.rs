//! Structured Slurm log viewer: search toolbar, section pills, and a virtualized
//! ANSI-styled body with line-range selection and permalink copy.

mod body;

/// Section pills shown before collapsing the rest into a `+N MORE` note.
const MAX_SECTION_PILLS: usize = 24;
/// Characters of a section title kept on its pill.
const MAX_PILL_TITLE_CHARS: usize = 32;

fn ui(msg: crate::shell::UiMsg) -> crate::shell::Message {
    crate::shell::Message::Ui(msg)
}

fn mono_label<'a>(label: String, size: u16) -> iced::widget::Text<'a> {
    iced::widget::text(label)
        .font(crate::views::FONT_MONO_BOLD)
        .size(size)
        .wrapping(iced::widget::text::Wrapping::None)
}

fn tool_button<'a>(
    p: crate::theme::KilnPalette,
    label: String,
    msg: Option<crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::button(mono_label(label, 10))
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 9])
        .on_press_maybe(msg)
        .into()
}

fn muted_note<'a>(
    p: crate::theme::KilnPalette,
    label: String,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::text(label)
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}

/// `COPY LINK #L120-140` from the permalink's trailing line anchor.
fn permalink_label(job_id: &str, range: Option<(u32, u32)>) -> String {
    let link = crate::core::upgrade::format_log_permalink(job_id, range);
    match link.rsplit_once('#') {
        Some((_, anchor)) if range.is_some() && anchor.starts_with('L') => {
            format!("COPY LINK #{anchor}")
        }
        _ => "COPY LINK".to_owned(),
    }
}

/// `L<first>-L<last> OF N` for the rendered window of `visible`.
fn window_label(
    visible: &[&crate::core::upgrade::LogLineView],
    bounds: (usize, usize),
    total: u32,
) -> String {
    let first = visible.get(bounds.0).map(|line| line.line_no);
    let last = bounds
        .1
        .checked_sub(1)
        .and_then(|idx| visible.get(idx))
        .map(|line| line.line_no);
    match (first, last) {
        (Some(first), Some(last)) => format!("L{first}-L{last} OF {total}"),
        _ => format!("L0-L0 OF {total}"),
    }
}

fn nav_buttons<'a>(
    p: crate::theme::KilnPalette,
    visible_len: usize,
    bounds: (usize, usize),
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    if visible_len <= crate::shell::LOG_WINDOW_LINES {
        return Vec::new();
    }
    let is_at_top = bounds.0 == 0;
    let is_at_tail = bounds.1 >= visible_len;
    let step = |label: &str, delta: i32, is_blocked: bool| {
        let msg = (!is_blocked).then(|| ui(crate::shell::UiMsg::LogScrollWindow(delta)));
        tool_button(p, label.to_owned(), msg)
    };
    vec![
        step("TOP", i32::MIN, is_at_top),
        step("PREV", -1, is_at_top),
        step("NEXT", 1, is_at_tail),
        step("TAIL", i32::MAX, is_at_tail),
    ]
}

fn toolbar<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    doc: &crate::shell::LogDocument,
    visible: &[&crate::core::upgrade::LogLineView],
    bounds: (usize, usize),
) -> iced::Element<'a, crate::shell::Message> {
    let is_searching = !app.hud.log_search.trim().is_empty();
    let counter = if is_searching {
        format!("{} MATCHES", visible.len())
    } else {
        format!("{} LINES", visible.len())
    };
    let total = doc.lines.last().map_or(0, |line| line.line_no);
    let range = app.hud.log_range;
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        iced::widget::text_input("Search log lines…", &app.hud.log_search)
            .font(crate::views::FONT_MONO)
            .size(11)
            .padding([5, 8])
            .width(iced::Length::Fixed(240.0))
            .style(crate::theme::input_style(p))
            .on_input(|query| ui(crate::shell::UiMsg::LogSearchChanged(query)))
            .into(),
        muted_note(p, counter),
        muted_note(p, window_label(visible, bounds, total)),
    ];
    items.extend(nav_buttons(p, visible.len(), bounds));
    items.push(tool_button(
        p,
        "COPY RANGE".to_owned(),
        range.map(|_| ui(crate::shell::UiMsg::LogCopyRange)),
    ));
    items.push(tool_button(
        p,
        permalink_label(&doc.job_id, range),
        Some(ui(crate::shell::UiMsg::LogCopyPermalink)),
    ));
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn section_pill<'a>(
    p: crate::theme::KilnPalette,
    section: &crate::core::upgrade::LogSection,
    is_collapsed: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let chevron = if is_collapsed { "►" } else { "▼" };
    let title: String = section.title.chars().take(MAX_PILL_TITLE_CHARS).collect();
    iced::widget::button(mono_label(format!("{chevron} {title}"), 9))
        .style(crate::theme::action_button_style(p, is_collapsed))
        .padding([2, 7])
        .on_press(ui(crate::shell::UiMsg::LogToggleSection(section.id)))
        .into()
}

fn section_pills<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    sections: &[crate::core::upgrade::LogSection],
) -> iced::Element<'a, crate::shell::Message> {
    let mut pills: Vec<iced::Element<'a, crate::shell::Message>> = sections
        .iter()
        .take(MAX_SECTION_PILLS)
        .map(|section| {
            section_pill(p, section, app.hud.log_collapsed.contains(&section.id))
        })
        .collect();
    let hidden = sections.len().saturating_sub(MAX_SECTION_PILLS);
    if hidden > 0 {
        pills.push(muted_note(p, format!("+{hidden} MORE")));
    }
    crate::views::wrap_row(pills)
        .spacing(4.0)
        .line_spacing(4.0)
        .into()
}

/// Structured viewer for the inspected Slurm job log (`None` → muted empty note).
pub(crate) fn render_log_viewer(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let Some(doc) = app.log_document() else {
        return iced::widget::text("No log loaded for this job yet.")
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .into();
    };
    let visible = crate::core::upgrade::filter_log_lines(
        &doc.lines,
        &app.hud.log_collapsed,
        &app.hud.log_search,
    );
    let bounds =
        crate::shell::LogDocument::window_bounds(visible.len(), app.hud.log_page_offset);
    let window = visible.get(bounds.0..bounds.1).unwrap_or_default();
    let mut col = iced::widget::column![toolbar(app, p, &doc, &visible, bounds)]
        .spacing(8)
        .width(iced::Length::Fill);
    if !doc.sections.is_empty() {
        col = col.push(section_pills(app, p, &doc.sections));
    }
    col.push(body::viewport(window, app.hud.log_range)).into()
}
