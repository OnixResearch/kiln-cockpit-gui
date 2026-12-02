//! Responsive two-pane layout widget that splits side-by-side or stacks vertically.

/// Secondary pane width strategy in horizontal side-by-side mode of [`AdaptiveSplit`].
#[derive(Clone, Copy, Debug)]
pub enum AdaptiveSplitRatio {
    Portions(u16, u16),
    FixedSecondary(f32),
}

/// Pure responsive 2-pane layout widget: places `primary` and `secondary` side-by-side when
/// available width >= `min_row_width`, and stacks `primary` above `secondary` at full width
/// on narrow viewports (e.g. `800x600`).
pub struct AdaptiveSplit<'a, M> {
    pub(super) children: [iced::Element<'a, M>; 2],
    pub(super) min_row_width: f32,
    spacing: f32,
    ratio: AdaptiveSplitRatio,
    row_height: Option<f32>,
    stacked_primary_height: Option<f32>,
    stacked_secondary_height: Option<f32>,
}

impl<'a, M> AdaptiveSplit<'a, M> {
    pub fn new(
        primary: impl Into<iced::Element<'a, M>>,
        secondary: impl Into<iced::Element<'a, M>>,
    ) -> Self {
        Self {
            children: [primary.into(), secondary.into()],
            min_row_width: 660.0,
            spacing: 12.0,
            ratio: AdaptiveSplitRatio::Portions(1, 1),
            row_height: None,
            stacked_primary_height: None,
            stacked_secondary_height: None,
        }
    }

    pub fn min_row_width(mut self, width: f32) -> Self {
        self.min_row_width = width.max(120.0);
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.0);
        self
    }

    pub fn ratio(mut self, ratio: AdaptiveSplitRatio) -> Self {
        self.ratio = ratio;
        self
    }

    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = Some(height.max(120.0));
        self
    }

    pub fn stacked_heights(mut self, primary: f32, secondary: Option<f32>) -> Self {
        self.stacked_primary_height = Some(primary.max(120.0));
        self.stacked_secondary_height = secondary.map(|h| h.max(120.0));
        self
    }

    pub(super) fn layout_side_by_side(
        &self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let max_w = limits.max().width;
        let max_h = limits.max().height;
        let mut iter = self.children.iter().zip(&mut tree.children);
        let (Some((first_child, first_tree)), Some((second_child, second_tree))) =
            (iter.next(), iter.next())
        else {
            return iced::advanced::layout::Node::new(iced::Size::ZERO);
        };
        let avail_w = (max_w - self.spacing).max(0.0);
        let (w1, w2) = match self.ratio {
            AdaptiveSplitRatio::Portions(p1, p2) => {
                let total = f32::from(p1.max(1)) + f32::from(p2.max(1));
                let first_w = avail_w * (f32::from(p1.max(1)) / total);
                (first_w, (avail_w - first_w).max(0.0))
            }
            AdaptiveSplitRatio::FixedSecondary(sec_w) => {
                let clamped_sec = sec_w.min(avail_w * 0.55).max(160.0);
                ((avail_w - clamped_sec).max(120.0), clamped_sec)
            }
        };
        let lim1 = match self.row_height {
            Some(rh) => {
                let h = rh.min(max_h);
                iced::advanced::layout::Limits::new(iced::Size::new(w1, h), iced::Size::new(w1, h))
            }
            None => iced::advanced::layout::Limits::new(
                iced::Size::new(w1, 0.0),
                iced::Size::new(w1, max_h),
            ),
        };
        let lim2 = iced::advanced::layout::Limits::new(
            iced::Size::new(w2, 0.0),
            iced::Size::new(w2, max_h),
        );
        let n1 = first_child.as_widget().layout(first_tree, renderer, &lim1);
        let n2 = second_child
            .as_widget()
            .layout(second_tree, renderer, &lim2);
        let total_h = n1.size().height.max(n2.size().height);
        let placed2 = n2.move_to(iced::Point::new(w1 + self.spacing, 0.0));
        let resolved = limits.resolve(
            iced::Length::Fill,
            iced::Length::Shrink,
            iced::Size::new(max_w, total_h),
        );
        iced::advanced::layout::Node::with_children(resolved, vec![n1, placed2])
    }

    pub(super) fn layout_stacked(
        &self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let max_w = limits.max().width;
        let max_h = limits.max().height;
        let mut iter = self.children.iter().zip(&mut tree.children);
        let (Some((first_child, first_tree)), Some((second_child, second_tree))) =
            (iter.next(), iter.next())
        else {
            return iced::advanced::layout::Node::new(iced::Size::ZERO);
        };
        let lim1 = match self.stacked_primary_height {
            Some(h) => iced::advanced::layout::Limits::new(
                iced::Size::new(max_w, h.min(max_h)),
                iced::Size::new(max_w, h.min(max_h)),
            ),
            None => iced::advanced::layout::Limits::new(
                iced::Size::new(max_w, 0.0),
                iced::Size::new(max_w, max_h),
            ),
        };
        let n1 = first_child.as_widget().layout(first_tree, renderer, &lim1);
        let y2 = n1.size().height + self.spacing;
        let rem_h = if max_h.is_finite() {
            (max_h - y2).max(0.0)
        } else {
            f32::INFINITY
        };
        let lim2 = match self.stacked_secondary_height {
            Some(h) => iced::advanced::layout::Limits::new(
                iced::Size::new(max_w, h.min(rem_h)),
                iced::Size::new(max_w, h.min(rem_h)),
            ),
            None => iced::advanced::layout::Limits::new(
                iced::Size::new(max_w, 0.0),
                iced::Size::new(max_w, rem_h),
            ),
        };
        let n2 = second_child
            .as_widget()
            .layout(second_tree, renderer, &lim2);
        let total_h = y2 + n2.size().height;
        let placed2 = n2.move_to(iced::Point::new(0.0, y2));
        let resolved = limits.resolve(
            iced::Length::Fill,
            iced::Length::Shrink,
            iced::Size::new(max_w, total_h),
        );
        iced::advanced::layout::Node::with_children(resolved, vec![n1, placed2])
    }
}

pub fn adaptive_split<'a, M: 'a>(
    primary: impl Into<iced::Element<'a, M>>,
    secondary: impl Into<iced::Element<'a, M>>,
) -> AdaptiveSplit<'a, M> {
    AdaptiveSplit::new(primary, secondary)
}
