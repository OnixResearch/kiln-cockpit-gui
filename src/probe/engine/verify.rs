//! Global layout/text invariants and headless view inspection entry point.

impl<'a> super::traverse::WalkCtx<'a> {
    pub(crate) fn finalize_global_checks(&mut self) {
        self.check_scrollable_widths();
        self.check_interactive_overlaps_and_caps();
        self.hscroll_rects
            .sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
        for sample in self.drawn_texts {
            self.check_single_text_sample(sample);
        }
    }

    fn check_single_text_sample(&mut self, sample: &super::model::DrawnTextSample) {
        let trimmed = sample.content.trim();
        if trimmed.is_empty() {
            return;
        }
        if trimmed.to_ascii_lowercase().contains("cordon") {
            self.push_violation(
                super::model::ViolationKind::StaleTerminology,
                format!("stale 'cordon'/'uncordon' text rendered: '{trimmed}'"),
            );
        }
        if sample.from_canvas {
            return;
        }
        if let Some(bad_ch) = trimmed
            .chars()
            .find(|ch| super::FORBIDDEN_MONO_GLYPHS.contains(ch))
        {
            let snippet: String = trimmed.chars().take(48).collect();
            self.push_violation(
                super::model::ViolationKind::MissingGlyph,
                format!(
                    "forbidden/tofu glyph '{}' (U+{:04X}) in UI text: '{snippet}'",
                    bad_ch,
                    u32::from(bad_ch)
                ),
            );
        }
        self.check_text_contrast_and_clipping(sample, trimmed);
    }

    fn check_text_contrast_and_clipping(
        &mut self,
        sample: &super::model::DrawnTextSample,
        trimmed: &str,
    ) {
        let h_start = self
            .hscroll_rects
            .partition_point(|hr| hr.y + hr.height < sample.bounds.y - 2.0);
        let is_inside_hscroll = self
            .hscroll_rects
            .get(h_start..)
            .unwrap_or(&[])
            .iter()
            .take_while(|hr| hr.y <= sample.bounds.y + 2.0)
            .any(|hr| {
                sample.bounds.y >= hr.y - 2.0
                    && sample.bounds.y <= hr.y + hr.height + 2.0
                    && sample.clip_bounds.x >= hr.x - 1.5
                    && sample.clip_bounds.x + sample.clip_bounds.width <= hr.x + hr.width + 1.5
            });
        let is_inside_input = self.input_or_editor_rects.iter().any(|ir| {
            let (ow, oh) = super::geom::rect_overlap_wh(sample.bounds, *ir);
            ow > 0.5 && oh > 0.5
        });
        if !is_inside_input
            && sample.color.a >= 0.85
            && sample.bounds.y >= 0.0
            && sample.bounds.y + sample.bounds.height <= self.viewport.height + 2.0
        {
            let center = iced::Point::new(
                sample.bounds.x + sample.bounds.width * 0.5,
                sample.bounds.y + sample.bounds.height * 0.5,
            );
            let bg = self
                .drawn_quads
                .iter()
                .rev()
                .find(|q| {
                    q.layer_idx <= sample.layer_idx
                        && super::geom::point_inside_rect(center, q.bounds, 0.5)
                })
                .map_or(self.default_bg, |q| q.color);
            let ratio = super::geom::contrast_ratio(sample.color, bg);
            if ratio < 2.2 {
                let snippet: String = trimmed.chars().take(48).collect();
                self.push_violation(
                    super::model::ViolationKind::LowContrastText,
                    format!(
                        "unreadable low-contrast text (ratio {ratio:.2}:1, fg={:?}, bg={:?}): '{snippet}'",
                        sample.color.into_rgba8(),
                        bg.into_rgba8()
                    ),
                );
            }
        }
        self.check_text_geometry(sample, trimmed, is_inside_hscroll, is_inside_input);
    }

    fn check_text_geometry(
        &mut self,
        sample: &super::model::DrawnTextSample,
        trimmed: &str,
        is_inside_hscroll: bool,
        is_inside_input: bool,
    ) {
        if trimmed.chars().count() >= 3
            && sample.min_bounds.width > super::RULE_THICKNESS_CUTOFF_PX
            && sample.min_bounds.width < super::SQUISH_MAX_WIDTH_PX
            && sample.min_bounds.height > super::SQUISH_MIN_HEIGHT_PX
        {
            let snippet: String = trimmed.chars().take(48).collect();
            self.push_violation(
                super::model::ViolationKind::VerticalTextSquish,
                format!(
                    "text paragraph squished vertically ({:.1}x{:.1}): '{snippet}'",
                    sample.min_bounds.width, sample.min_bounds.height
                ),
            );
        }
        if !is_inside_hscroll
            && !is_inside_input
            && !trimmed.contains('\n')
            && sample.clip_bounds.width > 12.0
            && sample.clip_bounds.width < self.viewport.width - 20.0
            && sample.bounds.y + sample.bounds.height <= self.viewport.height + 2.0
            && sample.min_bounds.width > sample.clip_bounds.width + super::TEXT_CLIP_TOLERANCE_PX
        {
            let snippet: String = trimmed.chars().take(48).collect();
            self.push_violation(
                super::model::ViolationKind::TextClippedByContainer,
                format!(
                    "text clipped horizontally by container ({:.1}px > clip {:.1}px): '{snippet}'",
                    sample.min_bounds.width, sample.clip_bounds.width
                ),
            );
        }
        if !is_inside_hscroll
            && !is_inside_input
            && sample.bounds.x + sample.min_bounds.width
                > self.viewport.width + super::TEXT_EDGE_TOLERANCE_PX
        {
            let snippet: String = trimmed.chars().take(48).collect();
            self.push_violation(
                super::model::ViolationKind::HorizontalOverflow,
                format!(
                    "text paints past viewport right ({:.1} > {:.1}): '{snippet}'",
                    sample.bounds.x + sample.min_bounds.width,
                    self.viewport.width
                ),
            );
        }
    }
}

pub(crate) fn inspect_app_view(
    app: &crate::shell::CockpitApp,
    viewport: iced::Size,
    tags: &super::model::WidgetTags,
    context_label: &str,
) -> Vec<super::model::Violation> {
    let mut renderer = super::ink::new_test_renderer();
    let theme = app.theme();
    let element = app.view();
    let mut tree = iced::advanced::widget::Tree::new(&element);
    let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, viewport);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = iced::advanced::layout::Layout::new(&node);
    let mut scanner = super::model::ScrollableScanner::new();
    element
        .as_widget()
        .operate(&mut tree, layout, &renderer, &mut scanner);
    let viewport_rect = iced::Rectangle::with_size(viewport);
    let style = iced::advanced::renderer::Style {
        text_color: iced::Color::BLACK,
    };
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &style,
        layout,
        iced::mouse::Cursor::Unavailable,
        &viewport_rect,
    );
    let drawn_quads = super::ink::extract_drawn_quads(&mut renderer);
    let mut drawn_texts = super::ink::extract_drawn_texts(&mut renderer);
    sort_by_y(&mut scanner.scrollables, |s| s.bounds.y);
    sort_by_y(&mut drawn_texts, |t| t.bounds.y);
    run_walk_checks(
        app.dark_mode,
        viewport,
        tags,
        context_label,
        (&scanner, &drawn_texts, &drawn_quads, layout, &tree),
    )
}

fn sort_by_y<T>(items: &mut [T], key: fn(&T) -> f32) {
    items.sort_by(|a, b| {
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

fn run_walk_checks(
    is_dark_mode: bool,
    viewport: iced::Size,
    tags: &super::model::WidgetTags,
    context_label: &str,
    inputs: (
        &super::model::ScrollableScanner,
        &[super::model::DrawnTextSample],
        &[super::model::DrawnQuadSample],
        iced::advanced::layout::Layout<'_>,
        &iced::advanced::widget::Tree,
    ),
) -> Vec<super::model::Violation> {
    let (scanner, drawn_texts, drawn_quads, layout, tree) = inputs;
    let default_bg = crate::theme::KilnPalette::for_mode(is_dark_mode).background;
    let mut ctx = super::traverse::WalkCtx {
        tags,
        viewport,
        context_label,
        scrollables: &scanner.scrollables,
        drawn_texts,
        drawn_quads,
        default_bg,
        interactives: Vec::new(),
        violations: Vec::new(),
        next_scroll_scope: 0,
        hscroll_rects: Vec::new(),
        input_or_editor_rects: Vec::new(),
    };
    for (id_label, count) in &scanner.id_counts {
        if *count > 1 {
            ctx.push_violation(
                super::model::ViolationKind::DuplicateScrollableId,
                format!("duplicate scrollable::Id {id_label} used {count} times in the same view"),
            );
        }
    }
    ctx.walk_root(layout, Some(tree));
    ctx.finalize_global_checks();
    if ctx.interactives.is_empty() {
        ctx.push_violation(
            super::model::ViolationKind::BehavioralInvariant,
            "tree alignment lost: zero interactive widgets detected in view".to_owned(),
        );
    }
    ctx.violations
}
