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

use iced::advanced::layout::{self, Layout, Limits};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::event::{self, Event};
use iced::font::{Family, Style as FontStyle, Weight};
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
            horizontal_space(),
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
        .align_y(Alignment::Center),
    )
    .padding([8, 14])
    .width(Length::Fill)
    .style(theme::table_head_style(p));

    let mut chips = row![].spacing(8).align_y(Alignment::Center);
    let mut rows = column![].spacing(6);
    let mut chip_count = 0usize;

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
            format!("{} (optional)", spec.label)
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
                horizontal_space(),
                text(state_text)
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(chip_fg)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .style(theme::action_button_style(p, enabled))
        .padding([7, 10])
        .width(Length::FillPortion(1))
        .on_press_maybe((!is_last_enabled).then_some(Message::ToggleModule(spec.tab)));

        chips = chips.push(chip);
        chip_count += 1;
        if chip_count.is_multiple_of(3) {
            rows = rows.push(chips);
            chips = row![].spacing(8).align_y(Alignment::Center);
        }
    }
    if !chip_count.is_multiple_of(3) {
        rows = rows.push(chips);
    }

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
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
            text(value)
                .font(FONT_MONO_BOLD)
                .size(16)
                .color(value_color)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(4),
    )
    .padding([9, 12])
    .width(Length::FillPortion(1))
    .clip(true)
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
