//! Iterative widget-tree and layout traversal for geometric invariant checks.

pub(crate) struct WalkCtx<'a> {
    pub(crate) tags: &'a super::model::WidgetTags,
    pub(crate) viewport: iced::Size,
    pub(crate) context_label: &'a str,
    pub(crate) scrollables: &'a [super::model::ScrolledRegion],
    pub(crate) drawn_texts: &'a [super::model::DrawnTextSample],
    pub(crate) drawn_quads: &'a [super::model::DrawnQuadSample],
    pub(crate) default_bg: iced::Color,
    pub(crate) interactives: Vec<super::model::InteractiveBox>,
    pub(crate) violations: Vec<super::model::Violation>,
    pub(crate) next_scroll_scope: usize,
    pub(crate) hscroll_rects: Vec<iced::Rectangle>,
    pub(crate) input_or_editor_rects: Vec<iced::Rectangle>,
}

struct WalkFrame<'a, 'b> {
    layout: iced::advanced::layout::Layout<'a>,
    tree: Option<&'b iced::advanced::widget::Tree>,
    is_in_hscroll: bool,
    is_in_input_or_editor: bool,
    active_left: f32,
    active_right: f32,
    scroll_scope: usize,
    depth: usize,
}

impl<'a> WalkCtx<'a> {
    pub(crate) fn is_hscroll_node(
        &self,
        bounds: iced::Rectangle,
        child_layouts: &[iced::advanced::layout::Layout<'_>],
    ) -> bool {
        let Some(first_child) = child_layouts.first() else {
            return false;
        };
        if child_layouts.len() != 1 {
            return false;
        }
        let start = self
            .scrollables
            .partition_point(|s| s.bounds.y < bounds.y - 1.0);
        for s in self.scrollables.get(start..).unwrap_or(&[]) {
            if s.bounds.y > bounds.y + 1.0 {
                break;
            }
            if s.is_horizontal
                && super::geom::rect_approx_eq(s.bounds, bounds)
                && super::geom::rect_approx_eq(s.content_bounds, first_child.bounds())
            {
                return true;
            }
        }
        false
    }

    pub(crate) fn is_any_scrollable_node(
        &self,
        bounds: iced::Rectangle,
        child_layouts: &[iced::advanced::layout::Layout<'_>],
    ) -> bool {
        let Some(first_child) = child_layouts.first() else {
            return false;
        };
        if child_layouts.len() != 1 {
            return false;
        }
        let start = self
            .scrollables
            .partition_point(|s| s.bounds.y < bounds.y - 1.0);
        for s in self.scrollables.get(start..).unwrap_or(&[]) {
            if s.bounds.y > bounds.y + 1.0 {
                break;
            }
            if super::geom::rect_approx_eq(s.bounds, bounds)
                && super::geom::rect_approx_eq(s.content_bounds, first_child.bounds())
            {
                return true;
            }
        }
        false
    }

    pub(crate) fn walk_root(
        &mut self,
        root_layout: iced::advanced::layout::Layout<'_>,
        root_tree: Option<&iced::advanced::widget::Tree>,
    ) {
        let mut stack = Vec::with_capacity(128);
        stack.push(WalkFrame {
            layout: root_layout,
            tree: root_tree,
            is_in_hscroll: false,
            is_in_input_or_editor: false,
            active_left: 0.0,
            active_right: self.viewport.width,
            scroll_scope: 0,
            depth: 0,
        });
        let mut visited = 0usize;
        while let Some(frame) = stack.pop() {
            visited += 1;
            if visited > super::MAX_WIDGET_WALK_NODES || frame.depth > super::MAX_WIDGET_WALK_DEPTH
            {
                continue;
            }
            self.visit_frame(frame, &mut stack);
        }
    }

    fn visit_frame<'l, 't>(
        &mut self,
        frame: WalkFrame<'l, 't>,
        stack: &mut Vec<WalkFrame<'l, 't>>,
    ) {
        let bounds = frame.layout.bounds();
        if !super::geom::rect_is_valid(bounds) {
            self.push_violation(
                super::model::ViolationKind::InvalidBounds,
                format!("invalid node bounds at depth {}: {bounds:?}", frame.depth),
            );
            return;
        }
        let child_layouts: Vec<iced::advanced::layout::Layout<'l>> =
            frame.layout.children().collect();
        let is_child_scrollable = child_layouts.first().is_some_and(|c| {
            let grand: Vec<iced::advanced::layout::Layout<'_>> = c.children().collect();
            self.is_any_scrollable_node(c.bounds(), &grand)
        });
        let is_scrollable =
            !is_child_scrollable && self.is_any_scrollable_node(bounds, &child_layouts);
        let is_hscroll = is_scrollable && self.is_hscroll_node(bounds, &child_layouts);
        let is_transparent_container = self.is_transparent_container(
            frame.layout,
            frame.tree,
            &child_layouts,
            (is_scrollable, is_child_scrollable),
        );
        let effective_tree = if is_transparent_container {
            None
        } else {
            frame.tree
        };
        let is_button = effective_tree.is_some_and(|t| t.tag == self.tags.button);
        let is_text = effective_tree.is_some_and(|t| t.tag == self.tags.text);
        let is_text_input = effective_tree.is_some_and(|t| t.tag == self.tags.text_input);
        let is_text_editor = effective_tree.is_some_and(|t| t.tag == self.tags.text_editor);
        if is_hscroll && self.hscroll_rects.len() < super::MAX_WIDGET_WALK_NODES {
            self.hscroll_rects.push(bounds);
        }
        if (is_text_input || is_text_editor)
            && self.input_or_editor_rects.len() < super::MAX_WIDGET_WALK_NODES
        {
            self.input_or_editor_rects.push(bounds);
        }
        if !frame.is_in_hscroll && !frame.is_in_input_or_editor {
            self.check_horizontal_overflow(bounds, frame.active_left, frame.active_right);
        }
        if is_button {
            self.check_button_node(bounds, frame.is_in_hscroll, frame.scroll_scope);
        }
        self.check_input_and_squish(
            bounds,
            (is_text, is_text_input, is_text_editor),
            child_layouts.is_empty(),
            frame.scroll_scope,
        );
        let viewport_rect = iced::Rectangle::with_size(self.viewport);
        // Root `iced::widget::stack![shell, overlay]` intentionally stacks
        // fullscreen Z-layers (`Command Palette`, `Keymap Help`). Skip flat
        // sibling-overlap between Z-layers while isolating each layer's
        // interactive collision scope so overlaps *within* the modal or base
        // shell are still strictly enforced.
        let is_root_overlay_stack = frame.depth == 0
            && child_layouts.len() > 1
            && child_layouts
                .iter()
                .all(|c| super::geom::rect_approx_eq(c.bounds(), viewport_rect));
        if child_layouts.len() > 1
            && !is_text_input
            && !is_text_editor
            && !is_root_overlay_stack
        {
            self.check_sibling_overlaps(&child_layouts);
        }
        self.push_child_frames(
            &frame,
            child_layouts,
            (
                is_scrollable,
                is_hscroll,
                is_transparent_container,
                is_root_overlay_stack,
            ),
            (is_text_input, is_text_editor),
            stack,
        );
    }

    fn is_transparent_container(
        &self,
        layout: iced::advanced::layout::Layout<'_>,
        tree: Option<&iced::advanced::widget::Tree>,
        child_layouts: &[iced::advanced::layout::Layout<'_>],
        scroll_flags: (bool, bool),
    ) -> bool {
        let (is_scrollable, is_child_scrollable) = scroll_flags;
        let Some(t) = tree else {
            return false;
        };
        child_layouts.len() == 1
            && !is_scrollable
            && t.tag != self.tags.button
            && t.tag != self.tags.text_input
            && t.tag != self.tags.text_editor
            && t.tag != self.tags.text
            && (is_child_scrollable
                || t.children.len() != 1
                || super::geom::layout_max_depth(layout) > super::geom::tree_max_depth(t))
    }

    fn push_child_frames<'l, 't>(
        &mut self,
        frame: &WalkFrame<'l, 't>,
        child_layouts: Vec<iced::advanced::layout::Layout<'l>>,
        container_flags: (bool, bool, bool, bool),
        input_flags: (bool, bool),
        stack: &mut Vec<WalkFrame<'l, 't>>,
    ) {
        let (is_scrollable, is_hscroll, is_transparent_container, is_root_overlay_stack) =
            container_flags;
        let (is_text_input, is_text_editor) = input_flags;
        let bounds = frame.layout.bounds();
        let is_next_in_hscroll = frame.is_in_hscroll || is_hscroll;
        let is_next_in_input = frame.is_in_input_or_editor || is_text_input || is_text_editor;
        let next_scope = if is_scrollable {
            self.next_scroll_scope += 1;
            self.next_scroll_scope
        } else {
            frame.scroll_scope
        };
        let next_left = if is_next_in_hscroll {
            f32::NEG_INFINITY
        } else {
            frame.active_left.max(bounds.x)
        };
        let next_right = if is_next_in_hscroll {
            f32::INFINITY
        } else {
            frame.active_right.min(bounds.x + bounds.width)
        };
        let child_count = child_layouts.len();
        for (idx, child_layout) in child_layouts.into_iter().enumerate().rev() {
            let child_scope = if is_root_overlay_stack {
                self.next_scroll_scope += 1;
                self.next_scroll_scope
            } else {
                next_scope
            };
            let child_tree = if is_transparent_container {
                frame.tree
            } else {
                frame.tree.and_then(|t| {
                    if t.children.len() == child_count {
                        t.children.get(idx)
                    } else {
                        None
                    }
                })
            };
            if stack.len() < super::MAX_WIDGET_WALK_NODES {
                stack.push(WalkFrame {
                    layout: child_layout,
                    tree: child_tree,
                    is_in_hscroll: is_next_in_hscroll,
                    is_in_input_or_editor: is_next_in_input,
                    active_left: next_left,
                    active_right: next_right,
                    scroll_scope: child_scope,
                    depth: frame.depth + 1,
                });
            }
        }
    }

    pub(crate) fn push_violation(&mut self, kind: super::model::ViolationKind, detail: String) {
        if self.violations.len() < super::MAX_WIDGET_WALK_NODES {
            self.violations.push(super::model::Violation {
                kind,
                context: self.context_label.to_owned(),
                detail,
            });
        }
    }
}
