//! Modular view layer for `kiln-cockpit-gui`.
//!
//! Each cockpit view lives in its own focused submodule (`machines`, `claims`,
//! `work`, `panes`, `cairn`, `editor`, `egglog`). This module hosts the shared NASA-1975
//! UI primitives, the runtime module-toggle drawer, and the active-view router.

pub mod cairn;
pub mod claims;
pub mod editor;
pub mod egglog;
pub mod machines;
pub mod merge_queue;
pub mod panes;
pub mod work;

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::advanced::layout::{self, Layout, Limits};
use iced::advanced::renderer::Renderer as CoreRenderer;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::event::{self, Event};
use iced::font::{Family, Style as FontStyle, Weight};
use iced::widget::canvas::{self, Event as CanvasEvent, Frame};
use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, progress_bar, row, text,
};
use iced::{
    Alignment, Color, Element, Font, Length, Point, Rectangle, Renderer, Size, Theme, mouse,
};

use crate::core::{COCKPIT_MODULES, CockpitTab};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::{CockpitApp, Message};

pub(crate) const RIO_VIEWPORT_HEIGHT: f32 = 460.0;

pub(crate) const FONT_MONO: Font = Font {
    family: Family::Name("Berkeley Mono"),
    ..Font::MONOSPACE
};
pub(crate) const FONT_MONO_BOLD: Font = Font {
    family: Family::Name("Berkeley Mono"),
    weight: Weight::Bold,
    ..Font::MONOSPACE
};
pub(crate) const FONT_MONO_ITALIC: Font = Font {
    family: Family::Name("Berkeley Mono"),
    style: FontStyle::Italic,
    ..Font::MONOSPACE
};
pub(crate) const FONT_MONO_BOLD_ITALIC: Font = Font {
    family: Family::Name("Berkeley Mono"),
    weight: Weight::Bold,
    style: FontStyle::Italic,
    ..Font::MONOSPACE
};
pub(crate) const FONT_SANS: Font = Font {
    family: Family::Name("Liberation Sans"),
    ..Font::DEFAULT
};
pub(crate) const FONT_SANS_BOLD: Font = Font {
    family: Family::Name("Liberation Sans"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};
pub(crate) const FONT_SANS_SEMI: Font = Font {
    family: Family::Name("Liberation Sans"),
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

/// Dispatch rendering of the active cockpit view to its dedicated submodule.
pub(crate) fn render_active_view(app: &CockpitApp, p: KilnPalette) -> Element<'_, Message> {
    match app.tab {
        CockpitTab::Machines => app.view_machines(p),
        CockpitTab::Claims => app.view_claims(p),
        CockpitTab::Work => app.view_work(p),
        CockpitTab::MergeQueue => app.view_merge_queue(p),
        CockpitTab::Panes => app.view_panes(p),
        CockpitTab::Cairn => app.view_cairn(p),
        CockpitTab::Editor => app.view_editor(p),
        CockpitTab::Egglog => app.view_egglog(p),
    }
}

/// Render the inline cockpit module configuration drawer opened by the header `MODULES` button.
pub(crate) fn render_modules_drawer(app: &CockpitApp, p: KilnPalette) -> Element<'_, Message> {
    let enabled_tabs = app.modules.enabled_tabs();
    let enabled_count = enabled_tabs.len();

    let header = container(
        wrap_row(vec![
            row![
                text("COCKPIT MODULES")
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::None),
                signal_badge(
                    p,
                    SignalTone::Info,
                    format!("{enabled_count}/{} ENABLED", COCKPIT_MODULES.len()),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            row![
                button(
                    text("RESET DEFAULTS")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([4, 10])
                .on_press(Message::ResetModulesDefault),
                button(
                    text("×")
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::ghost_button_style(p))
                .padding([3, 8])
                .on_press(Message::ToggleModulesDrawer),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        ])
        .spacing(8.0)
        .line_spacing(6.0)
        .justify_between(true),
    )
    .padding([8, 14])
    .width(Length::Fill)
    .style(theme::table_head_style(p));

    let mut chip_items: Vec<Element<'_, Message>> = Vec::with_capacity(COCKPIT_MODULES.len());

    for spec in COCKPIT_MODULES {
        let enabled = app.modules.is_enabled(spec.tab);
        let is_last_enabled = enabled && enabled_count <= 1;
        let hotkey_label = enabled_tabs
            .iter()
            .position(|candidate| *candidate == spec.tab)
            .map_or_else(|| "OFF".to_owned(), |idx| format!("0{}", idx + 1));

        let display_name = if spec.default_enabled {
            spec.label.to_owned()
        } else {
            format!("{} (opt)", spec.label)
        };
        let state_text = if is_last_enabled {
            "ON · MIN 1"
        } else if enabled {
            "ON"
        } else {
            "OFF"
        };

        let chip_fg = if enabled {
            p.primary_foreground
        } else {
            p.muted_foreground
        };
        let chip = button(
            row![
                text(hotkey_label)
                    .font(FONT_MONO)
                    .size(10)
                    .color(chip_fg)
                    .wrapping(text::Wrapping::None),
                text(display_name)
                    .font(if enabled { FONT_MONO_BOLD } else { FONT_MONO })
                    .size(11)
                    .color(chip_fg)
                    .wrapping(text::Wrapping::None),
                text(state_text)
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(chip_fg)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .style(theme::action_button_style(p, enabled))
        .padding([6, 10])
        .on_press_maybe((!is_last_enabled).then_some(Message::ToggleModule(spec.tab)));

        chip_items.push(chip.into());
    }
    let rows = wrap_row(chip_items).spacing(8.0).line_spacing(6.0);

    let hint = text(
        "Click a module to toggle visibility in the navigation rail and shortcuts. Saved to modules.json.",
    )
    .font(FONT_MONO)
    .size(10)
    .color(p.muted_foreground);

    container(column![
        header,
        horizontal_rule(1).style(theme::hairline_rule_style(p)),
        container(column![rows, hint].spacing(8)).padding([10, 14]),
    ])
    .width(Length::Fill)
    .style(theme::framed_panel_style(p))
    .into()
}

pub(crate) fn panel_header<'a, M: 'a>(
    p: KilnPalette,
    title: &'a str,
    subtitle: impl text::IntoFragment<'a>,
) -> Element<'a, M> {
    container(
        wrap_row(vec![
            text(title)
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .wrapping(text::Wrapping::WordOrGlyph)
                .into(),
            text(subtitle)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(12.0)
        .line_spacing(4.0)
        .justify_between(true),
    )
    .padding([8, 16])
    .width(Length::Fill)
    .style(theme::table_head_style(p))
    .into()
}

pub(crate) fn metric_cell<'a, M: 'a>(
    p: KilnPalette,
    label: &'a str,
    value: String,
    value_color: Color,
) -> Element<'a, M> {
    container(
        column![
            text(label)
                .font(FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::WordOrGlyph),
            text(value)
                .font(FONT_MONO_BOLD)
                .size(14)
                .color(value_color)
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(4),
    )
    .padding([7, 9])
    .width(Length::FillPortion(1))
    .into()
}

pub(crate) fn signal_badge<'a, M: 'a>(
    p: KilnPalette,
    tone: SignalTone,
    label: String,
) -> Element<'a, M> {
    let (fg, _bg) = p.signal(tone);
    container(
        text(label)
            .font(FONT_MONO_BOLD)
            .size(10)
            .color(fg)
            .wrapping(text::Wrapping::None),
    )
    .padding([3, 7])
    .style(theme::signal_badge_style(p, tone))
    .into()
}

/// Pure multi-row wrapping horizontal layout widget for pills, chips, badges, and compact actions.
///
/// Lays out children left-to-right at their intrinsic widths and wraps onto subsequent lines when
/// the next item would exceed the available width, vertically centering items on each line.
/// Eliminates horizontal scrollbar clipping, mouse-wheel hijacking, and colliding scrollable IDs.
pub(crate) struct FlowRow<'a, M> {
    children: Vec<Element<'a, M>>,
    spacing: f32,
    line_spacing: f32,
    width: Length,
    justify_between: bool,
}

impl<'a, M> FlowRow<'a, M> {
    pub(crate) fn new(children: Vec<Element<'a, M>>) -> Self {
        Self {
            children,
            spacing: 6.0,
            line_spacing: 6.0,
            width: Length::Fill,
            justify_between: false,
        }
    }

    pub(crate) fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.0);
        self
    }

    pub(crate) fn line_spacing(mut self, line_spacing: f32) -> Self {
        self.line_spacing = line_spacing.max(0.0);
        self
    }

    pub(crate) fn justify_between(mut self, enabled: bool) -> Self {
        self.justify_between = enabled;
        self
    }
}

pub(crate) fn wrap_row<'a, M: 'a>(items: Vec<Element<'a, M>>) -> FlowRow<'a, M> {
    FlowRow::new(items)
}

impl<M> Widget<M, Theme, Renderer> for FlowRow<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: Length::Shrink,
        }
    }

    fn layout(&self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> layout::Node {
        let max_width = limits.max().width;
        let child_limits = Limits::new(Size::ZERO, Size::new(max_width, limits.max().height));

        let mut placed: Vec<layout::Node> = Vec::with_capacity(self.children.len());
        let mut current_line: Vec<(f32, layout::Node)> = Vec::new();
        let mut cursor_x = 0.0_f32;
        let mut cursor_y = 0.0_f32;
        let mut line_height = 0.0_f32;
        let mut max_line_width = 0.0_f32;
        let mut any_line = false;

        let justify_between = self.justify_between;
        let flush_line =
            |line: &mut Vec<(f32, layout::Node)>, y: f32, lh: f32, out: &mut Vec<layout::Node>| {
                let line_len = line.len();
                let last_end = line.last().map_or(0.0, |(x, node)| *x + node.size().width);
                let extra_gap = if justify_between && line_len > 1 && max_width.is_finite() {
                    ((max_width - last_end) / (line_len - 1) as f32).max(0.0)
                } else {
                    0.0
                };
                for (idx, (x, node)) in line.drain(..).enumerate() {
                    let nh = node.size().height;
                    let offset_y = ((lh - nh) * 0.5).max(0.0);
                    let final_x = x + extra_gap * idx as f32;
                    out.push(node.move_to(Point::new(final_x, y + offset_y)));
                }
            };

        for (child, child_tree) in self.children.iter().zip(&mut tree.children) {
            let node = child
                .as_widget()
                .layout(child_tree, renderer, &child_limits);
            let child_size = node.size();

            if !current_line.is_empty()
                && max_width.is_finite()
                && cursor_x + self.spacing + child_size.width > max_width + 0.5
            {
                flush_line(&mut current_line, cursor_y, line_height, &mut placed);
                cursor_y += line_height + self.line_spacing;
                cursor_x = 0.0;
                line_height = 0.0;
            }

            let x = if current_line.is_empty() {
                0.0
            } else {
                cursor_x + self.spacing
            };
            cursor_x = x + child_size.width;
            line_height = line_height.max(child_size.height);
            max_line_width = max_line_width.max(cursor_x);
            any_line = true;
            current_line.push((x, node));
        }

        if !current_line.is_empty() {
            flush_line(&mut current_line, cursor_y, line_height, &mut placed);
        }

        let total_height = if any_line {
            cursor_y + line_height
        } else {
            0.0
        };
        let intrinsic = Size::new(max_line_width, total_height);
        let resolved = limits.resolve(self.width, Length::Shrink, intrinsic);
        layout::Node::with_children(resolved, placed)
    }

    fn operate(
        &self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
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
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) -> event::Status {
        let mut status = event::Status::Ignored;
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
            ) == event::Status::Captured
            {
                status = event::Status::Captured;
            }
        }
        status
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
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
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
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
        tree: &'b mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: iced::Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        overlay::from_children(&mut self.children, tree, layout, renderer, translation)
    }
}

impl<'a, M: 'a> From<FlowRow<'a, M>> for Element<'a, M> {
    fn from(flow: FlowRow<'a, M>) -> Self {
        Element::new(flow)
    }
}

/// Secondary pane width strategy in horizontal side-by-side mode of `AdaptiveSplit`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum AdaptiveSplitRatio {
    Portions(u16, u16),
    FixedSecondary(f32),
}

/// Pure responsive 2-pane layout widget: places `primary` and `secondary` side-by-side when
/// available width >= `min_row_width`, and stacks `primary` above `secondary` at full width
/// on narrow viewports (e.g. `800x600`).
pub(crate) struct AdaptiveSplit<'a, M> {
    children: [Element<'a, M>; 2],
    min_row_width: f32,
    spacing: f32,
    ratio: AdaptiveSplitRatio,
    row_height: Option<f32>,
    stacked_primary_height: Option<f32>,
    stacked_secondary_height: Option<f32>,
}

impl<'a, M> AdaptiveSplit<'a, M> {
    pub(crate) fn new(
        primary: impl Into<Element<'a, M>>,
        secondary: impl Into<Element<'a, M>>,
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

    pub(crate) fn min_row_width(mut self, width: f32) -> Self {
        self.min_row_width = width.max(120.0);
        self
    }

    pub(crate) fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.0);
        self
    }

    pub(crate) fn ratio(mut self, ratio: AdaptiveSplitRatio) -> Self {
        self.ratio = ratio;
        self
    }

    pub(crate) fn row_height(mut self, height: f32) -> Self {
        self.row_height = Some(height.max(120.0));
        self
    }

    pub(crate) fn stacked_heights(mut self, primary: f32, secondary: Option<f32>) -> Self {
        self.stacked_primary_height = Some(primary.max(120.0));
        self.stacked_secondary_height = secondary.map(|h| h.max(120.0));
        self
    }
}

pub(crate) fn adaptive_split<'a, M: 'a>(
    primary: impl Into<Element<'a, M>>,
    secondary: impl Into<Element<'a, M>>,
) -> AdaptiveSplit<'a, M> {
    AdaptiveSplit::new(primary, secondary)
}

impl<M> Widget<M, Theme, Renderer> for AdaptiveSplit<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: Length::Fill,
            height: Length::Shrink,
        }
    }

    fn layout(&self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> layout::Node {
        let max_w = limits.max().width;
        let max_h = limits.max().height;
        let mut child_iter = self.children.iter().zip(&mut tree.children);
        let Some((first_child, first_tree)) = child_iter.next() else {
            return layout::Node::new(Size::ZERO);
        };
        let Some((second_child, second_tree)) = child_iter.next() else {
            return layout::Node::new(Size::ZERO);
        };

        if max_w >= self.min_row_width && max_w.is_finite() {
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
                    Limits::new(Size::new(w1, h), Size::new(w1, h))
                }
                None => Limits::new(Size::new(w1, 0.0), Size::new(w1, max_h)),
            };
            let lim2 = Limits::new(Size::new(w2, 0.0), Size::new(w2, max_h));
            let n1 = first_child.as_widget().layout(first_tree, renderer, &lim1);
            let n2 = second_child
                .as_widget()
                .layout(second_tree, renderer, &lim2);
            let total_h = n1.size().height.max(n2.size().height);
            let placed2 = n2.move_to(Point::new(w1 + self.spacing, 0.0));
            let resolved = limits.resolve(Length::Fill, Length::Shrink, Size::new(max_w, total_h));
            layout::Node::with_children(resolved, vec![n1, placed2])
        } else {
            let lim1 = match self.stacked_primary_height {
                Some(h) => Limits::new(
                    Size::new(max_w, h.min(max_h)),
                    Size::new(max_w, h.min(max_h)),
                ),
                None => Limits::new(Size::new(max_w, 0.0), Size::new(max_w, max_h)),
            };
            let n1 = first_child.as_widget().layout(first_tree, renderer, &lim1);
            let y2 = n1.size().height + self.spacing;
            let rem_h = if max_h.is_finite() {
                (max_h - y2).max(0.0)
            } else {
                f32::INFINITY
            };
            let lim2 = match self.stacked_secondary_height {
                Some(h) => Limits::new(
                    Size::new(max_w, h.min(rem_h)),
                    Size::new(max_w, h.min(rem_h)),
                ),
                None => Limits::new(Size::new(max_w, 0.0), Size::new(max_w, rem_h)),
            };
            let n2 = second_child
                .as_widget()
                .layout(second_tree, renderer, &lim2);
            let total_h = y2 + n2.size().height;
            let placed2 = n2.move_to(Point::new(0.0, y2));
            let resolved = limits.resolve(Length::Fill, Length::Shrink, Size::new(max_w, total_h));
            layout::Node::with_children(resolved, vec![n1, placed2])
        }
    }

    fn operate(
        &self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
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
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) -> event::Status {
        let mut status = event::Status::Ignored;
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
            ) == event::Status::Captured
            {
                status = event::Status::Captured;
            }
        }
        status
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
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
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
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
        tree: &'b mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: iced::Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        overlay::from_children(&mut self.children, tree, layout, renderer, translation)
    }
}

impl<'a, M: 'a> From<AdaptiveSplit<'a, M>> for Element<'a, M> {
    fn from(split: AdaptiveSplit<'a, M>) -> Self {
        Element::new(split)
    }
}

/// Program trait for [`ClippedCanvas`], mirroring `iced::widget::canvas::Program`
/// while drawing into a layer-clipped frame without `renderer.with_translation`.
///
/// Avoiding `renderer.with_translation` and wrapping drawing in `renderer.with_layer`
/// prevents both:
/// 1. `iced_tiny_skia 0.13.0` untranslated `clip_bounds` + reversed `group.transformation() * scale`
///    HiDPI offset bugs (which shifted `Canvas` up-left onto the toolbar at 1.25x/1.5x scale).
/// 2. Unclipped `Canvas` primitives/text bleeding over adjacent sidebar panels.
pub(crate) trait ClippedCanvasProgram<M> {
    type State: Default + 'static;

    fn update(
        &self,
        _state: &mut Self::State,
        _event: CanvasEvent,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<M>) {
        (canvas::event::Status::Ignored, None)
    }

    fn draw_frame(
        &self,
        state: &Self::State,
        frame: &mut Frame,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    );

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        mouse::Interaction::default()
    }
}

pub(crate) struct ClippedCanvas<P> {
    program: P,
    width: Length,
    height: Length,
}

impl<P> ClippedCanvas<P> {
    pub(crate) fn new(program: P) -> Self {
        Self {
            program,
            width: Length::Fixed(100.0),
            height: Length::Fixed(100.0),
        }
    }

    pub(crate) fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub(crate) fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

pub(crate) fn clipped_canvas<P>(program: P) -> ClippedCanvas<P> {
    ClippedCanvas::new(program)
}

impl<P, M> Widget<M, Theme, Renderer> for ClippedCanvas<P>
where
    P: ClippedCanvasProgram<M>,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<P::State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(P::State::default())
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: self.height,
        }
    }

    fn layout(&self, _tree: &mut Tree, _renderer: &Renderer, limits: &Limits) -> layout::Node {
        layout::atomic(limits, self.width, self.height)
    }

    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) -> event::Status {
        let bounds = layout.bounds();
        let canvas_event = match event {
            Event::Mouse(mouse_event) => CanvasEvent::Mouse(mouse_event),
            Event::Touch(touch_event) => CanvasEvent::Touch(touch_event),
            Event::Keyboard(keyboard_event) => CanvasEvent::Keyboard(keyboard_event),
            _ => return event::Status::Ignored,
        };
        let state = tree.state.downcast_mut::<P::State>();
        let (status, message) = self.program.update(state, canvas_event, bounds, cursor);
        if let Some(msg) = message {
            shell.publish(msg);
        }
        match status {
            canvas::event::Status::Captured => event::Status::Captured,
            canvas::event::Status::Ignored => event::Status::Ignored,
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<P::State>();
        self.program
            .mouse_interaction(state, layout.bounds(), cursor)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        let state = tree.state.downcast_ref::<P::State>();
        renderer.with_layer(bounds, |renderer| {
            let mut outer = Frame::new(
                renderer,
                Size::new(
                    (bounds.x + bounds.width).max(1.0),
                    (bounds.y + bounds.height).max(1.0),
                ),
            );
            outer.with_clip(bounds, |frame| {
                self.program.draw_frame(state, frame, bounds, cursor);
            });
            renderer.draw_geometry(outer.into_geometry());
        });
    }
}

impl<'a, P, M> From<ClippedCanvas<P>> for Element<'a, M>
where
    P: ClippedCanvasProgram<M> + 'a,
    M: 'a,
{
    fn from(canvas: ClippedCanvas<P>) -> Self {
        Element::new(canvas)
    }
}

pub(crate) fn meter_block<'a, M: 'a>(p: KilnPalette, label: &'a str, pct: f32) -> Element<'a, M> {
    let clamped = pct.clamp(0.0, 100.0);
    let pct_color = if clamped >= 90.0 {
        p.danger
    } else if clamped >= 75.0 {
        p.warning
    } else {
        p.foreground
    };

    column![
        row![
            text(label)
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            horizontal_space(),
            text(format!("{clamped:>3.0}%"))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(pct_color),
        ],
        progress_bar(0.0..=100.0, clamped)
            .style(theme::meter_bar_style(p, clamped))
            .height(Length::Fixed(10.0)),
    ]
    .spacing(4)
    .width(Length::FillPortion(1))
    .into()
}
