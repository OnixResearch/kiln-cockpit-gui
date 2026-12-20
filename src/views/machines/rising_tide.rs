//! Live Aspen-backed Rising-Tide Fleet Capability Matrix panel (`02 MACHINES`).
//!
//! Pure view-model projection (`project_rising_tide_panel_view_model`) + thin
//! responsive `iced` view rendering the 9-repo x 6-column verification matrix,
//! status badges (`verified`, `stale`, `not_recorded`, `not_applicable`, `failed`),
//! BLAKE3 receipt / ChaosControl replay tooltips & expandable details, and the
//! mandatory `non_claims` footer.

const RECEIPT_PREVIEW_HEX_CHARS: usize = 10;
const WORLD_DIGEST_PREVIEW_HEX_CHARS: usize = 12;

/// Pure view-model for one cell in a repository row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RisingTideCellVm {
    pub(crate) column: crate::core::RisingTideColumn,
    pub(crate) status: crate::core::RisingTideCellStatus,
    pub(crate) compact_label: &'static str,
    pub(crate) full_label: &'static str,
    pub(crate) tone: crate::theme::SignalTone,
}

/// Pure view-model for one repository row in the Rising-Tide capability matrix.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RisingTideRowVm {
    pub(crate) repo: String,
    pub(crate) cells: [RisingTideCellVm; 6],
    pub(crate) receipt_preview: Option<String>,
    pub(crate) replay_preview: Option<String>,
    pub(crate) tooltip_text: String,
    pub(crate) receipt_refs: Vec<String>,
    pub(crate) chaoscontrol_replay_digests: Vec<String>,
    pub(crate) repo_rev: Option<String>,
    pub(crate) stale_reason: Option<String>,
    pub(crate) non_claims: Vec<String>,
    pub(crate) has_stale: bool,
    pub(crate) has_failed: bool,
}

/// Pure view-model projection for the Rising-Tide Fleet Capability Matrix panel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RisingTidePanelViewModel {
    pub(crate) subtitle: String,
    pub(crate) loaded: bool,
    pub(crate) column_schema: crate::core::RisingTideColumnSchema,
    pub(crate) source_badge: Option<(String, crate::theme::SignalTone)>,
    pub(crate) promotion_badge: (String, crate::theme::SignalTone),
    pub(crate) counter_badges: Vec<(String, crate::theme::SignalTone)>,
    pub(crate) world_state_line: Option<String>,
    pub(crate) rows: Vec<RisingTideRowVm>,
    pub(crate) non_claims_footer: Vec<String>,
    pub(crate) empty_notice: Option<String>,
}

/// Projects an optional [`crate::core::RisingTideMatrixSnapshot`] into a deterministic,
/// `iced`-free [`RisingTidePanelViewModel`].
#[must_use]
pub(crate) fn project_rising_tide_panel_view_model(
    matrix: Option<&crate::core::RisingTideMatrixSnapshot>,
) -> RisingTidePanelViewModel {
    let Some(snapshot) = matrix else {
        return RisingTidePanelViewModel {
            subtitle: "ASPEN.RISING-TIDE.MATRIX.V1 · ONIXOS.FLEET-CAPABILITY-REPORT.V1".to_owned(),
            loaded: false,
            column_schema: crate::core::RisingTideColumnSchema::OnixosCapability,
            source_badge: None,
            promotion_badge: ("NO MATRIX ATTACHED".to_owned(), crate::theme::SignalTone::Queued),
            counter_badges: vec![
                ("VERIFIED: 0".to_owned(), crate::theme::SignalTone::Queued),
                ("STALE: 0".to_owned(), crate::theme::SignalTone::Queued),
                ("NOT REC: 0".to_owned(), crate::theme::SignalTone::Queued),
                ("N/A: 0".to_owned(), crate::theme::SignalTone::Queued),
            ],
            world_state_line: None,
            rows: Vec::new(),
            non_claims_footer: Vec::new(),
            empty_notice: Some(
                "No Rising-Tide fleet capability snapshot attached yet. Connect an Aspen matrix stream (rising_tide_matrix) or attach an onixos.fleet-capability-report.v1 / aspen.rising-tide.matrix.v1 snapshot."
                    .to_owned(),
            ),
        };
    };

    let summary = snapshot.summary;
    let source_tone = match snapshot.source {
        crate::core::RisingTideMatrixSource::AspenRisingTideMatrix => {
            crate::theme::SignalTone::Info
        }
        crate::core::RisingTideMatrixSource::OnixosFleetCapabilityReport => {
            crate::theme::SignalTone::Queued
        }
    };
    let source_badge = Some((snapshot.source.badge_label().to_owned(), source_tone));

    let promotion_badge = if summary.promotion_ready {
        (
            "PROMOTION READY".to_owned(),
            crate::theme::SignalTone::Success,
        )
    } else if summary.failed_cells > 0 {
        (
            "PROMOTION BLOCKED · FAILED".to_owned(),
            crate::theme::SignalTone::Danger,
        )
    } else if summary.stale_cells > 0 {
        (
            "PROMOTION BLOCKED · STALE".to_owned(),
            crate::theme::SignalTone::Warning,
        )
    } else {
        (
            "PROMOTION BLOCKED · INCOMPLETE".to_owned(),
            crate::theme::SignalTone::Queued,
        )
    };

    let mut counter_badges = Vec::with_capacity(6);
    counter_badges.push((
        format!("VERIFIED: {}", summary.verified_cells),
        if summary.verified_cells > 0 {
            crate::theme::SignalTone::Success
        } else {
            crate::theme::SignalTone::Queued
        },
    ));
    counter_badges.push((
        format!("STALE: {}", summary.stale_cells),
        if summary.stale_cells > 0 {
            crate::theme::SignalTone::Warning
        } else {
            crate::theme::SignalTone::Queued
        },
    ));
    counter_badges.push((
        format!("NOT REC: {}", summary.not_recorded_cells),
        crate::theme::SignalTone::Queued,
    ));
    counter_badges.push((
        format!("N/A: {}", summary.not_applicable_cells),
        crate::theme::SignalTone::Info,
    ));
    if summary.failed_cells > 0 {
        counter_badges.push((
            format!("FAILED: {}", summary.failed_cells),
            crate::theme::SignalTone::Danger,
        ));
    }
    if snapshot.rejected_receipts_count > 0 {
        counter_badges.push((
            format!("REJECTED: {}", snapshot.rejected_receipts_count),
            crate::theme::SignalTone::Warning,
        ));
    }

    let world_state_line = build_world_state_line(snapshot);
    let rows = snapshot.rows.iter().map(project_row_vm).collect();
    let subtitle = format!(
        "{} · {} REPOS · {} CELLS",
        snapshot.schema.to_uppercase(),
        summary.total_rows,
        summary.total_cells
    );

    RisingTidePanelViewModel {
        subtitle,
        loaded: true,
        column_schema: snapshot.column_schema,
        source_badge,
        promotion_badge,
        counter_badges,
        world_state_line,
        rows,
        non_claims_footer: snapshot.non_claims.clone(),
        empty_notice: None,
    }
}

fn build_world_state_line(snapshot: &crate::core::RisingTideMatrixSnapshot) -> Option<String> {
    let mut parts = Vec::with_capacity(3);
    if let Some(digest) = &snapshot.world_state_digest {
        parts.push(format!(
            "WORLD: {}",
            crate::core::abbreviate_digest(digest, WORLD_DIGEST_PREVIEW_HEX_CHARS)
        ));
    }
    if let Some(ev_schema) = &snapshot.evidence_schema {
        parts.push(format!("EVIDENCE: {ev_schema}"));
    }
    if !snapshot.anti_substitution_rules.is_empty() {
        parts.push(format!(
            "ANTI-SUB RULES: {}",
            snapshot.anti_substitution_rules.len()
        ));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

fn project_row_vm(row: &crate::core::RisingTideMatrixRow) -> RisingTideRowVm {
    let [c0, c1, c2, c3, c4, c5] = row.cells();
    let cells = [
        cell_vm(c0.0, c0.1),
        cell_vm(c1.0, c1.1),
        cell_vm(c2.0, c2.1),
        cell_vm(c3.0, c3.1),
        cell_vm(c4.0, c4.1),
        cell_vm(c5.0, c5.1),
    ];

    let receipt_preview = row.receipt_refs.first().map(|first| {
        let short = crate::core::abbreviate_digest(first, RECEIPT_PREVIEW_HEX_CHARS);
        let extra = row.receipt_refs.len().saturating_sub(1);
        if extra > 0 {
            format!("{short} +{extra}")
        } else {
            short
        }
    });

    let replay_preview = row.chaoscontrol_replay_digests.first().map(|first| {
        let short = crate::core::abbreviate_digest(first, RECEIPT_PREVIEW_HEX_CHARS);
        let extra = row.chaoscontrol_replay_digests.len().saturating_sub(1);
        if extra > 0 {
            format!("CC {short} +{extra}")
        } else {
            format!("CC {short}")
        }
    });

    RisingTideRowVm {
        repo: row.repo.clone(),
        cells,
        receipt_preview,
        replay_preview,
        tooltip_text: row.format_receipt_tooltip(),
        receipt_refs: row.receipt_refs.clone(),
        chaoscontrol_replay_digests: row.chaoscontrol_replay_digests.clone(),
        repo_rev: row.repo_rev.clone(),
        stale_reason: row.stale_reason.clone(),
        non_claims: row.non_claims.clone(),
        has_stale: row.has_stale(),
        has_failed: row.has_failed(),
    }
}

const fn cell_vm(
    column: crate::core::RisingTideColumn,
    status: crate::core::RisingTideCellStatus,
) -> RisingTideCellVm {
    RisingTideCellVm {
        column,
        status,
        compact_label: status.compact_badge_label(),
        full_label: status.badge_label(),
        tone: status.signal_tone(),
    }
}

impl crate::shell::CockpitApp {
    /// Renders the Rising-Tide Fleet Capability Matrix panel inside `02 MACHINES`.
    pub(super) fn view_rising_tide_matrix_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let vm = project_rising_tide_panel_view_model(self.snapshot.rising_tide_matrix.as_ref());

        let header = iced::widget::container(
            iced::widget::column![
                iced::widget::text("RISING-TIDE FLEET CAPABILITY MATRIX")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
                iced::widget::text(vm.subtitle.clone())
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            ]
            .spacing(2)
            .width(iced::Length::Fill),
        )
        .padding([8, 12])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p));

        let mut panel = iced::widget::column![
            header,
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ]
        .width(iced::Length::Fill);

        if vm.loaded {
            panel = panel.push(self.view_rising_tide_loaded_body(p, &vm));
            if !vm.non_claims_footer.is_empty() {
                panel = panel
                    .push(
                        iced::widget::horizontal_rule(1)
                            .style(crate::theme::hairline_rule_style(p)),
                    )
                    .push(render_non_claims_footer(p, &vm.non_claims_footer));
            }
        } else {
            panel = panel.push(render_rising_tide_empty_body(p, &vm));
        }

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_rising_tide_loaded_body<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        vm: &RisingTidePanelViewModel,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut badge_items = Vec::with_capacity(vm.counter_badges.len().saturating_add(2));
        if let Some((label, tone)) = &vm.source_badge {
            badge_items.push(crate::views::signal_badge(p, *tone, label.clone()));
        }
        badge_items.push(crate::views::signal_badge(
            p,
            vm.promotion_badge.1,
            vm.promotion_badge.0.clone(),
        ));
        for (label, tone) in &vm.counter_badges {
            badge_items.push(crate::views::signal_badge(p, *tone, label.clone()));
        }

        let mut body = iced::widget::column![
            crate::views::wrap_row(badge_items)
                .spacing(6.0)
                .line_spacing(4.0),
        ]
        .spacing(8)
        .width(iced::Length::Fill);

        if let Some(world_line) = &vm.world_state_line {
            body = body.push(
                iced::widget::text(world_line.clone())
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            );
        }

        let expanded_repo = self.hud.expanded_rising_tide_repo.as_deref();
        let narrow = render_compact_rows(p, vm.column_schema, &vm.rows, expanded_repo);
        let medium = render_compact_rows(p, vm.column_schema, &vm.rows, expanded_repo);
        let wide = render_wide_table(p, vm.column_schema, &vm.rows, expanded_repo);
        body = body.push(crate::views::width_switch(
            [narrow, medium, wide],
            (720.0, 920.0),
        ));

        iced::widget::container(body)
            .padding([10, 12])
            .width(iced::Length::Fill)
            .into()
    }
}

fn render_rising_tide_empty_body<'a>(
    p: crate::theme::KilnPalette,
    vm: &RisingTidePanelViewModel,
) -> iced::Element<'a, crate::shell::Message> {
    let mut badges = Vec::with_capacity(vm.counter_badges.len().saturating_add(1));
    badges.push(crate::views::signal_badge(
        p,
        vm.promotion_badge.1,
        vm.promotion_badge.0.clone(),
    ));
    for (label, tone) in &vm.counter_badges {
        badges.push(crate::views::signal_badge(p, *tone, label.clone()));
    }
    let notice = vm.empty_notice.clone().unwrap_or_default();
    iced::widget::container(
        iced::widget::column![
            crate::views::wrap_row(badges)
                .spacing(6.0)
                .line_spacing(4.0),
            iced::widget::text(notice)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(6)
        .width(iced::Length::Fill),
    )
    .padding([10, 12])
    .width(iced::Length::Fill)
    .into()
}

fn render_wide_table<'a>(
    p: crate::theme::KilnPalette,
    column_schema: crate::core::RisingTideColumnSchema,
    rows: &[RisingTideRowVm],
    expanded_repo: Option<&str>,
) -> iced::Element<'a, crate::shell::Message> {
    let mut header_row = iced::widget::row![
        iced::widget::container(
            iced::widget::text("REPO")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(iced::Length::FillPortion(3)),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    for col in crate::core::RisingTideColumn::ALL {
        header_row = header_row.push(
            iced::widget::container(
                iced::widget::text(col.short_label_for(column_schema))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(iced::Length::FillPortion(2)),
        );
    }

    header_row = header_row.push(
        iced::widget::container(
            iced::widget::text("RECEIPT · REPLAY")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(iced::Length::FillPortion(4)),
    );

    let mut table = iced::widget::column![
        iced::widget::container(header_row)
            .padding([5, 6])
            .width(iced::Length::Fill)
            .style(crate::theme::table_head_style(p)),
    ]
    .spacing(2)
    .width(iced::Length::Fill);

    for row in rows {
        let is_expanded = expanded_repo == Some(row.repo.as_str());
        let chevron = if is_expanded { "▼" } else { "►" };
        let repo_btn = iced::widget::button(
            iced::widget::text(format!("{chevron} {}", row.repo))
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(if row.has_failed {
                    p.danger
                } else if row.has_stale {
                    p.warning
                } else {
                    p.foreground
                })
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        )
        .padding([3, 4])
        .width(iced::Length::FillPortion(3))
        .style(crate::theme::row_select_button_style(p, is_expanded))
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::ToggleExpandRisingTideRepo(row.repo.clone()),
        ));

        let mut line = iced::widget::row![repo_btn]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .width(iced::Length::Fill);

        for cell in &row.cells {
            line = line.push(
                iced::widget::container(crate::views::signal_badge(
                    p,
                    cell.tone,
                    cell.compact_label.to_owned(),
                ))
                .width(iced::Length::FillPortion(2)),
            );
        }

        let receipt_cell = render_receipt_summary_with_tooltip(p, row);
        line = line.push(iced::widget::container(receipt_cell).width(iced::Length::FillPortion(4)));

        table = table
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(
                iced::widget::container(line)
                    .padding([4, 6])
                    .width(iced::Length::Fill),
            );

        if is_expanded {
            table = table.push(render_row_detail_drawer(p, row));
        }
    }

    table.into()
}

fn render_compact_rows<'a>(
    p: crate::theme::KilnPalette,
    column_schema: crate::core::RisingTideColumnSchema,
    rows: &[RisingTideRowVm],
    expanded_repo: Option<&str>,
) -> iced::Element<'a, crate::shell::Message> {
    let mut list = iced::widget::column![].spacing(6).width(iced::Length::Fill);

    for (idx, row) in rows.iter().enumerate() {
        if idx > 0 {
            list = list
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
        }
        let is_expanded = expanded_repo == Some(row.repo.as_str());
        let chevron = if is_expanded { "▼" } else { "►" };
        let header_btn = iced::widget::button(
            iced::widget::text(format!("{chevron} {}", row.repo))
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(if row.has_failed {
                    p.danger
                } else if row.has_stale {
                    p.warning
                } else {
                    p.foreground
                })
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        )
        .padding([3, 6])
        .style(crate::theme::row_select_button_style(p, is_expanded))
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::ToggleExpandRisingTideRepo(row.repo.clone()),
        ));

        let mut cell_badges: Vec<iced::Element<'a, crate::shell::Message>> =
            Vec::with_capacity(row.cells.len());
        for cell in &row.cells {
            cell_badges.push(crate::views::signal_badge(
                p,
                cell.tone,
                format!(
                    "{}: {}",
                    cell.column.short_label_for(column_schema),
                    cell.compact_label
                ),
            ));
        }

        let mut card = iced::widget::column![
            crate::views::wrap_row(vec![
                header_btn.into(),
                render_receipt_summary_with_tooltip(p, row),
            ])
            .spacing(6.0)
            .line_spacing(4.0),
            crate::views::wrap_row(cell_badges)
                .spacing(4.0)
                .line_spacing(4.0),
        ]
        .spacing(4)
        .width(iced::Length::Fill);

        if is_expanded {
            card = card.push(render_row_detail_drawer(p, row));
        }

        list = list.push(card);
    }

    list.into()
}

fn render_receipt_summary_with_tooltip<'a>(
    p: crate::theme::KilnPalette,
    row: &RisingTideRowVm,
) -> iced::Element<'a, crate::shell::Message> {
    let summary_label = match (&row.receipt_preview, &row.replay_preview) {
        (Some(rec), Some(rep)) => format!("{rec} · {rep}"),
        (Some(rec), None) => rec.clone(),
        (None, Some(rep)) => rep.clone(),
        (None, None) => "no receipts".to_owned(),
    };
    let tone_color = if row.receipt_preview.is_some() || row.replay_preview.is_some() {
        p.info
    } else {
        p.muted_foreground
    };

    let trigger = iced::widget::text(summary_label)
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(tone_color)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph);

    let tip_content = iced::widget::container(
        iced::widget::text(row.tooltip_text.clone())
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .padding([6, 8])
    .style(crate::theme::framed_panel_style(p));

    iced::widget::tooltip(trigger, tip_content, iced::widget::tooltip::Position::Top)
        .gap(4)
        .into()
}

fn render_row_detail_drawer<'a>(
    p: crate::theme::KilnPalette,
    row: &RisingTideRowVm,
) -> iced::Element<'a, crate::shell::Message> {
    let mut detail = iced::widget::column![].spacing(4).width(iced::Length::Fill);

    if let Some(rev) = &row.repo_rev {
        detail = detail.push(
            iced::widget::text(format!("REV: {rev}"))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        );
    }

    if let Some(reason) = &row.stale_reason {
        detail = detail.push(
            iced::widget::text(format!("STALE REASON: {reason}"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.warning)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        );
    }

    let mut chips: Vec<iced::Element<'a, crate::shell::Message>> = Vec::new();
    for digest in &row.receipt_refs {
        let short = crate::core::abbreviate_digest(digest, RECEIPT_PREVIEW_HEX_CHARS);
        chips.push(crate::views::chrome::copy_chip(
            p,
            format!("RECEIPT {short}"),
            digest.clone(),
        ));
    }
    for digest in &row.chaoscontrol_replay_digests {
        let short = crate::core::abbreviate_digest(digest, RECEIPT_PREVIEW_HEX_CHARS);
        chips.push(crate::views::chrome::copy_chip(
            p,
            format!("CC-REPLAY {short}"),
            digest.clone(),
        ));
    }
    if !chips.is_empty() {
        detail = detail.push(crate::views::wrap_row(chips).spacing(6.0).line_spacing(4.0));
    } else {
        detail = detail.push(
            iced::widget::text("RECEIPTS: none recorded for this repository")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        );
    }

    for nc in &row.non_claims {
        detail = detail.push(
            iced::widget::text(format!("NON-CLAIM: {nc}"))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        );
    }

    iced::widget::container(detail)
        .padding([6, 10])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}

fn render_non_claims_footer<'a>(
    p: crate::theme::KilnPalette,
    non_claims: &[String],
) -> iced::Element<'a, crate::shell::Message> {
    let mut footer = iced::widget::column![
        iced::widget::text("EXPLICIT NON-CLAIMS")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    ]
    .spacing(3)
    .width(iced::Length::Fill);

    for claim in non_claims {
        footer = footer.push(
            iced::widget::text(format!("· {claim}"))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        );
    }

    iced::widget::container(footer)
        .padding([8, 12])
        .width(iced::Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const DIGEST_B: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    #[test]
    fn projects_graceful_empty_state_when_no_snapshot_attached() {
        let vm = project_rising_tide_panel_view_model(None);
        assert!(!vm.loaded);
        assert!(vm.rows.is_empty());
        assert!(vm.source_badge.is_none());
        assert_eq!(vm.promotion_badge.0, "NO MATRIX ATTACHED");
        assert!(vm.empty_notice.is_some());
    }

    #[test]
    fn projects_stale_degradation_and_receipt_previews() -> Result<(), String> {
        let raw = serde_json::json!({
            "schema": crate::core::ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1,
            "evidence_schema": crate::core::RISING_TIDE_EVIDENCE_SCHEMA_V1,
            "world_state_digest": format!("blake3:{DIGEST_A}"),
            "rows": [
                {
                    "repo": "OnixOS",
                    "code_wired": "verified",
                    "unit_verified": "verified",
                    "chaoscontrol_vm_verified": "stale",
                    "live_x86_64_verified": "not_recorded",
                    "live_aarch64_verified": "not_applicable",
                    "cross_host_verified": "not_recorded",
                    "receipt_refs": [format!("blake3:{DIGEST_A}")],
                    "chaoscontrol_replay_digests": [DIGEST_B],
                    "stale_reason": "campaign seed digest predates HEAD",
                    "non_claims": ["vm-only-does-not-prove-hardware"]
                }
            ],
            "non_claims": ["stale-cells-block-promotion"]
        });
        let snapshot =
            crate::core::parse_rising_tide_matrix_json(&raw).map_err(|err| err.to_string())?;
        let vm = project_rising_tide_panel_view_model(Some(&snapshot));

        assert!(vm.loaded);
        assert_eq!(
            vm.source_badge,
            Some(("ASPEN LIVE".to_owned(), crate::theme::SignalTone::Info))
        );
        assert_eq!(
            vm.promotion_badge,
            (
                "PROMOTION BLOCKED · STALE".to_owned(),
                crate::theme::SignalTone::Warning
            )
        );
        assert!(
            vm.counter_badges
                .contains(&("VERIFIED: 2".to_owned(), crate::theme::SignalTone::Success))
        );
        assert!(
            vm.counter_badges
                .contains(&("STALE: 1".to_owned(), crate::theme::SignalTone::Warning))
        );
        assert!(
            vm.counter_badges
                .contains(&("NOT REC: 2".to_owned(), crate::theme::SignalTone::Queued))
        );
        assert!(
            vm.counter_badges
                .contains(&("N/A: 1".to_owned(), crate::theme::SignalTone::Info))
        );
        assert_eq!(vm.non_claims_footer, vec!["stale-cells-block-promotion"]);

        let Some(row) = vm.rows.first() else {
            return Err("expected 1 projected row".to_owned());
        };
        assert!(row.has_stale);
        assert!(row.receipt_preview.is_some());
        assert!(row.replay_preview.is_some());
        assert!(row.tooltip_text.contains(DIGEST_A));
        assert!(row.tooltip_text.contains(DIGEST_B));
        Ok(())
    }

    #[test]
    fn projects_promotion_ready_and_failed_states_distinctly() -> Result<(), String> {
        let ready_raw = serde_json::json!({
            "schema": crate::core::ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1,
            "evaluated_at_unix_secs": 1_766_250_000u64,
            "columns": [
                "loopback_unit",
                "cassette_replay",
                "deterministic_chaos_control_vm",
                "fresh_physical_host",
                "cross_host_live",
                "world_promotion"
            ],
            "rows": [{
                "repo": "Onix-Darwin",
                "expected_git_rev": "f970811",
                "cells": {
                    "loopback_unit": {
                        "state": "verified",
                        "receipt_blake3_refs": [DIGEST_A],
                        "hosts": ["britton-mac"],
                        "non_claims": ["darwin-unit-verified"],
                        "stale_reasons": []
                    },
                    "cassette_replay": {
                        "state": "verified",
                        "receipt_blake3_refs": [DIGEST_A],
                        "hosts": ["britton-mac"],
                        "non_claims": ["darwin-cassette-verified"],
                        "stale_reasons": []
                    },
                    "deterministic_chaos_control_vm": {
                        "state": "not_applicable",
                        "receipt_blake3_refs": [],
                        "hosts": [],
                        "non_claims": [],
                        "stale_reasons": []
                    },
                    "fresh_physical_host": {
                        "state": "verified",
                        "receipt_blake3_refs": [DIGEST_A],
                        "hosts": ["britton-mac"],
                        "non_claims": ["darwin-host-verified"],
                        "stale_reasons": []
                    },
                    "cross_host_live": {
                        "state": "verified",
                        "receipt_blake3_refs": [DIGEST_A],
                        "hosts": ["britton-mac"],
                        "non_claims": ["darwin-cross-host-verified"],
                        "stale_reasons": []
                    },
                    "world_promotion": {
                        "state": "verified",
                        "receipt_blake3_refs": [DIGEST_A],
                        "hosts": ["britton-mac"],
                        "non_claims": ["darwin-world-promoted"],
                        "stale_reasons": []
                    }
                }
            }],
            "rejected_receipts": [{ "reason": "untrusted_signer" }],
            "unmapped_receipt_blake3s": []
        });
        let ready = crate::core::parse_rising_tide_matrix_json(&ready_raw)
            .map_err(|err| err.to_string())?;
        let ready_vm = project_rising_tide_panel_view_model(Some(&ready));
        assert_eq!(
            ready_vm.column_schema,
            crate::core::RisingTideColumnSchema::AspenProvenance
        );
        assert_eq!(
            ready_vm.promotion_badge,
            (
                "PROMOTION READY".to_owned(),
                crate::theme::SignalTone::Success
            )
        );
        assert!(
            ready_vm
                .counter_badges
                .contains(&("VERIFIED: 5".to_owned(), crate::theme::SignalTone::Success))
        );
        assert!(
            ready_vm
                .counter_badges
                .contains(&("N/A: 1".to_owned(), crate::theme::SignalTone::Info))
        );
        assert!(
            ready_vm
                .counter_badges
                .contains(&("REJECTED: 1".to_owned(), crate::theme::SignalTone::Warning))
        );

        let failed_raw = serde_json::json!({
            "schema": crate::core::ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [{
                "repo": "OnixOS",
                "code_wired": "verified",
                "unit_verified": "failed",
                "chaoscontrol_vm_verified": "not_recorded",
                "live_x86_64_verified": "not_recorded",
                "live_aarch64_verified": "not_applicable",
                "cross_host_verified": "not_recorded",
                "non_claims": ["failed-unit-run"]
            }],
            "non_claims": ["failed-matrix-non-claim"]
        });
        let failed = crate::core::parse_rising_tide_matrix_json(&failed_raw)
            .map_err(|err| err.to_string())?;
        let failed_vm = project_rising_tide_panel_view_model(Some(&failed));
        assert_eq!(
            failed_vm.promotion_badge,
            (
                "PROMOTION BLOCKED · FAILED".to_owned(),
                crate::theme::SignalTone::Danger
            )
        );
        assert!(
            failed_vm
                .counter_badges
                .contains(&("FAILED: 1".to_owned(), crate::theme::SignalTone::Danger))
        );
        Ok(())
    }
}
