//! Work queue table header and individual row layout.

pub(super) struct EntryInput<'a, 'b> {
    pub(super) row: &'a crate::core::WorkRow,
    pub(super) meta: Option<&'a crate::core::WorkItemMeta>,
    pub(super) auth: &'b crate::core::CallerAuthContext<'b>,
    pub(super) item_key: &'b str,
    pub(super) item_id: &'b str,
    pub(super) expected_rv: Option<u64>,
    pub(super) is_inspected: bool,
}

pub(super) fn resolve_id(meta: Option<&crate::core::WorkItemMeta>) -> String {
    meta.map_or_else(String::new, |m| {
        if m.work_id.is_empty() {
            m.identity.clone()
        } else {
            m.work_id.clone()
        }
    })
}

pub(super) fn table_header<'a>(
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::row![
            iced::widget::text("PRIO")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fixed(40.0)),
            iced::widget::text("STATE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fixed(48.0)),
            iced::widget::text("WORK ITEM & REPOSITORY")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fill),
            iced::widget::text("ACTIONS")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fixed(186.0)),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill),
    )
    .padding([6, 12])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

fn title_column<'a>(
    p: crate::theme::KilnPalette,
    w: &'a crate::core::WorkRow,
    meta: Option<&'a crate::core::WorkItemMeta>,
) -> iced::Element<'a, crate::shell::Message> {
    let repo_short = crate::core::abbreviate_id(&w.repository, 48);
    let secondary_opt = crate::core::format_work_secondary_meta(w, meta);
    let has_active_deferral =
        !w.blocked && w.interactive && meta.and_then(|m| m.deferral_reason.as_deref()).is_some();
    let subline = match secondary_opt {
        Some(sec) => format!("{repo_short}  ·  {sec}"),
        None => repo_short,
    };
    let secondary_color = if has_active_deferral {
        p.warning
    } else {
        p.muted_foreground
    };
    iced::widget::column![
        iced::widget::text(crate::core::abbreviate_id(&w.title, 120))
            .font(crate::views::FONT_SANS_SEMI)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
        iced::widget::text(subline)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(secondary_color)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    ]
    .spacing(2)
    .width(iced::Length::Fill)
    .into()
}

pub(super) fn render_row<'a>(
    p: crate::theme::KilnPalette,
    input: &EntryInput<'a, '_>,
) -> iced::Element<'a, crate::shell::Message> {
    let (status, tone) = crate::core::classify_work_badge(input.row, input.meta);
    let buttons = super::quick::row_buttons(
        p,
        &super::quick::RowContext {
            row: input.row,
            meta: input.meta,
            auth: input.auth,
            item_key: input.item_key,
            item_id: input.item_id,
            status,
            expected_rv: input.expected_rv,
            is_inspected: input.is_inspected,
        },
    );
    let row_body = iced::widget::row![
        iced::widget::text(format!("P{:<3}", input.row.priority))
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .width(iced::Length::Fixed(40.0)),
        iced::widget::container(crate::views::signal_badge(p, tone, status.to_owned()))
            .width(iced::Length::Fixed(48.0)),
        title_column(p, input.row, input.meta),
        iced::widget::container(buttons).width(iced::Length::Fixed(186.0)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    iced::widget::container(row_body)
        .padding([9, 12])
        .width(iced::Length::Fill)
        .into()
}
