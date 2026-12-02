//! Single enrolled project row rendering.

fn header_badges<'a>(
    p: crate::theme::KilnPalette,
    proj: &'a crate::core::ProjectRecordView,
    is_dispatchable: bool,
    is_static: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let mode_tone = if is_dispatchable {
        crate::theme::SignalTone::Success
    } else {
        crate::theme::SignalTone::Info
    };
    let mode_label = if is_dispatchable {
        "DISPATCHABLE"
    } else {
        "OBSERVED"
    };
    let source_label = if is_static { "STATIC" } else { "DYNAMIC" };

    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(6);
    items.push(
        iced::widget::text(crate::core::abbreviate_id(&proj.repository, 48))
            .font(crate::views::FONT_MONO_BOLD)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    items.push(
        iced::widget::text(format!("({})", proj.project))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    items.push(crate::views::signal_badge(
        p,
        mode_tone,
        mode_label.to_owned(),
    ));
    items.push(crate::views::signal_badge(
        p,
        crate::theme::SignalTone::Queued,
        source_label.to_owned(),
    ));
    if proj.cairn_detected {
        items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Success,
            "CAIRN OK".to_owned(),
        ));
    }
    if !proj.enabled {
        items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Warning,
            "DISABLED".to_owned(),
        ));
    }
    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn remove_button<'a>(
    p: crate::theme::KilnPalette,
    repository: &str,
    auth: &crate::core::CallerAuthContext<'_>,
    expected_rv: Option<u64>,
    is_static: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let remove_action = crate::core::prove_project_remove(auth, repository, true, is_static)
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::RemoveProject {
                witness,
                cancel_queued_work: false,
                expected_rv,
            })
        });
    iced::widget::button(
        iced::widget::text("REMOVE")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::danger_button_style(p))
    .padding([4, 9])
    .on_press_maybe(remove_action)
    .into()
}

pub(super) fn render_entry<'a>(
    p: crate::theme::KilnPalette,
    proj: &'a crate::core::ProjectRecordView,
    auth: &crate::core::CallerAuthContext<'_>,
    expected_rv: Option<u64>,
) -> iced::Element<'a, crate::shell::Message> {
    let is_dispatchable = proj.mode.eq_ignore_ascii_case("dispatchable");
    let is_static = proj.source.eq_ignore_ascii_case("static");
    let checkout_label = proj
        .checkout
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("(no local checkout)");

    let mut entry = iced::widget::row![
        iced::widget::column![
            header_badges(p, proj, is_dispatchable, is_static),
            iced::widget::text(crate::core::abbreviate_id(checkout_label, 84))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(3)
        .width(iced::Length::Fill),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    if !is_static {
        entry = entry.push(remove_button(
            p,
            &proj.repository,
            auth,
            expected_rv,
            is_static,
        ));
    }

    iced::widget::container(entry)
        .padding([9, 16])
        .width(iced::Length::Fill)
        .into()
}
