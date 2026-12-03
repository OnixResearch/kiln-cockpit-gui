//! Expanded work item inspector drawer.

mod controls;

struct MetaLabels<'a> {
    rev: String,
    attempts: String,
    target: &'a str,
    deferral: &'a str,
    paths: String,
    sources: String,
    outcome: &'a str,
    display_id: String,
    full_id: String,
}

fn format_meta_labels<'a>(
    w: &'a crate::core::WorkRow,
    meta: Option<&'a crate::core::WorkItemMeta>,
    item_id: &str,
) -> MetaLabels<'a> {
    let rev = meta
        .and_then(|m| m.revision)
        .map_or_else(|| "n/a".to_owned(), |r| r.to_string());
    let attempts = match meta {
        Some(m) => match m.budget_attempts {
            Some(budget) => format!("{}/{budget}", m.attempt_count),
            None => format!("{}", m.attempt_count),
        },
        None => "0".to_owned(),
    };
    let fallback_target = if w.blocked {
        "blocked"
    } else if w.interactive {
        "fleet"
    } else {
        "lattice"
    };
    let target = meta
        .map(|m| m.dispatch_target.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target);
    let deferral = meta
        .and_then(|m| m.deferral_reason.as_deref())
        .unwrap_or("none");
    let paths = meta
        .map(|m| &m.permitted_paths)
        .filter(|list| !list.is_empty())
        .map_or_else(|| "unrestricted / none".to_owned(), |list| list.join(", "));
    let sources = meta
        .map(|m| &m.sources)
        .filter(|srcs| !srcs.is_empty())
        .map_or_else(|| "n/a".to_owned(), |srcs| srcs.join("  ·  "));
    let outcome = meta
        .and_then(|m| m.requested_outcome.as_deref())
        .unwrap_or("(no requested_outcome in /v1/work summary)");
    let display_id = if item_id.is_empty() {
        "(unavailable)".to_owned()
    } else {
        crate::core::abbreviate_id(item_id, 24)
    };
    MetaLabels {
        rev,
        attempts,
        target,
        deferral,
        paths,
        sources,
        outcome,
        display_id,
        full_id: item_id.to_owned(),
    }
}

fn metadata_column<'a>(
    p: crate::theme::KilnPalette,
    labels: &MetaLabels<'a>,
) -> iced::widget::Column<'a, crate::shell::Message> {
    let deferral_color = if labels.deferral == "none" {
        p.muted_foreground
    } else {
        p.warning
    };
    iced::widget::column![
        crate::views::wrap_row(vec![
            iced::widget::row![
                iced::widget::text("WORK ID")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
                crate::views::chrome::copy_chip(
                    p,
                    labels.display_id.clone(),
                    labels.full_id.clone()
                ),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .into(),
            iced::widget::text(format!(
                "REV: {}  ·  ATTEMPTS: {}  ·  TARGET: {}",
                labels.rev, labels.attempts, labels.target
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
        ])
        .spacing(12.0)
        .line_spacing(4.0),
        iced::widget::text(format!("DEFERRAL: {}", labels.deferral))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(deferral_color)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        iced::widget::text(format!("PERMITTED PATHS: {}", labels.paths))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        iced::widget::text(format!("SOURCES: {}", labels.sources))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        iced::widget::text(format!("OUTCOME: {}", labels.outcome))
            .font(crate::views::FONT_SANS)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(4)
}

pub(super) fn render_drawer<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    w: &'a crate::core::WorkRow,
    meta: Option<&'a crate::core::WorkItemMeta>,
    item_id: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let labels = format_meta_labels(w, meta, item_id);
    let cairn_change_id = crate::core::extract_cairn_change_id_from_work(w, meta);
    let mut drawer = metadata_column(p, &labels);

    if cairn_change_id.is_some() && labels.deferral.contains("base commit") {
        drawer = drawer.push(
            iced::widget::text(
                "TIP: Cairn work without a git base commit can be dispatched directly via LAUNCH ON SLURM or OPEN IN CAIRN.",
            )
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.info)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }

    if !item_id.is_empty() || cairn_change_id.is_some() {
        let bar = controls::render_bar(
            app,
            p,
            &controls::DrawerTarget {
                row: w,
                meta,
                item_id,
                cairn_change_id: cairn_change_id.as_deref(),
            },
        );
        drawer = drawer.push(iced::widget::Space::with_height(4)).push(bar);
    }

    iced::widget::container(drawer)
        .padding([10, 22])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}
