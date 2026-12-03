//! Width-breakpoint switch: lays out and draws exactly one of three pre-built variants
//! (narrow, medium, wide) chosen from the width available at layout time. Unlike
//! `iced::widget::responsive` it needs no `lazy` feature and works inside vertical
//! scrollables because its height is the chosen variant's own height.

/// Variant index chosen by the last layout pass.
#[derive(Clone, Copy, Debug, Default)]
struct Picked(usize);

pub struct WidthSwitch<'a, M> {
    variants: [iced::Element<'a, M>; 3],
    breakpoints: (f32, f32),
}

/// Show `narrow` below `breakpoints.0`, `medium` below `breakpoints.1`, else `wide`.
pub fn width_switch<'a, M>(
    variants: [iced::Element<'a, M>; 3],
    breakpoints: (f32, f32),
) -> WidthSwitch<'a, M> {
    WidthSwitch {
        variants,
        breakpoints,
    }
}

fn picked(tree: &iced::advanced::widget::Tree) -> usize {
    tree.state.downcast_ref::<Picked>().0
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for WidthSwitch<'_, M> {
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<Picked>()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(Picked::default())
    }

    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        self.variants
            .iter()
            .map(iced::advanced::widget::Tree::new)
            .collect()
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(&self.variants);
    }

    fn size(&self) -> iced::Size<iced::Length> {
        iced::Size {
            width: iced::Length::Fill,
            height: iced::Length::Shrink,
        }
    }

    fn layout(
        &self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let width = limits.max().width;
        let index = if width >= self.breakpoints.1 {
            2
        } else if width >= self.breakpoints.0 {
            1
        } else {
            0
        };
        *tree.state.downcast_mut::<Picked>() = Picked(index);
        let (Some(variant), Some(child_tree)) =
            (self.variants.get(index), tree.children.get_mut(index))
        else {
            return iced::advanced::layout::Node::new(iced::Size::ZERO);
        };
        let node = variant.as_widget().layout(child_tree, renderer, limits);
        iced::advanced::layout::Node::with_children(node.size(), vec![node])
    }

    fn operate(
        &self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::layout::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        let index = picked(tree);
        if let (Some(variant), Some(child_tree), Some(child_layout)) = (
            self.variants.get(index),
            tree.children.get_mut(index),
            layout.children().next(),
        ) {
            variant
                .as_widget()
                .operate(child_tree, child_layout, renderer, operation);
        }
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
        let index = picked(tree);
        match (
            self.variants.get_mut(index),
            tree.children.get_mut(index),
            layout.children().next(),
        ) {
            (Some(variant), Some(child_tree), Some(child_layout)) => {
                variant.as_widget_mut().on_event(
                    child_tree,
                    event,
                    child_layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                )
            }
            _ => iced::event::Status::Ignored,
        }
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        let index = picked(tree);
        match (
            self.variants.get(index),
            tree.children.get(index),
            layout.children().next(),
        ) {
            (Some(variant), Some(child_tree), Some(child_layout)) => variant
                .as_widget()
                .mouse_interaction(child_tree, child_layout, cursor, viewport, renderer),
            _ => iced::mouse::Interaction::None,
        }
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
        let index = picked(tree);
        if let (Some(variant), Some(child_tree), Some(child_layout)) = (
            self.variants.get(index),
            tree.children.get(index),
            layout.children().next(),
        ) {
            variant.as_widget().draw(
                child_tree,
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                viewport,
            );
        }
    }
}

impl<'a, M: 'a> From<WidthSwitch<'a, M>> for iced::Element<'a, M> {
    fn from(switch: WidthSwitch<'a, M>) -> Self {
        iced::Element::new(switch)
    }
}
