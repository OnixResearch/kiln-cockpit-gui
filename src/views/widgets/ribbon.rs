//! Multi-row wrapping horizontal layout widget for pills, chips, badges, and compact actions.

/// Lays out children left-to-right at their intrinsic widths and wraps onto subsequent lines when
/// the next item would exceed the available width, vertically centering items on each line.
/// Eliminates horizontal scrollbar clipping, mouse-wheel hijacking, and colliding scrollable IDs.
pub struct FlowRow<'a, M> {
    children: Vec<iced::Element<'a, M>>,
    spacing: f32,
    line_spacing: f32,
    width: iced::Length,
    justify_between: bool,
}

impl<'a, M> FlowRow<'a, M> {
    pub fn new(children: Vec<iced::Element<'a, M>>) -> Self {
        Self {
            children,
            spacing: 6.0,
            line_spacing: 6.0,
            width: iced::Length::Fill,
            justify_between: false,
        }
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.0);
        self
    }

    pub fn line_spacing(mut self, line_spacing: f32) -> Self {
        self.line_spacing = line_spacing.max(0.0);
        self
    }

    pub fn justify_between(mut self, enabled: bool) -> Self {
        self.justify_between = enabled;
        self
    }
}

pub fn wrap_row<'a, M: 'a>(items: Vec<iced::Element<'a, M>>) -> FlowRow<'a, M> {
    FlowRow::new(items)
}

struct LineAcc {
    placed: Vec<iced::advanced::layout::Node>,
    current: Vec<(f32, iced::advanced::layout::Node)>,
    cursor_x: f32,
    cursor_y: f32,
    line_height: f32,
    max_line_width: f32,
    has_any_line: bool,
}

impl LineAcc {
    fn new(capacity: usize) -> Self {
        Self {
            placed: Vec::with_capacity(capacity),
            current: Vec::with_capacity(capacity),
            cursor_x: 0.0,
            cursor_y: 0.0,
            line_height: 0.0,
            max_line_width: 0.0,
            has_any_line: false,
        }
    }

    fn flush(&mut self, max_width: f32, is_justify_between: bool) {
        let line_len = self.current.len();
        let last_end = self
            .current
            .last()
            .map_or(0.0, |(x, node)| *x + node.size().width);
        let extra_gap = if is_justify_between && line_len > 1 && max_width.is_finite() {
            ((max_width - last_end) / (line_len - 1) as f32).max(0.0)
        } else {
            0.0
        };
        for (idx, (x, node)) in self.current.drain(..).enumerate() {
            let offset_y = ((self.line_height - node.size().height) * 0.5).max(0.0);
            let final_x = x + extra_gap * idx as f32;
            self.placed
                .push(node.move_to(iced::Point::new(final_x, self.cursor_y + offset_y)));
        }
    }
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for FlowRow<'_, M> {
    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        self.children
            .iter()
            .map(iced::advanced::widget::Tree::new)
            .collect()
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> iced::Size<iced::Length> {
        iced::Size {
            width: self.width,
            height: iced::Length::Shrink,
        }
    }

    fn layout(
        &self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let max_width = limits.max().width;
        let child_limits = iced::advanced::layout::Limits::new(
            iced::Size::ZERO,
            iced::Size::new(max_width, limits.max().height),
        );
        let mut acc = LineAcc::new(self.children.len());
        for (child, child_tree) in self.children.iter().zip(&mut tree.children) {
            let node = child
                .as_widget()
                .layout(child_tree, renderer, &child_limits);
            let child_size = node.size();
            let needs_wrap = !acc.current.is_empty()
                && max_width.is_finite()
                && acc.cursor_x + self.spacing + child_size.width > max_width + 0.5;
            if needs_wrap {
                acc.flush(max_width, self.justify_between);
                acc.cursor_y += acc.line_height + self.line_spacing;
                acc.cursor_x = 0.0;
                acc.line_height = 0.0;
            }
            let x = if acc.current.is_empty() {
                0.0
            } else {
                acc.cursor_x + self.spacing
            };
            acc.cursor_x = x + child_size.width;
            acc.line_height = acc.line_height.max(child_size.height);
            acc.max_line_width = acc.max_line_width.max(acc.cursor_x);
            acc.has_any_line = true;
            acc.current.push((x, node));
        }
        if !acc.current.is_empty() {
            acc.flush(max_width, self.justify_between);
        }
        let total_height = if acc.has_any_line {
            acc.cursor_y + acc.line_height
        } else {
            0.0
        };
        let resolved = limits.resolve(
            self.width,
            iced::Length::Shrink,
            iced::Size::new(acc.max_line_width, total_height),
        );
        iced::advanced::layout::Node::with_children(resolved, acc.placed)
    }

    fn operate(
        &self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::layout::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        operation.container(None, layout.bounds(), &mut |operation| {
            for ((child, state), child_layout) in self
                .children
                .iter()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                child
                    .as_widget()
                    .operate(state, child_layout, renderer, operation);
            }
        });
    }

    fn on_event(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: iced::event::Event,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        viewport: &iced::Rectangle,
    ) -> iced::event::Status {
        let mut status = iced::event::Status::Ignored;
        for ((child, state), child_layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            if child.as_widget_mut().on_event(
                state,
                event.clone(),
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            ) == iced::event::Status::Captured
            {
                status = iced::event::Status::Captured;
            }
        }
        status
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, state), child_layout)| {
                child
                    .as_widget()
                    .mouse_interaction(state, child_layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or(iced::mouse::Interaction::None)
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        for ((child, state), child_layout) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
        {
            child.as_widget().draw(
                state,
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                viewport,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::layout::Layout<'_>,
        renderer: &iced::Renderer,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        iced::advanced::overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            translation,
        )
    }
}

impl<'a, M: 'a> From<FlowRow<'a, M>> for iced::Element<'a, M> {
    fn from(flow: FlowRow<'a, M>) -> Self {
        iced::Element::new(flow)
    }
}
