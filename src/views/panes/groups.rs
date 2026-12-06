//! Grouped Herdr pane rows and linked attempt actions.

/// Normalize a pane/workspace/tab label (`"aspen / 1"` vs `"aspen:1"`) into a canonical
/// lowercase key for redundancy detection.
fn normalize_pane_identity(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '/' || ch == ':' {
            if !prev_sep && !out.is_empty() {
                out.push(':');
                prev_sep = true;
            }
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        }
    }
    out
}

/// Format a non-redundant group header (`britton-desktop  /  aspen:1` instead of
/// `britton-desktop  /  aspen  /  aspen:1`).
fn format_pane_group_heading(machine: &str, workspace_id: &str, tab_id: &str) -> String {
    let mut parts: Vec<&str> = Vec::with_capacity(3);
    let m = machine.trim();
    if !m.is_empty() {
        parts.push(m);
    }
    let ws = workspace_id.trim();
    let tab = tab_id.trim();
    let tab_includes_ws = !ws.is_empty()
        && !tab.is_empty()
        && {
            let norm_ws = normalize_pane_identity(ws);
            let norm_tab = normalize_pane_identity(tab);
            norm_tab == norm_ws || norm_tab.starts_with(&format!("{norm_ws}:"))
        };
    if !ws.is_empty() && !tab_includes_ws {
        parts.push(ws);
    }
    if !tab.is_empty() {
        parts.push(tab);
    }
    parts.join("  /  ")
}

/// Choose a single crisp primary header label for a pane row (`aspen:1` or agent name).
fn select_pane_primary_label(
    attempt_agent: Option<&str>,
    tab_id: &str,
    meta: Option<&crate::core::HerdrPaneMeta>,
    pane_id: &str,
) -> String {
    if let Some(agent) = attempt_agent.map(str::trim).filter(|s| !s.is_empty()) {
        return agent.to_owned();
    }
    let tab = tab_id.trim();
    if !tab.is_empty() {
        return tab.to_owned();
    }
    meta.and_then(|m| m.name.as_deref().or(m.pane_label.as_deref()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(pane_id)
        .to_owned()
}

/// Strip segments from the formatted Herdr subtitle that merely repeat the pane header
/// (`aspen / 1`, `aspen:1`, `t11`) so the metadata line stays crisp (`omp  ·  ~/.../aspen`).
fn deduplicate_pane_subtitle(
    raw_subtitle: &str,
    primary_label: &str,
    workspace_id: &str,
    tab_id: &str,
    pane_id: &str,
    repo: Option<&str>,
) -> String {
    let redundant_keys = [
        normalize_pane_identity(primary_label),
        normalize_pane_identity(workspace_id),
        normalize_pane_identity(tab_id),
        normalize_pane_identity(pane_id),
    ];
    let mut kept: Vec<String> = Vec::with_capacity(6);
    if let Some(r) = repo.map(str::trim).filter(|s| !s.is_empty()) {
        kept.push(r.to_owned());
    }
    for seg in raw_subtitle.split('·') {
        let trimmed = seg.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = normalize_pane_identity(trimmed);
        if key.is_empty()
            || redundant_keys
                .iter()
                .any(|rk| !rk.is_empty() && *rk == key)
            || kept.iter().any(|existing| normalize_pane_identity(existing) == key)
        {
            continue;
        }
        kept.push(trimmed.to_owned());
    }
    kept.join("  ·  ")
}

const fn pane_action_button_label(is_capturing: bool, is_viewing: bool, is_wasm: bool) -> &'static str {
    if is_capturing {
        "OPENING…"
    } else if is_viewing {
        "VIEWING"
    } else if is_wasm {
        "INSPECT"
    } else {
        "OPEN RIO"
    }
}

impl crate::shell::CockpitApp {
    pub(super) fn view_pane_group_section<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        group: &crate::core::HerdrPaneGroup<'a>,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let group_heading =
            format_pane_group_heading(&group.machine, &group.workspace_id, &group.tab_id);
        let group_count_label = if group.items.len() == 1 {
            "1 PANE".to_owned()
        } else {
            format!("{} PANES", group.items.len())
        };

        let mut col = iced::widget::column![
            iced::widget::container(
                iced::widget::row![
                    iced::widget::text(group_heading)
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(p.foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .width(iced::Length::Fill),
                    iced::widget::text(group_count_label)
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center)
                .width(iced::Length::Fill),
            )
            .padding([6, 16])
            .width(iced::Length::Fill)
            .style(crate::theme::table_head_style(p)),
        ];

        for item in &group.items {
            col = col
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(self.view_linked_pane_row(p, group, item, auth));
        }

        col.into()
    }

    fn view_linked_pane_row<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        group: &crate::core::HerdrPaneGroup<'a>,
        item: &crate::core::LinkedPaneItem<'a>,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let pane = item.pane;
        let meta = item.meta;
        let primary_label = select_pane_primary_label(
            item.attempt.map(|a| a.agent_name.as_str()),
            &group.tab_id,
            meta,
            &pane.pane_id,
        );
        let title_items = self.build_linked_pane_title_items(p, item, &primary_label);
        let raw_subtitle = crate::core::format_herdr_pane_subtitle(meta, &pane.command, &pane.title);
        let subtitle_text = deduplicate_pane_subtitle(
            &raw_subtitle,
            &primary_label,
            &group.workspace_id,
            &group.tab_id,
            &pane.pane_id,
            item.attempt.map(|a| a.repository.as_str()),
        );

        let mut left_col = iced::widget::column![
            crate::views::wrap_row(title_items)
                .spacing(8.0)
                .line_spacing(4.0),
        ]
        .spacing(4)
        .width(iced::Length::Fill);
        if !subtitle_text.is_empty() {
            left_col = left_col.push(
                iced::widget::text(subtitle_text)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );
        }

        let mut action_row = iced::widget::row![left_col]
            .spacing(8)
            .align_y(iced::Alignment::Center);

        if let Some(attempt) = item.attempt {
            action_row = self.push_attempt_action_buttons(action_row, p, attempt, auth);
        }
        action_row = action_row.push(self.view_open_rio_button(p, pane));

        iced::widget::container(action_row)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_open_rio_button<'a>(
        &self,
        p: crate::theme::KilnPalette,
        pane: &crate::core::PaneRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_viewing = self
            .rio_session
            .as_ref()
            .is_some_and(|s| s.machine == pane.machine && s.pane_id == pane.pane_id);
        let is_capturing = self
            .capture_in_flight
            .as_ref()
            .is_some_and(|(m, pid)| m == &pane.machine && pid == &pane.pane_id);
        let capture_label =
            pane_action_button_label(is_capturing, is_viewing, cfg!(target_arch = "wasm32"));
        let is_capture_highlighted = is_viewing || is_capturing;

        iced::widget::button(
            iced::widget::text(capture_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_capture_highlighted))
        .padding([5, 10])
        .on_press(crate::shell::Message::OpenRioPane(
            pane.machine.clone(),
            pane.pane_id.clone(),
        ))
        .into()
    }

    fn build_linked_pane_title_items<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        item: &crate::core::LinkedPaneItem<'a>,
        primary_label: &str,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let pane = item.pane;
        let meta = item.meta;
        let (badge_label, badge_tone) = crate::core::format_herdr_status_badge(meta);

        let mut title_items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
            crate::views::signal_badge(p, badge_tone, badge_label),
            iced::widget::text(primary_label.to_owned())
                .font(crate::views::FONT_MONO_BOLD)
                .size(13)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        ];

        if primary_label != pane.pane_id {
            title_items.push(
                iced::widget::text(format!("· {}", pane.pane_id))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }

        title_items.extend(self.build_linked_pane_meta_items(p, item));
        title_items
    }

    fn build_linked_pane_meta_items<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        item: &crate::core::LinkedPaneItem<'a>,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let mut title_items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(5);
        if let Some(a) = item.attempt {
            title_items.push(crate::views::signal_badge(
                p,
                crate::core::classify_attempt_phase_tone(&a.phase),
                a.phase.to_uppercase(),
            ));
            title_items.push(
                iced::widget::text(format!("{}  #{}", a.kind, a.fence))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }

        if let Some(m) = item.meta {
            if let Some(unseen) = m.unseen_turns
                && unseen > 0
            {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Warning,
                    format!("+{unseen} NEW"),
                ));
            }
            if let Some(turn) = m.turn {
                title_items.push(
                    iced::widget::text(format!("T#{turn}"))
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                );
            }
            if let Some(since_ms) = m.status_ms {
                let age = crate::core::format_herdr_elapsed_age(
                    since_ms,
                    crate::client::unix_now_ms(),
                );
                title_items.push(
                    iced::widget::text(age)
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                );
            }
            if let Some(parent) = &m.parent_pane_id {
                title_items.push(
                    iced::widget::text(format!("FROM {parent}"))
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                );
            }
            if m.backend
                .as_deref()
                .is_some_and(|b| b.eq_ignore_ascii_case("rex"))
            {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    "REX".to_owned(),
                ));
            }
            if m.osc7501_reported == Some(true) {
                let label = match m.status_records_count {
                    Some(n) if n > 1 => format!("7501 · {n}"),
                    _ => "7501".to_owned(),
                };
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    label,
                ));
            }
            if let Some(resume_prog) = &m.resume_program {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Success,
                    format!("RESUME {resume_prog}"),
                ));
            }
            for port in m.listening_ports.iter().take(4) {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Queued,
                    format!(":{port}"),
                ));
            }
            if m.focused {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    "FOCUSED".to_owned(),
                ));
            }
            if let Some(scroll) = &m.scroll
                && scroll.offset_from_bottom > 0
            {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Queued,
                    format!("UP:{}", scroll.offset_from_bottom),
                ));
            }
        }

        let other_viewers = crate::core::viewers_for_pane(
            &self.snapshot.presence,
            &item.pane.machine,
            &item.pane.pane_id,
            self.snapshot.whoami.as_ref(),
        );
        if let Some(viewing_label) = crate::core::format_viewing_indicator(&other_viewers) {
            title_items.push(
                iced::widget::text(viewing_label)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.info)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }
        title_items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_pane_group_heading_and_subtitle() {
        assert_eq!(
            format_pane_group_heading("britton-desktop", "aspen", "aspen:1"),
            "britton-desktop  /  aspen:1"
        );
        assert_eq!(
            format_pane_group_heading("aspen3", "fleet", "t11"),
            "aspen3  /  fleet  /  t11"
        );
        assert_eq!(
            select_pane_primary_label(None, "aspen:1", None, "t11"),
            "aspen:1"
        );
        assert_eq!(
            deduplicate_pane_subtitle(
                "aspen / 1  ·  omp  ·  ~/.../OnixResearch/aspen",
                "aspen:1",
                "aspen",
                "aspen:1",
                "t11",
                None,
            ),
            "omp  ·  ~/.../OnixResearch/aspen"
        );
        assert_eq!(
            deduplicate_pane_subtitle(
                "aspen:1  ·  omp  ·  ~/.../OnixResearch/aspen",
                "aspen:1",
                "aspen",
                "aspen:1",
                "t11",
                Some("onixresearch/aspen"),
            ),
            "onixresearch/aspen  ·  omp  ·  ~/.../OnixResearch/aspen"
        );
    }

    #[test]
    fn pane_action_label_uses_inspect_on_wasm_and_open_rio_on_native() {
        assert_eq!(pane_action_button_label(false, false, true), "INSPECT");
        assert_eq!(pane_action_button_label(false, false, false), "OPEN RIO");
        assert_eq!(pane_action_button_label(true, false, true), "OPENING…");
        assert_eq!(pane_action_button_label(false, true, true), "VIEWING");
    }
}
