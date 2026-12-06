//! Dedicated Merge Queue (Speculative Merge Train) cockpit view.
//!
//! Renders the live speculative batch pipeline (`MergeTrainStripCanvas`),
//! 6-KPI telemetry strip (covering all 12 counters), unified in-flight + queued
//! PR table (preventing false empty states while batches run), touched-path
//! overlap & mechanical-allowlist inspector, Tier-3 unwind-warning eject panel,
//! and bounded live events/hooks audit feed in NASA-1975 0px square geometry.

mod detail;
mod logic;
mod stage;
#[cfg(test)]
mod suite;
mod top;

struct TrainPolicyLimits<'a> {
    green_window_ms: u64,
    batch_wait_ms: u64,
    max_fifo_skips: u32,
    allowlist: &'a [crate::core::MergeTrainAllowlistRuleView],
}

fn extract_policy_limits(mt: &crate::core::MergeTrainStatusView) -> TrainPolicyLimits<'_> {
    let green_window_ms = mt
        .policy
        .as_ref()
        .map(|pol| pol.green_window_ms)
        .filter(|&w| w > 0)
        .unwrap_or(crate::core::DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS);
    let batch_wait_ms = mt
        .policy
        .as_ref()
        .map(|pol| pol.batch_wait_ms)
        .filter(|&w| w > 0)
        .unwrap_or(crate::core::DEFAULT_MERGE_TRAIN_BATCH_WAIT_MS);
    let max_fifo_skips = mt
        .policy
        .as_ref()
        .map(|pol| pol.max_fifo_skips)
        .filter(|&n| n > 0)
        .unwrap_or(crate::core::DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS);
    let allowlist = mt
        .policy
        .as_ref()
        .map(|pol| pol.allowlist_rules.as_slice())
        .unwrap_or(&[]);
    TrainPolicyLimits {
        green_window_ms,
        batch_wait_ms,
        max_fifo_skips,
        allowlist,
    }
}

fn build_unavailable_panel<'a>(
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let empty_panel = iced::widget::container(iced::widget::column![
        crate::views::panel_header(
            p,
            "MERGE QUEUE (SPECULATIVE MERGE TRAIN)",
            "GET /V1/MERGE-TRAIN/STATUS",
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(
            iced::widget::text(
                "Merge train status unavailable (server has not exposed /v1/merge-train/status yet).",
            )
            .font(crate::views::FONT_MONO)
            .size(12)
            .color(p.muted_foreground),
        )
        .padding([16, 16]),
    ])
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p));
    iced::widget::column![empty_panel].spacing(14).into()
}

fn build_train_canvas_panel<'a>(
    p: crate::theme::KilnPalette,
    mt: &'a crate::core::MergeTrainStatusView,
    selected_pr: Option<u64>,
    overlapping_with_selected: std::collections::BTreeSet<u64>,
) -> iced::Element<'a, crate::shell::Message> {
    let canvas_height = if mt.bisect.is_some() {
        stage::layout::CANVAS_HEIGHT_BISECT_LANE
    } else {
        stage::layout::CANVAS_HEIGHT_SINGLE_LANE
    };
    let canvas_subtitle = if mt.bisect.is_some() {
        "2-LANE BISECT ACTIVE · CLICK ANY PR BLOCK TO INSPECT"
    } else {
        "SPECULATIVE BATCH PIPELINE · CLICK ANY PR BLOCK TO INSPECT"
    };
    iced::widget::container(iced::widget::column![
        crate::views::panel_header(p, "SPECULATIVE TRAIN & BISECT TREE", canvas_subtitle),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(
            crate::views::clipped_canvas(stage::surface::MergeTrainStripCanvas {
                mt,
                selected_pr,
                overlapping_with_selected,
                palette: p,
            })
            .width(iced::Length::Fill)
            .height(iced::Length::Fixed(canvas_height)),
        )
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(canvas_height))
        .clip(true),
    ])
    .width(iced::Length::Fill)
    .clip(true)
    .style(crate::theme::framed_panel_style(p))
    .into()
}

struct SelectionContext {
    unified_rows: Vec<crate::core::MergeQueueUnifiedRow>,
    selected_idx: Option<usize>,
    selected_pr: Option<u64>,
    selected_path_info: Option<Vec<crate::core::PathOverlapInfo>>,
    overlapping_with_selected: std::collections::BTreeSet<u64>,
}

fn build_selection_context(
    mt: &crate::core::MergeTrainStatusView,
    selected_pref: Option<u64>,
    allowlist: &[crate::core::MergeTrainAllowlistRuleView],
) -> SelectionContext {
    let unified_rows = crate::core::project_merge_queue_rows(mt);
    let selected_idx = selected_pref
        .and_then(|pr| unified_rows.iter().position(|r| r.entry.pr_number == pr))
        .or_else(|| (!unified_rows.is_empty()).then_some(0));
    let selected_row = selected_idx.and_then(|idx| unified_rows.get(idx));
    let selected_pr = selected_row.map(|r| r.entry.pr_number);
    let selected_path_info = selected_row.map(|row| {
        crate::core::classify_pr_touched_paths(
            row.entry.pr_number,
            &row.entry.touched_paths,
            &unified_rows,
            allowlist,
        )
    });
    let overlapping_with_selected = selected_path_info
        .as_ref()
        .map(|infos| {
            infos
                .iter()
                .flat_map(|info| info.overlapping_prs.iter().copied())
                .collect()
        })
        .unwrap_or_default();
    SelectionContext {
        unified_rows,
        selected_idx,
        selected_pr,
        selected_path_info,
        overlapping_with_selected,
    }
}

fn build_body_sections<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    mt: &'a crate::core::MergeTrainStatusView,
    limits: &TrainPolicyLimits<'a>,
    actor: Option<String>,
) -> (
    iced::Element<'a, crate::shell::Message>,
    iced::Element<'a, crate::shell::Message>,
    iced::Element<'a, crate::shell::Message>,
) {
    let auth = app.caller_auth_context();
    let now_ms = app.snapshot.observed_at_ms;
    let can_mutate = auth.is_connected()
        && auth.permits_action(crate::core::ApiTokenAction::AdminControl)
        && actor.is_some();
    let sel = build_selection_context(mt, app.mq_selected_pr, limits.allowlist);
    let selected_row = sel.selected_idx.and_then(|idx| sel.unified_rows.get(idx));

    let train_canvas_card = build_train_canvas_panel(
        p,
        mt,
        sel.selected_pr,
        sel.overlapping_with_selected.clone(),
    );
    let table_card = detail::grid::build_unified_table(
        app,
        p,
        &detail::grid::QueueTableSpec {
            mt,
            all_rows: &sel.unified_rows,
            selected_pr: sel.selected_pr,
            overlapping_with_selected: &sel.overlapping_with_selected,
            now_ms,
            green_window_ms: limits.green_window_ms,
            max_fifo_skips: limits.max_fifo_skips,
            can_mutate,
            actor: actor.clone(),
        },
    );
    let inspector_card = detail::probe::build_inspector_card(
        app,
        p,
        &detail::probe::InspectorCardSpec {
            selected_row,
            path_infos: sel.selected_path_info.as_deref().unwrap_or(&[]),
            now_ms,
            green_window_ms: limits.green_window_ms,
            max_fifo_skips: limits.max_fifo_skips,
            queue_len: mt.queue.len(),
            can_mutate,
            actor,
        },
    );
    let events_card = top::audit::build_events_panel(p, &mt.recent_events);
    let detail_split = crate::views::adaptive_split(inspector_card, events_card)
        .min_row_width(660.0)
        .spacing(14.0)
        .ratio(crate::views::AdaptiveSplitRatio::Portions(11, 9))
        .into();
    (train_canvas_card, table_card, detail_split)
}

fn build_idle_fleet_context_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let enrolled_repos = app.snapshot.projects.len();
    let (lattice_passed, lattice_total) =
        top::banner::summarize_lattice_verdicts(app.snapshot.fleet_pulse.as_ref());
    let right_label = format!(
        "{enrolled_repos} ENROLLED REPOS · {lattice_passed}/{lattice_total} LATTICE GATES"
    );

    let mut body = iced::widget::column![
        crate::views::panel_header(p, "IDLE · READY FOR PRs", right_label),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ]
    .width(iced::Length::Fill);

    let mut content = iced::widget::column![
        iced::widget::text(format!(
            "Merge train is idle across {enrolled_repos} enrolled repositories. Recent Lattice gate verdicts:"
        ))
        .font(crate::views::FONT_MONO)
        .size(11)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(6)
    .width(iced::Length::Fill);

    let runs = app
        .snapshot
        .fleet_pulse
        .as_ref()
        .map_or(&[][..], |fp| fp.lattice_runs.as_slice());
    if runs.is_empty() {
        content = content.push(
            iced::widget::text("No recent Lattice gate runs recorded in fleet pulse yet.")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
        );
    } else {
        for run in runs.iter().take(5) {
            content = content.push(
                iced::widget::row![
                    crate::views::signal_badge(p, run.verdict_tone(), run.verdict.to_uppercase()),
                    iced::widget::text(run.format_run_line())
                        .font(crate::views::FONT_MONO)
                        .size(11)
                        .color(p.foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            );
        }
    }

    body = body.push(
        iced::widget::container(content)
            .padding([10, 16])
            .width(iced::Length::Fill),
    );

    iced::widget::container(body)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

impl crate::shell::CockpitApp {
    pub(crate) fn view_merge_queue(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let actor = self.active_actor_label();
        let can_mutate = auth.is_connected()
            && auth.permits_action(crate::core::ApiTokenAction::AdminControl)
            && actor.is_some();

        let Some(mt) = &self.snapshot.merge_train else {
            return build_unavailable_panel(p);
        };

        let limits = extract_policy_limits(mt);
        let header_card = top::banner::build_header_panel(
            self,
            p,
            &top::banner::HeaderPanelSpec {
                mt,
                can_mutate,
                batch_wait_ms: limits.batch_wait_ms,
                max_fifo_skips: limits.max_fifo_skips,
                actor: actor.clone(),
            },
        );
        let kpi_strip = top::metrics::build_kpi_strip(p, mt);
        let (train_canvas_card, table_card, detail_split) =
            build_body_sections(self, p, mt, &limits, actor);

        let mut page = iced::widget::column![header_card]
            .spacing(14)
            .width(iced::Length::Fill);
        if self.mq_show_enqueue_form {
            page = page.push(top::drawer::build_enqueue_panel(self, p, mt));
        }
        if top::banner::is_merge_train_idle(mt) {
            page = page.push(build_idle_fleet_context_panel(self, p));
        }
        page.push(kpi_strip)
            .push(train_canvas_card)
            .push(table_card)
            .push(detail_split)
            .into()
    }
}
