//! Per-node geometric and sibling-overlap checks during widget-tree walk.

impl<'a> super::traverse::WalkCtx<'a> {
    pub(crate) fn check_horizontal_overflow(
        &mut self,
        bounds: iced::Rectangle,
        active_left: f32,
        active_right: f32,
    ) {
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let right = bounds.x + bounds.width;
        if right > self.viewport.width + super::EDGE_TOLERANCE_PX {
            let label = super::geom::nearest_text_for_rect(bounds, self.drawn_texts);
            self.push_violation(
                super::model::ViolationKind::HorizontalOverflow,
                format!(
                    "widget overflows viewport right ({right:.1} > {:.1}) bounds={bounds:?} {label}",
                    self.viewport.width
                ),
            );
        } else if right > active_right + super::EDGE_TOLERANCE_PX {
            let label = super::geom::nearest_text_for_rect(bounds, self.drawn_texts);
            self.push_violation(
                super::model::ViolationKind::HorizontalOverflow,
                format!(
                    "widget overflows parent right ({right:.1} > {active_right:.1}) bounds={bounds:?} {label}"
                ),
            );
        }
        if bounds.x < active_left - super::EDGE_TOLERANCE_PX {
            let label = super::geom::nearest_text_for_rect(bounds, self.drawn_texts);
            self.push_violation(
                super::model::ViolationKind::HorizontalOverflow,
                format!(
                    "widget overflows parent left ({:.1} < {active_left:.1}) bounds={bounds:?} {label}",
                    bounds.x
                ),
            );
        }
    }

    pub(crate) fn check_button_node(
        &mut self,
        bounds: iced::Rectangle,
        is_in_hscroll: bool,
        scroll_scope: usize,
    ) {
        if bounds.width < super::MIN_BUTTON_WIDTH_PX || bounds.height < super::MIN_BUTTON_HEIGHT_PX
        {
            let label = super::geom::nearest_text_for_rect(bounds, self.drawn_texts);
            self.push_violation(
                super::model::ViolationKind::CrushedInteractive,
                format!(
                    "button crushed to {:.1}x{:.1} {label}",
                    bounds.width, bounds.height
                ),
            );
        }
        if !is_in_hscroll && bounds.y < self.viewport.height + 64.0 {
            self.check_button_label_overflow(bounds);
        }
        if self.interactives.len() < super::MAX_WIDGET_WALK_NODES {
            self.interactives.push(super::model::InteractiveBox {
                kind: "button",
                bounds,
                scroll_scope,
            });
        }
    }

    fn check_button_label_overflow(&mut self, bounds: iced::Rectangle) {
        let text_start = self
            .drawn_texts
            .partition_point(|s| s.bounds.y + s.bounds.height < bounds.y - 2.0);
        for sample in self.drawn_texts.get(text_start..).unwrap_or(&[]) {
            if sample.bounds.y > bounds.y + bounds.height + 2.0 {
                break;
            }
            if sample.from_canvas || sample.content.trim().is_empty() {
                continue;
            }
            let (clip_ow, clip_oh) = super::geom::rect_overlap_wh(sample.clip_bounds, bounds);
            if clip_ow <= 1.0 || clip_oh <= 1.0 {
                continue;
            }
            let center = iced::Point::new(
                sample.bounds.x + sample.bounds.width.min(bounds.width) * 0.5,
                sample.bounds.y + sample.bounds.height * 0.5,
            );
            if super::geom::point_inside_rect(center, bounds, 1.0)
                && super::geom::point_inside_rect(center, sample.clip_bounds, 1.0)
                && !sample.content.contains('\n')
                && sample.min_bounds.width > bounds.width + 2.5
            {
                self.push_violation(
                    super::model::ViolationKind::HorizontalOverflow,
                    format!(
                        "button label '{}' text width {:.1} overflows button width {:.1} (bounds={bounds:?})",
                        sample.content.trim(),
                        sample.min_bounds.width,
                        bounds.width
                    ),
                );
            }
        }
    }

    pub(crate) fn check_input_and_squish(
        &mut self,
        bounds: iced::Rectangle,
        flags: (bool, bool, bool),
        is_leaf: bool,
        scroll_scope: usize,
    ) {
        let (is_text, is_text_input, is_text_editor) = flags;
        if is_text_input {
            if bounds.width < super::MIN_INPUT_WIDTH_PX
                || bounds.height < super::MIN_INPUT_HEIGHT_PX
            {
                let label = super::geom::nearest_text_for_rect(bounds, self.drawn_texts);
                self.push_violation(
                    super::model::ViolationKind::CrushedInteractive,
                    format!(
                        "text_input crushed to {:.1}x{:.1} {label}",
                        bounds.width, bounds.height
                    ),
                );
            }
            if self.interactives.len() < super::MAX_WIDGET_WALK_NODES {
                self.interactives.push(super::model::InteractiveBox {
                    kind: "text_input",
                    bounds,
                    scroll_scope,
                });
            }
        }
        if (is_text || (is_leaf && !is_text_input && !is_text_editor))
            && bounds.width > super::RULE_THICKNESS_CUTOFF_PX
            && bounds.width < super::SQUISH_MAX_WIDTH_PX
            && bounds.height > super::SQUISH_MIN_HEIGHT_PX
        {
            let label = super::geom::nearest_text_for_rect(bounds, self.drawn_texts);
            self.push_violation(
                super::model::ViolationKind::VerticalTextSquish,
                format!(
                    "narrow vertical tower {:.1}x{:.1} at ({:.1}, {:.1}) {label}",
                    bounds.width, bounds.height, bounds.x, bounds.y
                ),
            );
        }
    }

    pub(crate) fn check_sibling_overlaps(
        &mut self,
        child_layouts: &[iced::advanced::layout::Layout<'_>],
    ) {
        for (i, a) in child_layouts.iter().enumerate() {
            let ba = a.bounds();
            if ba.width <= 0.5 || ba.height <= 0.5 {
                continue;
            }
            for b in child_layouts.iter().skip(i + 1) {
                let bb = b.bounds();
                if bb.width <= 0.5 || bb.height <= 0.5 {
                    continue;
                }
                let (ow, oh) = super::geom::rect_overlap_wh(ba, bb);
                if ow > super::OVERLAP_TOLERANCE_PX && oh > super::OVERLAP_TOLERANCE_PX {
                    let la = super::geom::nearest_text_for_rect(ba, self.drawn_texts);
                    let lb = super::geom::nearest_text_for_rect(bb, self.drawn_texts);
                    self.push_violation(
                        super::model::ViolationKind::SiblingOverlap,
                        format!(
                            "siblings overlap by {ow:.1}x{oh:.1}px: {ba:?} ({la}) vs {bb:?} ({lb})"
                        ),
                    );
                }
            }
        }
    }

    pub(crate) fn check_scrollable_widths(&mut self) {
        for region in self.scrollables {
            if !region.is_horizontal
                && region.content_bounds.width > region.bounds.width + super::EDGE_TOLERANCE_PX
            {
                let label = super::geom::nearest_text_for_rect(region.bounds, self.drawn_texts);
                self.push_violation(
                    super::model::ViolationKind::HorizontalOverflow,
                    format!(
                        "vertical scrollable content_width {:.1} exceeds bounds_width {:.1} (bounds={:?}) {label}",
                        region.content_bounds.width, region.bounds.width, region.bounds
                    ),
                );
            }
        }
    }

    pub(crate) fn check_interactive_overlaps_and_caps(&mut self) {
        let mut sorted: Vec<super::model::InteractiveBox> = self.interactives.clone();
        sorted.sort_by(|a, b| {
            a.scroll_scope.cmp(&b.scroll_scope).then_with(|| {
                a.bounds
                    .y
                    .partial_cmp(&b.bounds.y)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        for (i, a) in sorted.iter().enumerate() {
            let a_bottom = a.bounds.y + a.bounds.height + super::OVERLAP_TOLERANCE_PX;
            for b in sorted.iter().skip(i + 1) {
                if a.scroll_scope != b.scroll_scope || b.bounds.y > a_bottom {
                    break;
                }
                let (ow, oh) = super::geom::rect_overlap_wh(a.bounds, b.bounds);
                if ow > super::OVERLAP_TOLERANCE_PX && oh > super::OVERLAP_TOLERANCE_PX {
                    let la = super::geom::nearest_text_for_rect(a.bounds, self.drawn_texts);
                    let lb = super::geom::nearest_text_for_rect(b.bounds, self.drawn_texts);
                    self.push_violation(
                        super::model::ViolationKind::SiblingOverlap,
                        format!(
                            "interactive overlap ({ow:.1}x{oh:.1}px): {} {:?} ({la}) vs {} {:?} ({lb})",
                            a.kind, a.bounds, b.kind, b.bounds
                        ),
                    );
                }
            }
        }
        self.check_widget_count_caps();
    }

    fn check_widget_count_caps(&mut self) {
        if self.interactives.len() > super::MAX_INTERACTIVES_PER_VIEW {
            self.push_violation(
                super::model::ViolationKind::UnboundedListWidgets,
                format!(
                    "unbounded interactive widgets in view: {} > max {}",
                    self.interactives.len(),
                    super::MAX_INTERACTIVES_PER_VIEW
                ),
            );
        }
        if self.scrollables.len() > super::MAX_SCROLLABLES_PER_VIEW {
            self.push_violation(
                super::model::ViolationKind::UnboundedListWidgets,
                format!(
                    "unbounded scrollables in view: {} > max {}",
                    self.scrollables.len(),
                    super::MAX_SCROLLABLES_PER_VIEW
                ),
            );
        }
    }
}
