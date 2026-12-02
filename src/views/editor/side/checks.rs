//! Validation summary and live diagnostics & traceability section.

pub(crate) struct ValidationSummary {
    pub(crate) node_severity: std::collections::BTreeMap<
        rat_nodegraph::model::NodeId,
        crate::blueprint::DiagnosticSeverity,
    >,
    pub(crate) err_count: usize,
    pub(crate) warn_count: usize,
}

pub(crate) fn summarize_diagnostics(
    diags: &[crate::blueprint::GraphDiagnostic],
) -> ValidationSummary {
    let mut node_severity = std::collections::BTreeMap::new();
    let mut err_count = 0usize;
    let mut warn_count = 0usize;
    for d in diags {
        match d.severity {
            crate::blueprint::DiagnosticSeverity::Error => err_count += 1,
            crate::blueprint::DiagnosticSeverity::Warning => warn_count += 1,
        }
        if let Some(nid) = d.node_id {
            node_severity
                .entry(nid)
                .and_modify(|existing| {
                    if d.severity < *existing {
                        *existing = d.severity;
                    }
                })
                .or_insert(d.severity);
        }
    }
    ValidationSummary {
        node_severity,
        err_count,
        warn_count,
    }
}

pub(super) fn build_diagnostics_section<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    diags: &[crate::blueprint::GraphDiagnostic],
) -> iced::Element<'a, crate::shell::Message> {
    let ed = &app.graph_editor;
    let mut diag_body = iced::widget::column![].spacing(5);
    if diags.is_empty() {
        let pass_label = if ed.domain == crate::blueprint::EditorDomain::Lattice {
            "ALL LATTICE CHECKS PASS".to_owned()
        } else {
            "ALL CAIRN TRACEABILITY CHECKS PASS".to_owned()
        };
        diag_body = diag_body.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Success,
            pass_label,
        ));
    } else {
        for diag in diags {
            diag_body = diag_body.push(build_diagnostic_row(p, diag));
        }
    }

    iced::widget::column![
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        crate::views::panel_header(
            p,
            "DIAGNOSTICS & TRACEABILITY",
            format!("{} ITEMS", diags.len()),
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(diag_body).padding([10, 12]),
    ]
    .width(iced::Length::Fill)
    .into()
}

fn build_diagnostic_row<'a>(
    p: crate::theme::KilnPalette,
    diag: &crate::blueprint::GraphDiagnostic,
) -> iced::Element<'a, crate::shell::Message> {
    let (tone, tag) = match diag.severity {
        crate::blueprint::DiagnosticSeverity::Error => (crate::theme::SignalTone::Danger, "ERR"),
        crate::blueprint::DiagnosticSeverity::Warning => (crate::theme::SignalTone::Warning, "WRN"),
    };
    let mut drow = iced::widget::row![
        crate::views::signal_badge(p, tone, tag.to_owned()),
        iced::widget::text(diag.message.clone())
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    if let Some(nid) = diag.node_id {
        drow = drow.push(
            iced::widget::button(
                iced::widget::text("FOCUS")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::ghost_button_style(p))
            .padding([2, 6])
            .on_press(crate::shell::Message::EditorFocusDiagnosticNode(nid)),
        );
    }
    drow.into()
}
