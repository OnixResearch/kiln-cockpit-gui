//! Bombadil-style headless property-based UI explorer & layout invariant fuzzer
//! for `kiln-cockpit-gui`.
//!
//! Runs real `iced` 0.13 layout (`Widget::layout`) and `iced_tiny_skia` rendering
//! (`Widget::draw`) headlessly against `CockpitApp::view()` with zero network or
//! disk side effects, checking geometric, text-shaping, overlap, terminology, and
//! behavioral state-machine invariants across all 8 views and 5 viewport sizes.

use std::collections::{BTreeMap, BTreeSet};

use iced::advanced::graphics::text::Text as GraphicsText;
use iced::advanced::layout::{Layout, Limits};
use iced::advanced::renderer::{self};
use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable, TextInput};
use iced::advanced::widget::{Id, Operation, Tree, tree};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::{Space, button, text, text_editor, text_input};
use iced::{Element, Pixels, Point, Rectangle, Renderer, Size, Vector, mouse};
use kiln_fleet_core::tokens::TokenRole;
use kiln_fleet_core::wire_types::{
    CallerWhoamiDto, FairnessStatusDto, HcConnectionProfileDto, PaneControlStateDto,
    PresenceEntryDto, SlurmClusterStatusDto,
};

use crate::client::{MutationError, MutationOutcome, WatchStepOutcome};
use crate::core::{
    AutoscaleDecisionView, AutoscaleProviderKind, COCKPIT_MODULES, CairnArtifactTab,
    CairnChangeDetailView, CairnChangeSummaryView, CairnPromoteInput, CairnStageFilter,
    CairnTaskItemView, CairnValidationResultView, CallerAuthContext, ClaimItemMeta, ClaimRow,
    CockpitModuleConfig, CockpitSnapshot, CockpitTab, ConflictBanner, ConflictKind, FinalizerRow,
    HC_ALL_CONNECTION_ID, HerdrPaneMeta, HerdrScrollMetrics, LivePolicyView,
    MachineConditionSummary, MachineRow, MergeQueueFilter, MergeTrainActiveBatchView,
    MergeTrainAllowlistRuleView, MergeTrainBisectPhaseView, MergeTrainBisectView,
    MergeTrainConflictLocationView, MergeTrainEntryView, MergeTrainEventView,
    MergeTrainMetricsView, MergeTrainNextBatchPreviewView, MergeTrainPathMatchRuleView,
    MergeTrainPolicySummaryView, MergeTrainSkippedPrPreviewView, MergeTrainStatusView, PaneRow,
    PendingMutation, PrApprovalView, ProjectRecordView, ReconcilePlanSummary, RemediationPreview,
    SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW, WatchEventFrame, WatchPollBatch, WorkItemMeta,
    WorkQueueSummary, WorkRow, WorkStatusFilter, WorkloadIdentityView, pane_meta_key,
    prove_cairn_promote, prove_dispatch_toggle, prove_finalizer_force_clear, prove_machine_pause,
    work_meta_key,
};
use crate::graph_editor::{CairnNodeKind, EditorDomain, EditorNodeKind, LatticeNodeKind};
use crate::rio_terminal::HcRioSession;
use crate::views::FONT_SANS;
use crate::{CockpitApp, Message};

const VIEWPORTS: [(f32, f32); 6] = [
    (800.0, 600.0),
    (900.0, 700.0),
    (1100.0, 750.0),
    (1280.0, 800.0),
    (1440.0, 900.0),
    (1920.0, 1080.0),
];

const HSCROLL_ID_STR: &str = "cockpit-hscroll";
const EDGE_TOLERANCE_PX: f32 = 1.0;
const TEXT_EDGE_TOLERANCE_PX: f32 = 1.5;
const TEXT_CLIP_TOLERANCE_PX: f32 = 3.0;
const OVERLAP_TOLERANCE_PX: f32 = 1.0;
const MIN_BUTTON_WIDTH_PX: f32 = 16.0;
const MIN_BUTTON_HEIGHT_PX: f32 = 14.0;
const MIN_INPUT_WIDTH_PX: f32 = 32.0;
const MIN_INPUT_HEIGHT_PX: f32 = 16.0;
const SQUISH_MAX_WIDTH_PX: f32 = 28.0;
const SQUISH_MIN_HEIGHT_PX: f32 = 55.0;
const RULE_THICKNESS_CUTOFF_PX: f32 = 4.0;
const MAX_INTERACTIVES_PER_VIEW: usize = 600;
const MAX_SCROLLABLES_PER_VIEW: usize = 80;

/// Unicode glyphs known to render as hatched tofu boxes in Berkeley Mono or cause
/// inconsistent fallback rendering in monospaced NASA-1975 cockpit badges/buttons.
const FORBIDDEN_MONO_GLYPHS: [char; 10] = [
    '\u{FFFD}', // replacement character
    '▾',        // U+25BE
    '▴',        // U+25B4
    '✓',        // U+2713
    '●',        // U+25CF
    '○',        // U+25CB
    '↑',        // U+2191
    '↓',        // U+2193
    '→',        // U+2192
    '−',        // U+2212
];

#[derive(Clone, Debug)]
struct WidgetTags {
    button: tree::Tag,
    text: tree::Tag,
    text_input: tree::Tag,
    text_editor: tree::Tag,
}

impl WidgetTags {
    fn probe() -> Self {
        let btn: Element<'_, ()> = button(Space::new(0, 0)).into();
        let txt: Element<'_, ()> = text("x").into();
        let ti: Element<'_, ()> = text_input("", "").into();
        let content = text_editor::Content::new();
        let te: Element<'_, ()> = text_editor(&content).into();
        Self {
            button: Tree::new(&btn).tag,
            text: Tree::new(&txt).tag,
            text_input: Tree::new(&ti).tag,
            text_editor: Tree::new(&te).tag,
        }
    }
}

#[derive(Clone, Debug)]
struct ScrolledRegion {
    bounds: Rectangle,
    content_bounds: Rectangle,
    is_horizontal: bool,
}

struct ScrollableScanner {
    hscroll_id: Id,
    scrollables: Vec<ScrolledRegion>,
    id_counts: BTreeMap<String, usize>,
}

impl ScrollableScanner {
    fn new() -> Self {
        Self {
            hscroll_id: Id::new(HSCROLL_ID_STR),
            scrollables: Vec::new(),
            id_counts: BTreeMap::new(),
        }
    }
}

impl Operation<()> for ScrollableScanner {
    fn container(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        operate_on_children: &mut dyn FnMut(&mut dyn Operation<()>),
    ) {
        operate_on_children(self);
    }

    fn scrollable(
        &mut self,
        _state: &mut dyn Scrollable,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
    ) {
        if let Some(candidate) = id {
            let key = format!("{candidate:?}");
            *self.id_counts.entry(key).or_insert(0) += 1;
        }
        let is_horizontal = id.is_some_and(|candidate| candidate == &self.hscroll_id);
        self.scrollables.push(ScrolledRegion {
            bounds,
            content_bounds,
            is_horizontal,
        });
    }

    fn focusable(&mut self, _state: &mut dyn Focusable, _id: Option<&Id>) {}

    fn text_input(&mut self, _state: &mut dyn TextInput, _id: Option<&Id>) {}

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

#[derive(Clone, Debug)]
struct DrawnTextSample {
    content: String,
    bounds: Rectangle,
    clip_bounds: Rectangle,
    min_bounds: Size,
    color: iced::Color,
    from_canvas: bool,
}

#[derive(Clone, Debug)]
struct DrawnQuadSample {
    bounds: Rectangle,
    color: iced::Color,
}

#[derive(Clone, Debug)]
struct InteractiveBox {
    kind: &'static str,
    bounds: Rectangle,
    scroll_scope: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ViolationKind {
    InvalidBounds,
    HorizontalOverflow,
    TextClippedByContainer,
    VerticalTextSquish,
    CrushedInteractive,
    SiblingOverlap,
    DuplicateScrollableId,
    MissingGlyph,
    LowContrastText,
    UnboundedListWidgets,
    StaleTerminology,
    BehavioralInvariant,
}

#[derive(Clone, Debug)]
struct Violation {
    kind: ViolationKind,
    context: String,
    detail: String,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{:?}] {} :: {}", self.kind, self.context, self.detail)
    }
}

fn rect_approx_eq(a: Rectangle, b: Rectangle) -> bool {
    (a.x - b.x).abs() < 0.75
        && (a.y - b.y).abs() < 0.75
        && (a.width - b.width).abs() < 0.75
        && (a.height - b.height).abs() < 0.75
}

fn rect_overlap_wh(a: Rectangle, b: Rectangle) -> (f32, f32) {
    let left = a.x.max(b.x);
    let right = (a.x + a.width).min(b.x + b.width);
    let top = a.y.max(b.y);
    let bottom = (a.y + a.height).min(b.y + b.height);
    ((right - left).max(0.0), (bottom - top).max(0.0))
}

fn rect_is_valid(r: Rectangle) -> bool {
    r.x.is_finite()
        && r.y.is_finite()
        && r.width.is_finite()
        && r.height.is_finite()
        && r.width >= 0.0
        && r.height >= 0.0
}

fn point_inside_rect(p: Point, r: Rectangle, tol: f32) -> bool {
    p.x >= r.x - tol
        && p.x <= r.x + r.width + tol
        && p.y >= r.y - tol
        && p.y <= r.y + r.height + tol
}

fn nearest_text_for_rect(rect: Rectangle, texts: &[DrawnTextSample]) -> String {
    let mut matched: Vec<&str> = Vec::new();
    for sample in texts {
        let (ow, oh) = rect_overlap_wh(rect, sample.bounds);
        if ow > 0.5 && oh > 0.5 {
            let trimmed = sample.content.trim();
            if !trimmed.is_empty() {
                matched.push(trimmed);
                if matched.len() >= 3 {
                    break;
                }
            }
        }
    }
    if matched.is_empty() {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let mut best: Option<(f32, &str)> = None;
        for sample in texts {
            let sx = sample.bounds.x + sample.bounds.width * 0.5;
            let sy = sample.bounds.y + sample.bounds.height * 0.5;
            let dist = (cx - sx).hypot(cy - sy);
            if dist < 120.0
                && best.is_none_or(|(best_d, _)| dist < best_d)
                && !sample.content.trim().is_empty()
            {
                best = Some((dist, sample.content.trim()));
            }
        }
        if let Some((_, snippet)) = best {
            return format!("near '{snippet}'");
        }
        return "(no text)".to_owned();
    }
    let joined = matched.join(" | ");
    let truncated: String = joined.chars().take(72).collect();
    format!("'{truncated}'")
}

fn relative_luminance(c: iced::Color) -> f32 {
    let lin = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn contrast_ratio(fg: iced::Color, bg: iced::Color) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn new_test_renderer() -> Renderer {
    Renderer::Secondary(iced_tiny_skia::Renderer::new(FONT_SANS, Pixels(14.0)))
}

fn tiny_skia_renderer_mut(renderer: &mut Renderer) -> Option<&mut iced_tiny_skia::Renderer> {
    match renderer {
        Renderer::Secondary(skia) => Some(skia),
        Renderer::Primary(_) => None,
    }
}

fn tiny_skia_layers(renderer: &mut Renderer) -> &[iced_tiny_skia::Layer] {
    match renderer {
        Renderer::Secondary(skia) => skia.layers(),
        Renderer::Primary(_) => &[],
    }
}

fn extract_drawn_quads(renderer: &mut Renderer) -> Vec<DrawnQuadSample> {
    let mut out = Vec::new();
    for layer in tiny_skia_layers(renderer) {
        for (quad, bg) in &layer.quads {
            let color = background_to_color(bg);
            if color.a >= 0.85 && quad.bounds.width >= 8.0 && quad.bounds.height >= 8.0 {
                out.push(DrawnQuadSample {
                    bounds: quad.bounds,
                    color,
                });
            }
        }
    }
    out
}

fn extract_drawn_texts(renderer: &mut Renderer) -> Vec<DrawnTextSample> {
    let mut out = Vec::new();
    for layer in tiny_skia_layers(renderer) {
        for item in &layer.text {
            let item_clip = item.clip_bounds();
            let item_tx = item.transformation();
            for txt in item.as_slice() {
                match txt {
                    GraphicsText::Paragraph {
                        paragraph,
                        position,
                        color,
                        clip_bounds,
                        transformation,
                    } => {
                        let tx = *transformation * item_tx;
                        let mut pos = *position * tx;
                        let min_bounds = paragraph.min_bounds * tx.scale_factor();
                        match paragraph.horizontal_alignment {
                            iced::alignment::Horizontal::Center => pos.x -= min_bounds.width * 0.5,
                            iced::alignment::Horizontal::Right => pos.x -= min_bounds.width,
                            iced::alignment::Horizontal::Left => {}
                        }
                        match paragraph.vertical_alignment {
                            iced::alignment::Vertical::Center => pos.y -= min_bounds.height * 0.5,
                            iced::alignment::Vertical::Bottom => pos.y -= min_bounds.height,
                            iced::alignment::Vertical::Top => {}
                        }
                        let clip = (*clip_bounds * tx)
                            .intersection(&item_clip)
                            .unwrap_or(*clip_bounds * tx);
                        let content = paragraph
                            .upgrade()
                            .map(|p| {
                                p.buffer()
                                    .lines
                                    .iter()
                                    .map(|line| line.text())
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            })
                            .unwrap_or_default();
                        out.push(DrawnTextSample {
                            content,
                            bounds: Rectangle::new(pos, min_bounds),
                            clip_bounds: clip,
                            min_bounds,
                            color: *color,
                            from_canvas: false,
                        });
                    }
                    GraphicsText::Cached {
                        content,
                        bounds,
                        color,
                        clip_bounds,
                        ..
                    } => {
                        let b = *bounds * item_tx;
                        out.push(DrawnTextSample {
                            content: content.clone(),
                            bounds: b,
                            clip_bounds: *clip_bounds * item_tx,
                            min_bounds: b.size(),
                            color: *color,
                            from_canvas: true,
                        });
                    }
                    GraphicsText::Editor {
                        editor,
                        position,
                        color,
                        clip_bounds,
                        transformation,
                    } => {
                        let tx = *transformation * item_tx;
                        let pos = *position * tx;
                        let clip = (*clip_bounds * tx)
                            .intersection(&item_clip)
                            .unwrap_or(*clip_bounds * tx);
                        let _ = editor;
                        out.push(DrawnTextSample {
                            content: String::new(),
                            bounds: Rectangle::new(pos, clip.size()),
                            clip_bounds: clip,
                            min_bounds: Size::ZERO,
                            color: *color,
                            from_canvas: false,
                        });
                    }
                    GraphicsText::Raw { .. } => {}
                }
            }
        }
    }
    out
}

struct WalkCtx<'a> {
    tags: &'a WidgetTags,
    viewport: Size,
    context_label: &'a str,
    scrollables: &'a [ScrolledRegion],
    drawn_texts: &'a [DrawnTextSample],
    drawn_quads: &'a [DrawnQuadSample],
    default_bg: iced::Color,
    interactives: Vec<InteractiveBox>,
    violations: Vec<Violation>,
    next_scroll_scope: usize,
    hscroll_rects: Vec<Rectangle>,
    input_or_editor_rects: Vec<Rectangle>,
}

fn layout_max_depth(layout: Layout<'_>) -> usize {
    let mut best = 0usize;
    for child in layout.children() {
        best = best.max(1 + layout_max_depth(child));
    }
    best
}

fn tree_max_depth(tree: &Tree) -> usize {
    let mut best = 0usize;
    for child in &tree.children {
        best = best.max(1 + tree_max_depth(child));
    }
    best
}

impl<'a> WalkCtx<'a> {
    fn is_hscroll_node(&self, bounds: Rectangle, child_layouts: &[Layout<'_>]) -> bool {
        let Some(first_child) = child_layouts.first() else {
            return false;
        };
        if child_layouts.len() != 1 {
            return false;
        }
        let start = self
            .scrollables
            .partition_point(|s| s.bounds.y < bounds.y - 1.0);
        for s in self.scrollables.get(start..).unwrap_or_default() {
            if s.bounds.y > bounds.y + 1.0 {
                break;
            }
            if s.is_horizontal
                && rect_approx_eq(s.bounds, bounds)
                && rect_approx_eq(s.content_bounds, first_child.bounds())
            {
                return true;
            }
        }
        false
    }

    fn is_any_scrollable_node(&self, bounds: Rectangle, child_layouts: &[Layout<'_>]) -> bool {
        let Some(first_child) = child_layouts.first() else {
            return false;
        };
        if child_layouts.len() != 1 {
            return false;
        }
        let start = self
            .scrollables
            .partition_point(|s| s.bounds.y < bounds.y - 1.0);
        for s in self.scrollables.get(start..).unwrap_or_default() {
            if s.bounds.y > bounds.y + 1.0 {
                break;
            }
            if rect_approx_eq(s.bounds, bounds)
                && rect_approx_eq(s.content_bounds, first_child.bounds())
            {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(
        &mut self,
        layout: Layout<'_>,
        tree: Option<&Tree>,
        in_hscroll: bool,
        in_input_or_editor: bool,
        active_left: f32,
        active_right: f32,
        scroll_scope: usize,
        depth: usize,
    ) {
        let bounds = layout.bounds();

        // 1. Validity check: no NaN / infinite / negative dimensions
        if !rect_is_valid(bounds) {
            self.violations.push(Violation {
                kind: ViolationKind::InvalidBounds,
                context: self.context_label.to_owned(),
                detail: format!("invalid node bounds at depth {depth}: {bounds:?}"),
            });
            return;
        }

        let child_layouts: Vec<Layout<'_>> = layout.children().collect();
        let child_is_scrollable = child_layouts.first().is_some_and(|c| {
            let grand: Vec<Layout<'_>> = c.children().collect();
            self.is_any_scrollable_node(c.bounds(), &grand)
        });
        let is_scrollable =
            !child_is_scrollable && self.is_any_scrollable_node(bounds, &child_layouts);
        let is_hscroll = is_scrollable && self.is_hscroll_node(bounds, &child_layouts);

        // `iced::widget::Container` wraps its content in a Layout::Node without adding
        // a Tree node (its Tree IS its content's Tree). Detect transparent container
        // wrappers so Tree stays aligned with Layout through arbitrary nesting.
        let is_transparent_container = if let Some(t) = tree {
            child_layouts.len() == 1
                && !is_scrollable
                && t.tag != self.tags.button
                && t.tag != self.tags.text_input
                && t.tag != self.tags.text_editor
                && t.tag != self.tags.text
                && (child_is_scrollable
                    || t.children.len() != 1
                    || layout_max_depth(layout) > tree_max_depth(t))
        } else {
            false
        };

        let effective_tree = if is_transparent_container { None } else { tree };
        let is_button = effective_tree.is_some_and(|t| t.tag == self.tags.button);
        let is_text = effective_tree.is_some_and(|t| t.tag == self.tags.text);
        let is_text_input = effective_tree.is_some_and(|t| t.tag == self.tags.text_input);
        let is_text_editor = effective_tree.is_some_and(|t| t.tag == self.tags.text_editor);

        if is_hscroll {
            self.hscroll_rects.push(bounds);
        }
        if is_text_input || is_text_editor {
            self.input_or_editor_rects.push(bounds);
        }

        // 2. Horizontal overflow / right-edge clipping check (for non-horizontally-scrollable widgets)
        if !in_hscroll && !in_input_or_editor && bounds.width > 0.0 && bounds.height > 0.0 {
            let right = bounds.x + bounds.width;
            if right > self.viewport.width + EDGE_TOLERANCE_PX {
                let label = nearest_text_for_rect(bounds, self.drawn_texts);
                self.violations.push(Violation {
                    kind: ViolationKind::HorizontalOverflow,
                    context: self.context_label.to_owned(),
                    detail: format!(
                        "widget overflows viewport right ({right:.1} > {:.1}) bounds={bounds:?} {label}",
                        self.viewport.width
                    ),
                });
            } else if right > active_right + EDGE_TOLERANCE_PX {
                let label = nearest_text_for_rect(bounds, self.drawn_texts);
                self.violations.push(Violation {
                    kind: ViolationKind::HorizontalOverflow,
                    context: self.context_label.to_owned(),
                    detail: format!(
                        "widget overflows parent right ({right:.1} > {active_right:.1}) bounds={bounds:?} {label}"
                    ),
                });
            }
            if bounds.x < active_left - EDGE_TOLERANCE_PX {
                let label = nearest_text_for_rect(bounds, self.drawn_texts);
                self.violations.push(Violation {
                    kind: ViolationKind::HorizontalOverflow,
                    context: self.context_label.to_owned(),
                    detail: format!(
                        "widget overflows parent left ({:.1} < {active_left:.1}) bounds={bounds:?} {label}",
                        bounds.x
                    ),
                });
            }
        }

        // 3. Crushed interactive elements check + interactive registry
        if is_button {
            if bounds.width < MIN_BUTTON_WIDTH_PX || bounds.height < MIN_BUTTON_HEIGHT_PX {
                let label = nearest_text_for_rect(bounds, self.drawn_texts);
                self.violations.push(Violation {
                    kind: ViolationKind::CrushedInteractive,
                    context: self.context_label.to_owned(),
                    detail: format!(
                        "button crushed to {:.1}x{:.1} {label}",
                        bounds.width, bounds.height
                    ),
                });
            }
            if !in_hscroll && bounds.y < self.viewport.height + 64.0 {
                // Check that single-line button text actually clipped within this button fits inside button width
                let text_start = self
                    .drawn_texts
                    .partition_point(|s| s.bounds.y + s.bounds.height < bounds.y - 2.0);
                for sample in self.drawn_texts.get(text_start..).unwrap_or_default() {
                    if sample.bounds.y > bounds.y + bounds.height + 2.0 {
                        break;
                    }
                    if sample.from_canvas || sample.content.trim().is_empty() {
                        continue;
                    }
                    let (clip_ow, clip_oh) = rect_overlap_wh(sample.clip_bounds, bounds);
                    if clip_ow <= 1.0 || clip_oh <= 1.0 {
                        continue;
                    }
                    let center = Point::new(
                        sample.bounds.x + sample.bounds.width.min(bounds.width) * 0.5,
                        sample.bounds.y + sample.bounds.height * 0.5,
                    );
                    if point_inside_rect(center, bounds, 1.0)
                        && point_inside_rect(center, sample.clip_bounds, 1.0)
                        && !sample.content.contains('\n')
                        && sample.min_bounds.width > bounds.width + 2.5
                    {
                        self.violations.push(Violation {
                            kind: ViolationKind::HorizontalOverflow,
                            context: self.context_label.to_owned(),
                            detail: format!(
                                "button label '{}' text width {:.1} overflows button width {:.1} (bounds={bounds:?})",
                                sample.content.trim(),
                                sample.min_bounds.width,
                                bounds.width
                            ),
                        });
                    }
                }
            }
            self.interactives.push(InteractiveBox {
                kind: "button",
                bounds,
                scroll_scope,
            });
        }
        if is_text_input {
            if bounds.width < MIN_INPUT_WIDTH_PX || bounds.height < MIN_INPUT_HEIGHT_PX {
                let label = nearest_text_for_rect(bounds, self.drawn_texts);
                self.violations.push(Violation {
                    kind: ViolationKind::CrushedInteractive,
                    context: self.context_label.to_owned(),
                    detail: format!(
                        "text_input crushed to {:.1}x{:.1} {label}",
                        bounds.width, bounds.height
                    ),
                });
            }
            self.interactives.push(InteractiveBox {
                kind: "text_input",
                bounds,
                scroll_scope,
            });
        }

        // 4. Vertical 1-char text squish check on leaf text / narrow badge nodes
        let is_leaf = child_layouts.is_empty();
        if (is_text || (is_leaf && !is_text_input && !is_text_editor))
            && bounds.width > RULE_THICKNESS_CUTOFF_PX
            && bounds.width < SQUISH_MAX_WIDTH_PX
            && bounds.height > SQUISH_MIN_HEIGHT_PX
        {
            let label = nearest_text_for_rect(bounds, self.drawn_texts);
            self.violations.push(Violation {
                kind: ViolationKind::VerticalTextSquish,
                context: self.context_label.to_owned(),
                detail: format!(
                    "narrow vertical tower {:.1}x{:.1} at ({:.1}, {:.1}) {label}",
                    bounds.width, bounds.height, bounds.x, bounds.y
                ),
            });
        }

        // 5. Sibling overlap check (direct children of a layout container)
        if child_layouts.len() > 1 && !is_text_input && !is_text_editor {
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
                    let (ow, oh) = rect_overlap_wh(ba, bb);
                    if ow > OVERLAP_TOLERANCE_PX && oh > OVERLAP_TOLERANCE_PX {
                        let la = nearest_text_for_rect(ba, self.drawn_texts);
                        let lb = nearest_text_for_rect(bb, self.drawn_texts);
                        self.violations.push(Violation {
                            kind: ViolationKind::SiblingOverlap,
                            context: self.context_label.to_owned(),
                            detail: format!(
                                "siblings overlap by {ow:.1}x{oh:.1}px: {ba:?} ({la}) vs {bb:?} ({lb})"
                            ),
                        });
                    }
                }
            }
        }

        // Determine bounds propagated to children
        let next_in_hscroll = in_hscroll || is_hscroll;
        let next_in_input = in_input_or_editor || is_text_input || is_text_editor;
        let next_scope = if is_scrollable {
            self.next_scroll_scope += 1;
            self.next_scroll_scope
        } else {
            scroll_scope
        };
        let next_left = if next_in_hscroll {
            f32::NEG_INFINITY
        } else {
            active_left.max(bounds.x)
        };
        let next_right = if next_in_hscroll {
            f32::INFINITY
        } else {
            active_right.min(bounds.x + bounds.width)
        };

        // Recurse into children, keeping Tree aligned across transparent Container wrappers
        let child_count = child_layouts.len();
        for (idx, child_layout) in child_layouts.into_iter().enumerate() {
            let child_tree = if is_transparent_container {
                tree
            } else {
                tree.and_then(|t| {
                    if t.children.len() == child_count {
                        t.children.get(idx)
                    } else {
                        None
                    }
                })
            };
            self.walk(
                child_layout,
                child_tree,
                next_in_hscroll,
                next_in_input,
                next_left,
                next_right,
                next_scope,
                depth + 1,
            );
        }
    }

    fn finalize_global_checks(&mut self) {
        // A. Vertical scrollables must never overflow horizontally!
        for region in self.scrollables {
            if !region.is_horizontal
                && region.content_bounds.width > region.bounds.width + EDGE_TOLERANCE_PX
            {
                let label = nearest_text_for_rect(region.bounds, self.drawn_texts);
                self.violations.push(Violation {
                    kind: ViolationKind::HorizontalOverflow,
                    context: self.context_label.to_owned(),
                    detail: format!(
                        "vertical scrollable content_width {:.1} exceeds bounds_width {:.1} (bounds={:?}) {label}",
                        region.content_bounds.width, region.bounds.width, region.bounds
                    ),
                });
            }
        }

        // B. Interactive widgets within the same scroll scope must never overlap!
        let mut sorted_interactives: Vec<&InteractiveBox> = self.interactives.iter().collect();
        sorted_interactives.sort_by(|a, b| {
            a.scroll_scope.cmp(&b.scroll_scope).then_with(|| {
                a.bounds
                    .y
                    .partial_cmp(&b.bounds.y)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        for (i, a) in sorted_interactives.iter().enumerate() {
            let a_bottom = a.bounds.y + a.bounds.height + OVERLAP_TOLERANCE_PX;
            for b in sorted_interactives.iter().skip(i + 1) {
                if a.scroll_scope != b.scroll_scope || b.bounds.y > a_bottom {
                    break;
                }
                let (ow, oh) = rect_overlap_wh(a.bounds, b.bounds);
                if ow > OVERLAP_TOLERANCE_PX && oh > OVERLAP_TOLERANCE_PX {
                    let la = nearest_text_for_rect(a.bounds, self.drawn_texts);
                    let lb = nearest_text_for_rect(b.bounds, self.drawn_texts);
                    self.violations.push(Violation {
                        kind: ViolationKind::SiblingOverlap,
                        context: self.context_label.to_owned(),
                        detail: format!(
                            "interactive overlap ({ow:.1}x{oh:.1}px): {} {:?} ({la}) vs {} {:?} ({lb})",
                            a.kind, a.bounds, b.kind, b.bounds
                        ),
                    });
                }
            }
        }

        // B2. Bounded widget & scrollable count invariant (catches unpaginated 2,800-card freezes!)
        if self.interactives.len() > MAX_INTERACTIVES_PER_VIEW {
            self.violations.push(Violation {
                kind: ViolationKind::UnboundedListWidgets,
                context: self.context_label.to_owned(),
                detail: format!(
                    "unbounded interactive widgets in view: {} > max {MAX_INTERACTIVES_PER_VIEW}",
                    self.interactives.len()
                ),
            });
        }
        if self.scrollables.len() > MAX_SCROLLABLES_PER_VIEW {
            self.violations.push(Violation {
                kind: ViolationKind::UnboundedListWidgets,
                context: self.context_label.to_owned(),
                detail: format!(
                    "unbounded scrollables in view: {} > max {MAX_SCROLLABLES_PER_VIEW}",
                    self.scrollables.len()
                ),
            });
        }

        // C. Drawn text checks: stale terminology, missing/tofu glyphs, container clipping,
        //    vertical 1-char squish, and viewport right-edge clipping
        self.hscroll_rects
            .sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
        for sample in self.drawn_texts {
            let trimmed = sample.content.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.to_ascii_lowercase().contains("cordon") {
                self.violations.push(Violation {
                    kind: ViolationKind::StaleTerminology,
                    context: self.context_label.to_owned(),
                    detail: format!("stale 'cordon'/'uncordon' text rendered: '{trimmed}'"),
                });
            }
            if !sample.from_canvas {
                if let Some(bad_ch) = trimmed
                    .chars()
                    .find(|ch| FORBIDDEN_MONO_GLYPHS.contains(ch))
                {
                    let snippet: String = trimmed.chars().take(48).collect();
                    self.violations.push(Violation {
                        kind: ViolationKind::MissingGlyph,
                        context: self.context_label.to_owned(),
                        detail: format!(
                            "forbidden/tofu glyph '{}' (U+{:04X}) in UI text: '{snippet}'",
                            bad_ch, bad_ch as u32
                        ),
                    });
                }
                let h_start = self
                    .hscroll_rects
                    .partition_point(|hr| hr.y + hr.height < sample.bounds.y - 2.0);
                let inside_hscroll = self
                    .hscroll_rects
                    .get(h_start..)
                    .unwrap_or_default()
                    .iter()
                    .take_while(|hr| hr.y <= sample.bounds.y + 2.0)
                    .any(|hr| {
                        sample.bounds.y >= hr.y - 2.0
                            && sample.bounds.y <= hr.y + hr.height + 2.0
                            && sample.clip_bounds.x >= hr.x - 1.5
                            && sample.clip_bounds.x + sample.clip_bounds.width
                                <= hr.x + hr.width + 1.5
                    });
                let inside_input = self.input_or_editor_rects.iter().any(|ir| {
                    let (ow, oh) = rect_overlap_wh(sample.bounds, *ir);
                    ow > 0.5 && oh > 0.5
                });
                if !inside_input
                    && sample.color.a >= 0.85
                    && sample.bounds.y >= 0.0
                    && sample.bounds.y + sample.bounds.height <= self.viewport.height + 2.0
                {
                    let center = Point::new(
                        sample.bounds.x + sample.bounds.width * 0.5,
                        sample.bounds.y + sample.bounds.height * 0.5,
                    );
                    let bg = self
                        .drawn_quads
                        .iter()
                        .rev()
                        .find(|q| point_inside_rect(center, q.bounds, 0.5))
                        .map_or(self.default_bg, |q| q.color);
                    let ratio = contrast_ratio(sample.color, bg);
                    if ratio < 2.2 {
                        let snippet: String = trimmed.chars().take(48).collect();
                        self.violations.push(Violation {
                            kind: ViolationKind::LowContrastText,
                            context: self.context_label.to_owned(),
                            detail: format!(
                                "unreadable low-contrast text (ratio {ratio:.2}:1, fg={:?}, bg={:?}): '{snippet}'",
                                sample.color.into_rgba8(),
                                bg.into_rgba8()
                            ),
                        });
                    }
                }
                if trimmed.chars().count() >= 3
                    && sample.min_bounds.width > RULE_THICKNESS_CUTOFF_PX
                    && sample.min_bounds.width < SQUISH_MAX_WIDTH_PX
                    && sample.min_bounds.height > SQUISH_MIN_HEIGHT_PX
                {
                    let snippet: String = trimmed.chars().take(48).collect();
                    self.violations.push(Violation {
                        kind: ViolationKind::VerticalTextSquish,
                        context: self.context_label.to_owned(),
                        detail: format!(
                            "text paragraph squished vertically ({:.1}x{:.1}): '{snippet}'",
                            sample.min_bounds.width, sample.min_bounds.height
                        ),
                    });
                }
                if !inside_hscroll
                    && !inside_input
                    && !trimmed.contains('\n')
                    && sample.clip_bounds.width > 12.0
                    && sample.clip_bounds.width < self.viewport.width - 20.0
                    && sample.bounds.y + sample.bounds.height <= self.viewport.height + 2.0
                    && sample.min_bounds.width > sample.clip_bounds.width + TEXT_CLIP_TOLERANCE_PX
                {
                    let snippet: String = trimmed.chars().take(48).collect();
                    self.violations.push(Violation {
                        kind: ViolationKind::TextClippedByContainer,
                        context: self.context_label.to_owned(),
                        detail: format!(
                            "text clipped horizontally by container ({:.1}px > clip {:.1}px): '{snippet}'",
                            sample.min_bounds.width, sample.clip_bounds.width
                        ),
                    });
                }
                if !inside_hscroll
                    && !inside_input
                    && sample.bounds.x + sample.min_bounds.width
                        > self.viewport.width + TEXT_EDGE_TOLERANCE_PX
                {
                    let snippet: String = trimmed.chars().take(48).collect();
                    self.violations.push(Violation {
                        kind: ViolationKind::HorizontalOverflow,
                        context: self.context_label.to_owned(),
                        detail: format!(
                            "text paints past viewport right ({:.1} > {:.1}): '{snippet}'",
                            sample.bounds.x + sample.min_bounds.width,
                            self.viewport.width
                        ),
                    });
                }
            }
        }
    }
}

fn inspect_app_view(
    app: &CockpitApp,
    viewport: Size,
    tags: &WidgetTags,
    context_label: &str,
) -> Vec<Violation> {
    let mut renderer = new_test_renderer();
    let theme = app.theme();
    let element = app.view();
    let mut tree = Tree::new(&element);
    let limits = Limits::new(Size::ZERO, viewport);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = Layout::new(&node);

    // 1. Scan scrollables via iced Operation
    let mut scanner = ScrollableScanner::new();
    element
        .as_widget()
        .operate(&mut tree, layout, &renderer, &mut scanner);

    // 2. Render into tiny-skia layers (exercises all canvas draws + text shaping!)
    let viewport_rect = Rectangle::with_size(viewport);
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &renderer::Style::default(),
        layout,
        mouse::Cursor::Unavailable,
        &viewport_rect,
    );
    let drawn_quads = extract_drawn_quads(&mut renderer);
    let mut drawn_texts = extract_drawn_texts(&mut renderer);
    let default_bg = crate::theme::KilnPalette::for_mode(app.dark_mode).background;
    scanner.scrollables.sort_by(|a, b| {
        a.bounds
            .y
            .partial_cmp(&b.bounds.y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    drawn_texts.sort_by(|a, b| {
        a.bounds
            .y
            .partial_cmp(&b.bounds.y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // 3. Walk layout + tree and check all invariants
    let mut ctx = WalkCtx {
        tags,
        viewport,
        context_label,
        scrollables: &scanner.scrollables,
        drawn_texts: &drawn_texts,
        drawn_quads: &drawn_quads,
        default_bg,
        interactives: Vec::new(),
        violations: Vec::new(),
        next_scroll_scope: 0,
        hscroll_rects: Vec::new(),
        input_or_editor_rects: Vec::new(),
    };
    for (id_label, count) in &scanner.id_counts {
        if *count > 1 {
            ctx.violations.push(Violation {
                kind: ViolationKind::DuplicateScrollableId,
                context: context_label.to_owned(),
                detail: format!(
                    "duplicate scrollable::Id {id_label} used {count} times in the same view"
                ),
            });
        }
    }
    ctx.walk(layout, Some(&tree), false, false, 0.0, viewport.width, 0, 0);
    ctx.finalize_global_checks();
    if ctx.interactives.is_empty() {
        ctx.violations.push(Violation {
            kind: ViolationKind::BehavioralInvariant,
            context: context_label.to_owned(),
            detail: "tree alignment lost: zero interactive widgets detected in view".to_owned(),
        });
    }
    ctx.violations
}

/// Construct a dense, realistic Kiln Factory snapshot with 15 enrolled repos,
/// 220 queued work items, active merge train with conflict groups & bisect lanes,
/// long repo/change names, active swarms/panes, machines with drift/pause/taints/conditions,
/// Cairn DAGs, and Slurm cluster + jobs.
fn dense_cockpit_snapshot() -> Result<CockpitSnapshot, String> {
    let now_ms = crate::client::unix_now_ms();

    let repos = [
        ("onixresearch/kiln", "kiln"),
        ("onixresearch/kiln-cockpit-gui", "kiln-cockpit-gui"),
        ("onixresearch/onix-core", "onix-core"),
        ("onixresearch/herdr-core", "herdr-core"),
        ("onixresearch/lattice-ci", "lattice-ci"),
        ("onixresearch/aspen-microvm", "aspen-microvm"),
        ("onixresearch/mantle-storage", "mantle-storage"),
        ("onixresearch/cairn-lifecycle", "cairn-lifecycle"),
        ("onixresearch/noble-lang", "noble-lang"),
        ("onixresearch/rsi-lab", "rsi-lab"),
        ("onixresearch/rat-nodegraph", "rat-nodegraph"),
        ("onixresearch/meteorite-ui", "meteorite-ui"),
        ("onixresearch/egglog-verifier", "egglog-verifier"),
        ("onixresearch/nix-factory-infra", "nix-factory-infra"),
        (
            "onixresearch/ultra-long-repository-name-stress-test",
            "ultra-long-repo",
        ),
    ];

    let machines = vec![
        MachineRow {
            name: "aspen1".to_owned(),
            health: "unavailable".to_owned(),
            draining: false,
            cpu_pct: None,
            mem_pct: None,
            gpu_pct: None,
            overloaded: false,
            free_slots: 0,
            cap_slots: 0,
            drift_state: Some("unknown".to_owned()),
            drift_detail: Some("missing machine spec".to_owned()),
            conditions: Vec::new(),
            pause_reason: None,
            taint_count: 0,
        },
        MachineRow {
            name: "britton-desktop-primary-workstation".to_owned(),
            health: "available".to_owned(),
            draining: false,
            cpu_pct: Some(42),
            mem_pct: Some(58),
            gpu_pct: Some(31),
            overloaded: false,
            free_slots: 6,
            cap_slots: 12,
            drift_state: Some("in_sync".to_owned()),
            drift_detail: Some("rev 48fa219c matches main generation 812".to_owned()),
            conditions: vec![
                MachineConditionSummary {
                    kind: "Ready".to_owned(),
                    status: "True".to_owned(),
                    observed_generation: Some(812),
                    reason: String::new(),
                },
                MachineConditionSummary {
                    kind: "MemoryPressure".to_owned(),
                    status: "False".to_owned(),
                    observed_generation: Some(812),
                    reason: String::new(),
                },
                MachineConditionSummary {
                    kind: "DiskPressure".to_owned(),
                    status: "False".to_owned(),
                    observed_generation: Some(812),
                    reason: String::new(),
                },
                MachineConditionSummary {
                    kind: "NixDaemonHealthy".to_owned(),
                    status: "True".to_owned(),
                    observed_generation: Some(812),
                    reason: String::new(),
                },
            ],
            pause_reason: None,
            taint_count: 0,
        },
        MachineRow {
            name: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
            health: "available".to_owned(),
            draining: true,
            cpu_pct: Some(92),
            mem_pct: Some(88),
            gpu_pct: Some(97),
            overloaded: true,
            free_slots: 0,
            cap_slots: 16,
            drift_state: Some("drifted".to_owned()),
            drift_detail: Some(
                "generation 799 != target 812 (pending kernel + cuda-12.6 activation on reboot)"
                    .to_owned(),
            ),
            conditions: vec![
                MachineConditionSummary {
                    kind: "Ready".to_owned(),
                    status: "True".to_owned(),
                    observed_generation: Some(799),
                    reason: String::new(),
                },
                MachineConditionSummary {
                    kind: "Degraded".to_owned(),
                    status: "True".to_owned(),
                    observed_generation: Some(799),
                    reason: "gpu thermal throttling on device 1 (87C)".to_owned(),
                },
                MachineConditionSummary {
                    kind: "NixStorePressure".to_owned(),
                    status: "True".to_owned(),
                    observed_generation: Some(799),
                    reason: "92% store usage — gc scheduled".to_owned(),
                },
                MachineConditionSummary {
                    kind: "SlurmNodeOnline".to_owned(),
                    status: "True".to_owned(),
                    observed_generation: Some(799),
                    reason: String::new(),
                },
                MachineConditionSummary {
                    kind: "HerdrDaemon".to_owned(),
                    status: "True".to_owned(),
                    observed_generation: Some(799),
                    reason: String::new(),
                },
            ],
            pause_reason: Some(
                "operator paused during NixOS 25.05 GPU driver validation window".to_owned(),
            ),
            taint_count: 3,
        },
        MachineRow {
            name: "aspen4-aarch64-builder-node".to_owned(),
            health: "unavailable".to_owned(),
            draining: false,
            cpu_pct: None,
            mem_pct: None,
            gpu_pct: None,
            overloaded: false,
            free_slots: 0,
            cap_slots: 8,
            drift_state: Some("degraded".to_owned()),
            drift_detail: Some("heartbeat missed 94s ago; tailscale peer unreachable".to_owned()),
            conditions: vec![MachineConditionSummary {
                kind: "Ready".to_owned(),
                status: "False".to_owned(),
                observed_generation: Some(805),
                reason: "heartbeat timeout exceeded 60s threshold".to_owned(),
            }],
            pause_reason: Some("auto-paused after 3 consecutive probe failures".to_owned()),
            taint_count: 2,
        },
    ];

    let mut claims = Vec::new();
    let mut claim_meta = BTreeMap::new();
    for i in 0..10usize {
        let (repo, _) = repos
            .get(i % repos.len())
            .copied()
            .unwrap_or(("onixresearch/kiln", "kiln"));
        let id = format!("claim-{i:03}-deadbeefcafebabe");
        let scope =
            format!("{repo} crates/kiln-web-service/src/components/module_{i:02}_subsystem");
        let ttl_offset_ms = match i % 3 {
            0 => 4 * 60 * 1_000,
            1 => 18 * 60 * 1_000,
            _ => 55 * 60 * 1_000,
        };
        let exp = now_ms.saturating_add(ttl_offset_ms);
        claims.push(ClaimRow {
            identity: id.clone(),
            fence: 1900 + i as u64,
            scope,
            holder: format!("antigravity on aspen3, session agy-session-{i:02}"),
            purpose: format!(
                "Implementing deterministic layout verification and property-based fuzzer pass #{i}"
            ),
            expires_ms: Some(exp),
            state: Some("open".to_owned()),
        });
        claim_meta.insert(
            id,
            ClaimItemMeta {
                expires_ms: Some(exp),
                session: Some(format!("agy-session-{:02}", i % 4)),
                tool: Some("antigravity".to_owned()),
                host: Some("aspen3".to_owned()),
            },
        );
    }

    let tokens = vec![
        crate::core::ApiTokenView {
            token_id: "tok_0196f8e2a7b4c9d0e1f2a3b4c5d6e7f8".to_owned(),
            label: "britton-desktop-operator-primary".to_owned(),
            owner: "britton".to_owned(),
            role: "admin".to_owned(),
            allowed_repos: vec![
                "onixresearch/kiln".to_owned(),
                "onixresearch/kiln-cockpit-gui".to_owned(),
                "onixresearch/onix-core".to_owned(),
            ],
            created_ms: now_ms.saturating_sub(86_400_000),
            expires_ms: now_ms.saturating_add(86_400_000 * 30),
            revoked_at_ms: None,
        },
        crate::core::ApiTokenView {
            token_id: "tok_revoked_99112233445566778899".to_owned(),
            label: "old-ci-runner-token".to_owned(),
            owner: "ci-bot".to_owned(),
            role: "operator".to_owned(),
            allowed_repos: vec!["onixresearch/lattice-ci".to_owned()],
            created_ms: now_ms.saturating_sub(86_400_000 * 10),
            expires_ms: now_ms.saturating_add(86_400_000),
            revoked_at_ms: Some(now_ms.saturating_sub(3_600_000)),
        },
    ];

    let mut work = Vec::new();
    let mut work_meta = BTreeMap::new();
    for i in 0..346usize {
        let (repo, slug) = repos
            .get(i % repos.len())
            .copied()
            .unwrap_or(("onixresearch/kiln", "kiln"));
        let title = format!(
            "[{slug}] Fix deterministic reconciliation edge case #{i:03} across multi-host merge train and cairn pipeline"
        );
        let blocked = i % 9 == 0;
        let exhausted = !blocked && i % 7 == 0;
        let interactive = i % 4 != 0;
        let priority = (10 + (i as u64 * 17) % 120).max(1);
        work.push(WorkRow {
            repository: repo.to_owned(),
            title: title.clone(),
            priority,
            interactive,
            blocked,
            ..WorkRow::default()
        });
        let key = work_meta_key(repo, &title);
        work_meta.insert(
            key,
            WorkItemMeta {
                identity: format!("work-{i:04}-abcdef123456"),
                work_id: format!("wrk_{i:04}_0196f8"),
                requested_outcome: Some(format!(
                    "Ensure {slug} passes full cargo test + clippy + layout property suite without regressions"
                )),
                revision: Some(800 + i as u64),
                sources: vec![format!("cairn:{slug}-change-{i:03}"), "github:pr".to_owned()],
                exhausted,
                attempt_count: if exhausted { 3 } else { (i % 3) as u32 },
                budget_attempts: Some(3),
                dispatch_target: if blocked {
                    "blocked".to_owned()
                } else if interactive {
                    "fleet".to_owned()
                } else {
                    "lattice".to_owned()
                },
                deferral_reason: blocked.then(|| "waiting on claim fence #1901".to_owned()),
                permitted_paths: vec![
                    format!("crates/{slug}/src"),
                    "docs/architecture.md".to_owned(),
                ],
                source_kind: "cairn".to_owned(),
                blocked_reasons: if blocked {
                    vec!["dependency cairn-001 incomplete".to_owned()]
                } else {
                    Vec::new()
                },
                has_server_budget: true,
                tenant: Some(if i % 2 == 0 {
                    "britton".to_owned()
                } else {
                    "onix-core-team".to_owned()
                }),
                owner: Some(if i % 3 == 0 {
                    "britton".to_owned()
                } else {
                    "swarm-worker".to_owned()
                }),
            },
        );
    }

    let approvals = vec![
        PrApprovalView {
            approval_id: "apr_0196f8e2a1".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            pull_request_number: 412,
            candidate_id: "cand_abcdef0123456789".to_owned(),
            revision: "a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned(),
            author: "external-contributor-handle".to_owned(),
            status: "pending".to_owned(),
            decided_by: None,
            reason: None,
        },
        PrApprovalView {
            approval_id: "apr_0196f8e2a2".to_owned(),
            repository: "onixresearch/kiln-cockpit-gui".to_owned(),
            pull_request_number: 89,
            candidate_id: "cand_9876543210fedcba".to_owned(),
            revision: "b6b245b611223344556677889900aabbccddeeff".to_owned(),
            author: "britton".to_owned(),
            status: "approved".to_owned(),
            decided_by: Some("britton".to_owned()),
            reason: Some("LGTM after Bombadil pass".to_owned()),
        },
    ];

    let active_entries = vec![
        MergeTrainEntryView {
            position: 1,
            pr_number: 701,
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            head_sha: "1111aaaa2222bbbb3333cccc4444dddd".to_owned(),
            change_id: Some("kxyzmnpqrstu".to_owned()),
            author: "britton".to_owned(),
            reviewed: true,
            status: "testing".to_owned(),
            last_green_ms: now_ms.saturating_sub(25 * 60 * 1_000),
            enqueued_at_ms: now_ms.saturating_sub(15 * 60 * 1_000),
            touched_paths: vec![
                "crates/kiln-fleet/src/api.rs".to_owned(),
                "Cargo.lock".to_owned(),
            ],
            fifo_skips: 0,
        },
        MergeTrainEntryView {
            position: 2,
            pr_number: 702,
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            head_sha: "2222bbbb3333cccc4444dddd5555eeee".to_owned(),
            change_id: Some("mnopqrstuvwx".to_owned()),
            author: "swarm-builder".to_owned(),
            reviewed: true,
            status: "testing".to_owned(),
            last_green_ms: now_ms.saturating_sub(6 * 3_600_000 + 20 * 60 * 1_000),
            enqueued_at_ms: now_ms.saturating_sub(12 * 60 * 1_000),
            touched_paths: vec![
                "crates/kiln-core/src/gating.rs".to_owned(),
                "Cargo.lock".to_owned(),
            ],
            fifo_skips: 0,
        },
    ];

    let mut mq_queue = Vec::new();
    for idx in 0..10usize {
        let pr = 705 + idx as u64;
        mq_queue.push(MergeTrainEntryView {
            position: idx + 1,
            pr_number: pr,
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            head_sha: format!("{pr:08x}abcdef1234567890abcdef12"),
            change_id: Some(format!("chg{pr:04}vwxyz")),
            author: if idx % 2 == 0 {
                "britton".to_owned()
            } else {
                "agent-long-identifier-bot".to_owned()
            },
            reviewed: idx != 4,
            status: "queued".to_owned(),
            last_green_ms: now_ms.saturating_sub(match idx % 4 {
                0 => 15 * 60 * 1_000,
                1 => 6 * 3_600_000 + 30 * 60 * 1_000,
                2 => 7 * 3_600_000 + 45 * 60 * 1_000,
                _ => 9 * 3_600_000,
            }),
            enqueued_at_ms: now_ms.saturating_sub((10 - idx as u64) * 60 * 1_000),
            touched_paths: vec![
                if idx < 3 {
                    "crates/kiln-fleet/src/api.rs".to_owned()
                } else {
                    format!("crates/kiln-module-{idx}/src/lib.rs")
                },
                "Cargo.lock".to_owned(),
            ],
            fifo_skips: if idx == 1 {
                3
            } else if idx == 2 {
                1
            } else {
                0
            },
        });
    }

    let merge_train = MergeTrainStatusView {
        schema_version: 2,
        repository: Some("onixresearch/kiln".to_owned()),
        target_branch: "dev".to_owned(),
        target_base_sha: Some("a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned()),
        paused: false,
        paused_by: None,
        paused_reason: None,
        paused_at_ms: None,
        active_batch_id: Some("batch-0196f8e2-speculative-09".to_owned()),
        active_batch_prs: vec![701, 702],
        active_batch_is_bisect: true,
        active_batch: Some(MergeTrainActiveBatchView {
            batch_id: "batch-0196f8e2-speculative-09".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            base_sha: "a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned(),
            entries: active_entries.clone(),
            planned_at_ms: now_ms.saturating_sub(4 * 60 * 1_000),
            is_bisect_probe: true,
            conflict_iterations: 2,
        }),
        bisect_phase: Some("probing_left".to_owned()),
        bisect_root_batch_id: Some("batch-0196f8e2-root-07".to_owned()),
        bisect: Some(MergeTrainBisectView {
            root_batch_id: "batch-0196f8e2-root-07".to_owned(),
            base_sha: "a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned(),
            phase: MergeTrainBisectPhaseView::ProbingLeft {
                left: active_entries.get(0..1).unwrap_or_default().to_vec(),
                right: active_entries.get(1..2).unwrap_or_default().to_vec(),
            },
            deferred: mq_queue.get(0..1).unwrap_or_default().to_vec(),
        }),
        queue: mq_queue,
        metrics: MergeTrainMetricsView {
            enqueued_total: 142,
            landed_total: 118,
            auto_dequeued_sync_total: 4,
            mechanical_autofix_total: 19,
            logic_kickback_total: 6,
            batch_ci_runs_total: 47,
            bisect_ejected_total: 3,
            interacting_pair_ejected_total: 1,
            target_drift_invalidations_total: 5,
            total_wait_ms: 48 * 60 * 1_000,
            conflict_iterations_total: 23,
            conflict_aware_reorders_total: 11,
        },
        policy: Some(MergeTrainPolicySummaryView {
            grouping_mode: "conflict_aware_disjoint".to_owned(),
            max_batch_size: 4,
            batch_wait_ms: 1_800_000,
            green_window_ms: 28_800_000,
            max_conflict_iterations: 3,
            max_fifo_skips: 3,
            allowlist_rules_count: 2,
            allowlist_rules: vec![
                MergeTrainAllowlistRuleView {
                    matcher: MergeTrainPathMatchRuleView::Exact("Cargo.lock".to_owned()),
                    regenerator_id: "cargo-generate-lockfile".to_owned(),
                },
                MergeTrainAllowlistRuleView {
                    matcher: MergeTrainPathMatchRuleView::Prefix("generated/".to_owned()),
                    regenerator_id: "codegen-sync".to_owned(),
                },
            ],
        }),
        next_batch_preview: Some(MergeTrainNextBatchPreviewView {
            planned_prs: vec![705, 708, 709],
            skipped_prs: vec![
                MergeTrainSkippedPrPreviewView {
                    pr_number: 706,
                    overlapping_paths: vec!["crates/kiln-fleet/src/api.rs".to_owned()],
                    overlapping_prs: vec![705],
                    fifo_skips: 3,
                    is_barrier: true,
                },
                MergeTrainSkippedPrPreviewView {
                    pr_number: 707,
                    overlapping_paths: vec!["crates/kiln-fleet/src/api.rs".to_owned()],
                    overlapping_prs: vec![705],
                    fifo_skips: 1,
                    is_barrier: false,
                },
            ],
            barrier_pr: Some(706),
            wait_remaining_ms: 9 * 60 * 1_000,
            flush_ready: false,
        }),
        recent_events: vec![
            MergeTrainEventView {
                schema_version: 1,
                kind: "bisect_started".to_owned(),
                repository: "onixresearch/kiln".to_owned(),
                target_branch: "dev".to_owned(),
                timestamp_ms: now_ms.saturating_sub(120_000),
                batch_id: Some("batch-0196f8e2-speculative-09".to_owned()),
                pr_numbers: vec![701, 702],
                landed_sha: None,
                base_sha: Some("a735b146".to_owned()),
                conflicts: vec![MergeTrainConflictLocationView {
                    path: "crates/kiln-fleet/src/api.rs".to_owned(),
                    line: Some(412),
                }],
                actor: Some("kiln-merge-train".to_owned()),
                details: Some(
                    "Batch CI failed on integration test; bisecting left/right".to_owned(),
                ),
            },
            MergeTrainEventView {
                schema_version: 1,
                kind: "batch_landed".to_owned(),
                repository: "onixresearch/kiln".to_owned(),
                target_branch: "dev".to_owned(),
                timestamp_ms: now_ms.saturating_sub(600_000),
                batch_id: Some("batch-0196f8e2-speculative-08".to_owned()),
                pr_numbers: vec![698, 699, 700],
                landed_sha: Some("a735b1466dd6d301".to_owned()),
                base_sha: Some("99887766".to_owned()),
                conflicts: Vec::new(),
                actor: Some("britton".to_owned()),
                details: Some("CAS fast-forward succeeded with 0 mechanical retries".to_owned()),
            },
        ],
    };

    let mut attempts = Vec::new();
    let mut panes = Vec::new();
    let mut pane_meta = BTreeMap::new();
    for i in 0..8usize {
        let host = if i < 4 {
            "aspen3-gpu-cluster-node-us-east-01"
        } else {
            "britton-desktop-primary-workstation"
        };
        let pane_id = format!("pane-{i:02}");
        let ws = format!("ws-factory-{}", i / 2);
        let tab = format!("tab-swarm-{}", i % 2);
        let (repo, _) = repos
            .get(i % repos.len())
            .copied()
            .unwrap_or(("onixresearch/kiln", "kiln"));
        panes.push(PaneRow {
            machine: host.to_owned(),
            pane_id: pane_id.clone(),
            command: format!("omp --workspace /home/brittonr/git/{repo}"),
            title: format!("agent-worker-{i:02} · running tests"),
            ..PaneRow::default()
        });
        pane_meta.insert(
            pane_meta_key(host, &pane_id),
            HerdrPaneMeta {
                machine: host.to_owned(),
                pane_id: pane_id.clone(),
                workspace_id: ws.clone(),
                tab_id: tab,
                agent_status: Some(match i % 4 {
                    0 => "blocked".to_owned(),
                    1 => "working".to_owned(),
                    2 => "done".to_owned(),
                    _ => "idle".to_owned(),
                }),
                agent: Some("omp".to_owned()),
                name: Some(format!("swarm-worker-{i:02}-verifier")),
                pane_label: Some(format!("pane-label-{i:02}")),
                cwd: Some(format!("/home/brittonr/git/{repo}")),
                foreground_cwd: Some(format!("/home/brittonr/git/{repo}")),
                focused: i == 0,
                seen: i != 0,
                terminal_title: Some(format!("omp: {repo}")),
                terminal_title_stripped: Some(format!("omp: {repo}")),
                scroll: Some(HerdrScrollMetrics {
                    offset_from_bottom: if i == 1 { 42 } else { 0 },
                    max_offset_from_bottom: 500,
                    viewport_rows: 25,
                }),
                revision: Some(900 + i as u64),
                terminal_id: Some(format!("term-{i:02}")),
            },
        );
        if i < 5 {
            attempts.push(crate::core::AttemptRow {
                attempt_id: format!("att_0196f8_{i:02}"),
                repository: repo.to_owned(),
                phase: if i == 0 {
                    "running".to_owned()
                } else {
                    "verifying".to_owned()
                },
                state: "running".to_owned(),
                machine: host.to_owned(),
                agent_name: format!("swarm-agent-long-name-{i:02}"),
                kind: "coding".to_owned(),
                fence: 1920 + i as u64,
                pane_id: Some(pane_id),
                workspace_id: Some(ws),
            });
        }
    }
    // Add one unlinked active attempt
    attempts.push(crate::core::AttemptRow {
        attempt_id: "att_unlinked_99".to_owned(),
        repository: "onixresearch/ultra-long-repository-name-stress-test".to_owned(),
        phase: "starting".to_owned(),
        state: "running".to_owned(),
        machine: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
        agent_name: "unlinked-orchestrator-worker-99".to_owned(),
        kind: "verify".to_owned(),
        fence: 1999,
        pane_id: None,
        workspace_id: None,
    });

    let projects: Vec<ProjectRecordView> = repos
        .iter()
        .enumerate()
        .map(|(idx, (repo, slug))| ProjectRecordView {
            repository: (*repo).to_owned(),
            project: (*slug).to_owned(),
            checkout: Some(format!("/home/brittonr/git/{repo}")),
            mode: if idx % 4 == 0 {
                "observed".to_owned()
            } else {
                "dispatchable".to_owned()
            },
            source: if idx < 5 {
                "static".to_owned()
            } else {
                "dynamic".to_owned()
            },
            enabled: idx != 13,
            cairn_detected: idx % 3 != 2,
            added_at_ms: now_ms.saturating_sub(idx as u64 * 3_600_000),
        })
        .collect();

    let stages = ["proposal", "design", "tasks", "ready"];
    let mut cairn_changes = Vec::new();
    for i in 0..210usize {
        let (repo, slug) = repos
            .get(i % repos.len())
            .copied()
            .unwrap_or(("onixresearch/kiln", "kiln"));
        let stage = stages.get(i % stages.len()).copied().unwrap_or("ready");
        cairn_changes.push(CairnChangeSummaryView {
            repository: repo.to_owned(),
            change_id: format!("add-{slug}-deterministic-fuzzer-pipeline-{i:03}"),
            stage: stage.to_owned(),
            archived: false,
            has_proposal: true,
            has_design: i % 4 >= 1,
            has_tasks: i % 4 >= 2,
            task_done: if stage == "ready" { 6 } else { (i % 5) as u32 },
            task_total: 6,
            depends_on: if i > 0 && i % 3 == 0 {
                vec![
                    format!("dep-base-{:02}", i - 1),
                    format!("dep-shared-schema-{:02}", i % 3),
                ]
            } else {
                Vec::new()
            },
            summary: format!(
                "Implement end-to-end Cairn lifecycle automation & Bombadil layout invariant verification for {slug}"
            ),
            updated_ms: now_ms.saturating_sub(i as u64 * 60_000),
        });
    }
    for i in 0..200usize {
        let (repo, slug) = repos
            .get(i % repos.len())
            .copied()
            .unwrap_or(("onixresearch/kiln", "kiln"));
        cairn_changes.push(CairnChangeSummaryView {
            repository: repo.to_owned(),
            change_id: format!("archived-{slug}-legacy-wave-{i:03}"),
            stage: "archived".to_owned(),
            archived: true,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 6,
            task_total: 6,
            depends_on: Vec::new(),
            summary: format!("Archived historical Cairn lifecycle change #{i:03} for {slug}"),
            updated_ms: now_ms.saturating_sub((i as u64 + 500) * 60_000),
        });
    }

    let finalizers = vec![
        FinalizerRow {
            attempt: "att_stuck_0196f8a1b2c3".to_owned(),
            phase: "finalizer_stuck".to_owned(),
            pending_count: 3,
            stuck_key: Some("worktree_pruned".to_owned()),
            last_error: Some("worktree lock held by stale pid 41920".to_owned()),
        },
        FinalizerRow {
            attempt: "att_term_0196f8d4e5f6".to_owned(),
            phase: "terminating".to_owned(),
            pending_count: 1,
            stuck_key: None,
            last_error: None,
        },
    ];
    let mut finalizer_pending_keys = BTreeMap::new();
    finalizer_pending_keys.insert(
        "att_stuck_0196f8a1b2c3".to_owned(),
        vec![
            "worktree_pruned".to_owned(),
            "claim_released".to_owned(),
            "herdr_pane_closed".to_owned(),
        ],
    );
    finalizer_pending_keys.insert(
        "att_term_0196f8d4e5f6".to_owned(),
        vec!["artifact_flushed".to_owned()],
    );

    let whoami = CallerWhoamiDto {
        principal: "britton@onix.dev".to_owned(),
        machine: "britton-desktop-primary-workstation".to_owned(),
        user_login: Some("britton@onix.dev".to_owned()),
        token_id: Some("tok_0196f8e2a7b4".to_owned()),
        role: TokenRole::Admin,
        allowed_repos: vec!["*".to_owned()],
        can_mutate_work: true,
        can_write_cairn: true,
        can_manage_projects: true,
        can_control_panes: true,
        is_admin: true,
    };

    let fairness: FairnessStatusDto = serde_json::from_value(serde_json::json!({
        "total_attempt_slots": 36,
        "active_attempts": 22,
        "total_gpu_slots": 8,
        "active_gpu_slots": 5,
        "tenants": [
            { "tenant": "brittonr/kiln-fleet-sandbox", "weight": 2, "active_attempts": 6, "max_active_attempts": 16, "active_gpu_slots": 2, "max_gpu_slots": 4, "queued_work": 1, "dominant_share_pct": 38 },
            { "tenant": "onixcomputer/onix-core", "weight": 1, "active_attempts": 4, "max_active_attempts": 12, "active_gpu_slots": 1, "max_gpu_slots": 2, "queued_work": 105, "dominant_share_pct": 17 },
            { "tenant": "onixresearch/mantle", "weight": 1, "active_attempts": 3, "max_active_attempts": 8, "active_gpu_slots": 1, "max_gpu_slots": 2, "queued_work": 62, "dominant_share_pct": 13 },
            { "tenant": "onixresearch/noble-lang", "weight": 1, "active_attempts": 2, "max_active_attempts": 8, "active_gpu_slots": 1, "max_gpu_slots": 1, "queued_work": 56, "dominant_share_pct": 11 },
            { "tenant": "onixcomputer/onix-modules", "weight": 1, "active_attempts": 2, "max_active_attempts": 8, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 28, "dominant_share_pct": 6 },
            { "tenant": "onixresearch/kiln", "weight": 1, "active_attempts": 2, "max_active_attempts": 8, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 26, "dominant_share_pct": 6 },
            { "tenant": "brittonr/aspen", "weight": 1, "active_attempts": 1, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 23, "dominant_share_pct": 3 },
            { "tenant": "onixresearch/lattice", "weight": 1, "active_attempts": 1, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 22, "dominant_share_pct": 3 },
            { "tenant": "onixresearch/bounded-exec", "weight": 1, "active_attempts": 1, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 5, "dominant_share_pct": 3 },
            { "tenant": "onixresearch/cairn", "weight": 1, "active_attempts": 0, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 4, "dominant_share_pct": 0 },
            { "tenant": "onixresearch/rsi-lab", "weight": 1, "active_attempts": 0, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 11, "dominant_share_pct": 0 },
            { "tenant": "onixresearch/kiln-cockpit-gui", "weight": 1, "active_attempts": 0, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 3, "dominant_share_pct": 0 }
        ]
    }))
    .map_err(|e| format!("fairness fixture json: {e}"))?;

    let presence = vec![
        PresenceEntryDto {
            principal: "alice@onix.dev".to_owned(),
            machine_of_caller: "alice-laptop".to_owned(),
            view: "panes".to_owned(),
            target_machine: Some("aspen3-gpu-cluster-node-us-east-01".to_owned()),
            pane_id: Some("pane-00".to_owned()),
            repository: None,
            change_id: None,
            expires_ms: now_ms.saturating_add(60_000),
        },
        PresenceEntryDto {
            principal: "bob@onix.dev".to_owned(),
            machine_of_caller: "bob-workstation".to_owned(),
            view: "cairn".to_owned(),
            target_machine: None,
            pane_id: None,
            repository: Some("onixresearch/kiln".to_owned()),
            change_id: Some("add-kiln-deterministic-fuzzer-pipeline-00".to_owned()),
            expires_ms: now_ms.saturating_add(60_000),
        },
    ];

    let slurm_status: SlurmClusterStatusDto = serde_json::from_value(serde_json::json!({
        "configured": true,
        "enabled": true,
        "cluster": "aspen-hpc-prod",
        "default_partition": "gpu-h100",
        "allowed_partitions": ["gpu-h100", "batch-cpu", "debug-fast"],
        "active_jobs": 4,
        "max_in_flight": 16,
        "cached_at_ms": now_ms,
        "partitions": [
            { "name": "gpu-h100", "state": "up", "nodes_total": 4, "nodes_idle": 2, "nodes_allocated": 2, "cpus_total": 256, "cpus_idle": 128, "gpus_total": 8, "gpus_idle": 3, "max_time_minutes": 1440 },
            { "name": "batch-cpu", "state": "up", "nodes_total": 8, "nodes_idle": 5, "nodes_allocated": 3, "cpus_total": 512, "cpus_idle": 320, "gpus_total": 0, "gpus_idle": 0, "max_time_minutes": 720 },
            { "name": "debug-fast", "state": "drain", "nodes_total": 2, "nodes_idle": 0, "nodes_allocated": 2, "cpus_total": 64, "cpus_idle": 0, "gpus_total": 0, "gpus_idle": 0, "max_time_minutes": 30 }
        ],
        "jobs": [
            {
                "correlation_id": "slurm-corr-0196f8aabbccdd",
                "external_ref": "slurm:48291",
                "name": "kiln-cairn-dag-verify-onixresearch-kiln",
                "partition": "gpu-h100",
                "state": "RUNNING",
                "phase": "running",
                "cpus": 16,
                "memory_mb": 32768,
                "gpus": 2,
                "elapsed_secs": 420,
                "time_limit_minutes": 120,
                "tenant": "britton"
            },
            {
                "correlation_id": "slurm-corr-0196f8eeff0011",
                "external_ref": "slurm:48292",
                "name": "noble-lang-gpu-lowering-property-sweep",
                "partition": "batch-cpu",
                "state": "PENDING",
                "phase": "pending",
                "cpus": 8,
                "memory_mb": 16384,
                "gpus": 0,
                "elapsed_secs": 0,
                "time_limit_minutes": 60,
                "tenant": "rsi-lab"
            }
        ],
        "error": null
    }))
    .map_err(|e| format!("slurm fixture json: {e}"))?;

    let hc_connections: Vec<HcConnectionProfileDto> = serde_json::from_value(serde_json::json!([
        {
            "id": HC_ALL_CONNECTION_ID,
            "owner": "all",
            "label": "All Fleet Hosts",
            "scope": "all",
            "backend": "herdr",
            "active": true,
            "source": "builtin",
            "created_at_ms": 0
        },
        {
            "id": "hc-britton-local",
            "owner": "britton",
            "label": "britton-desktop-local",
            "scope": "user",
            "backend": "herdr",
            "socket_path": "/run/user/1000/herdr-core/daemon.sock",
            "herdr_machine": "britton-desktop",
            "machine": "britton-desktop-primary-workstation",
            "active": true,
            "source": "dynamic",
            "created_at_ms": now_ms
        },
        {
            "id": "hc-aspen3-gpu",
            "owner": "britton",
            "label": "aspen3-gpu-prod",
            "scope": "user",
            "backend": "herdr",
            "herdr_machine": "aspen3",
            "machine": "aspen3-gpu-cluster-node-us-east-01",
            "active": true,
            "source": "dynamic",
            "created_at_ms": now_ms
        }
    ]))
    .map_err(|e| format!("hc_connections fixture json: {e}"))?;

    Ok(CockpitSnapshot {
        machines,
        claims,
        claim_meta,
        work,
        work_meta,
        work_summary: WorkQueueSummary {
            ready_unclaimed: 148,
            total_ranked: 220,
            total_blocked: 25,
            truncated: true,
        },
        attempts,
        panes,
        pane_meta,
        dispatch_state: "running".to_owned(),
        error: None,
        observed_at_ms: now_ms,
        head_rv: 48_921,
        finalizers,
        finalizer_pending_keys,
        reconcile_plan: Some(ReconcilePlanSummary {
            dry_run: true,
            drift_action_count: 2,
            halted: false,
            halt_reason: None,
            finalizer_action_count: 2,
            terminating_attempts: 2,
            stuck_attempts: 1,
            in_sync_count: 1,
            drifted_count: 1,
            degraded_count: 1,
        }),
        tokens,
        approvals,
        merge_train: Some(merge_train),
        workload_identity: Some(WorkloadIdentityView {
            issuer: "https://kiln.blr.dev/oidc".to_owned(),
            jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
            key_count: 2,
            active_kid: Some("kid-2026-12-ed25519-primary".to_owned()),
        }),
        projects,
        cairn_changes,
        whoami: Some(whoami),
        fairness: Some(fairness),
        presence,
        slurm_status: Some(slurm_status),
        hc_connections,
        hc_connections_rv: 14,
    })
}

fn build_populated_app(tab: CockpitTab) -> Result<CockpitApp, String> {
    let mut modules = CockpitModuleConfig::default();
    modules.enable(CockpitTab::Egglog);
    let (mut app, _) = CockpitApp::new("http://127.0.0.1:8095".to_owned(), modules, tab);
    app.loading = false;
    app.apply_loaded_snapshot(dense_cockpit_snapshot()?);
    app.live_policy = Some(LivePolicyView {
        generation: 17,
        autonomous_reconcile: true,
        auto_remediate: false,
        machine_slot_overrides: BTreeMap::from([(
            "aspen3-gpu-cluster-node-us-east-01".to_owned(),
            12,
        )]),
    });
    app.remediation_preview = Some(RemediationPreview {
        fingerprint: "fp_0196f8e2aabbccddeeff".to_owned(),
        action: "retry_with_clean_nix_store".to_owned(),
        reason: "matched transient nix-eval cache miss signature".to_owned(),
    });
    app.autoscale_decision = Some(AutoscaleDecisionView {
        pool_id: "nix-builders".to_owned(),
        action: "scale_up".to_owned(),
        delta: 2,
        current_workers: 4,
        target_workers: 6,
        reason: "queue depth 148 exceeds target 2/worker under 92% pressure".to_owned(),
    });
    app.egglog_editor = Some(text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW));
    app.egglog_output =
        Some("EQUIVALENT: workflow e-graphs saturated in 3 iterations (0 diffs)".to_owned());
    let _ = app.update(Message::Noop);
    Ok(app)
}

fn attach_headless_rio(app: &mut CockpitApp) -> Result<(), String> {
    let now_ms = crate::client::unix_now_ms();
    let session = HcRioSession::new_headless_http_snapshot(
        "aspen3-gpu-cluster-node-us-east-01",
        "pane-00",
        "hc-aspen3-gpu",
        110,
        25,
        "\x1b[32m✓\x1b[0m cargo test --offline: 73 passed; 0 failed\r\n$ ",
    )?;
    app.rio_session = Some(session);
    app.pane_control = Some(PaneControlStateDto {
        machine: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
        pane_id: "pane-00".to_owned(),
        controller: Some("alice@onix.dev".to_owned()),
        controller_machine: Some("alice-laptop".to_owned()),
        fence: 42,
        expires_ms: Some(now_ms.saturating_add(45_000)),
        observers: vec!["britton@onix.dev".to_owned(), "bob@onix.dev".to_owned()],
        observer_count: 2,
    });
    Ok(())
}

fn attach_cairn_inspector(app: &mut CockpitApp) {
    let repo = "onixresearch/kiln".to_owned();
    let change_id = "add-kiln-deterministic-fuzzer-pipeline-00".to_owned();
    app.cairn_inspected = Some((repo.clone(), change_id.clone(), false));
    app.cairn_detail = Some(CairnChangeDetailView {
        repository: repo.clone(),
        change_id: change_id.clone(),
        stage: "tasks".to_owned(),
        archived: false,
        proposal: "# Proposal\nBuild Bombadil-style layout fuzzer.".to_owned(),
        design: "# Design\nHeadless iced layout + tiny-skia text check.".to_owned(),
        tasks: "- [x] Inspect layout\n- [ ] Fix every overflow".to_owned(),
        proposal_blake3: Some("aaaabbbbccccdddd1111222233334444".to_owned()),
        design_blake3: Some("bbbbccccddddeeee2222333344445555".to_owned()),
        tasks_blake3: Some("ccccddddeeeeffff3333444455556666".to_owned()),
        task_items: vec![
            CairnTaskItemView {
                index: 0,
                done: true,
                text: "Construct dense realistic Kiln Factory snapshot fixture".to_owned(),
            },
            CairnTaskItemView {
                index: 1,
                done: false,
                text: "Verify zero right-edge clipping across 900x700 through 1920x1080".to_owned(),
            },
        ],
        depends_on: vec!["dep-base-00".to_owned(), "dep-schema-01".to_owned()],
        specs: vec!["specs/ui-layout-invariants.md".to_owned()],
    });
    app.cairn_artifact_editor =
        text_editor::Content::with_text("# Proposal\nBuild Bombadil-style layout fuzzer.");
    app.cairn_validation = Some(CairnValidationResultView {
        repository: repo,
        change_id,
        passed: false,
        stage: "tasks".to_owned(),
        errors: vec!["tasks.md has 1 unchecked verification item".to_owned()],
        warnings: vec!["consider adding 900x700 narrow viewport coverage".to_owned()],
        task_done: 1,
        task_total: 2,
    });
}

fn format_violations_report(violations: &[Violation]) -> String {
    let mut unique: BTreeSet<String> = BTreeSet::new();
    let mut lines = Vec::new();
    for v in violations {
        let s = v.to_string();
        if unique.insert(s.clone()) {
            lines.push(s);
        }
    }
    format!(
        "UI Explorer detected {} total violations ({} unique):\n{}",
        violations.len(),
        lines.len(),
        lines.join("\n")
    )
}

#[derive(Clone, Copy)]
struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick(&mut self, len: usize) -> usize {
        if len == 0 {
            return 0;
        }
        (self.next_u64() as usize) % len
    }
}

#[test]
fn exhaustive_sweep_all_views_and_viewports_passes_invariants() -> Result<(), String> {
    let tags = WidgetTags::probe();
    let mut all_violations = Vec::new();
    let all_tabs = [
        CockpitTab::Machines,
        CockpitTab::Claims,
        CockpitTab::Work,
        CockpitTab::MergeQueue,
        CockpitTab::Panes,
        CockpitTab::Cairn,
        CockpitTab::Editor,
        CockpitTab::Egglog,
    ];

    for &tab in &all_tabs {
        for &(w, h) in &VIEWPORTS {
            let vp = Size::new(w, h);
            for &dark in &[false, true] {
                // State A: Dense populated snapshot, baseline forms closed
                let mut app = build_populated_app(tab)?;
                app.dark_mode = dark;
                let ctx = format!(
                    "dense tab={} {}x{} theme={}",
                    tab.as_str(),
                    w as u32,
                    h as u32,
                    if dark { "dark" } else { "light" }
                );
                all_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));

                // State B: Dense snapshot with ALL drawers, banners, forms & inspectors open
                app.modules_drawer_open = true;
                let peer_auth = CallerAuthContext {
                    connected: true,
                    role: TokenRole::Admin,
                    is_peer_operator: true,
                    principal: "britton@onix.dev",
                    machine: "britton-desktop-primary-workstation",
                    allowed_repos: &[],
                };
                app.pending = Some(PendingMutation::PauseMachine {
                    witness: prove_machine_pause(
                        &peer_auth,
                        "aspen3-gpu-cluster-node-us-east-01",
                        &[],
                        &BTreeSet::new(),
                    )
                    .map_err(|b| b.reason())?,
                    reason: "scheduled kernel update".to_owned(),
                });
                app.conflict_banner = Some(ConflictBanner {
                    kind: ConflictKind::FleetCas,
                    title: "CONFLICT 409 · STALE RV".to_owned(),
                    detail: "Resource version 48921 superseded by 48924; reload latest state."
                        .to_owned(),
                    current_rv: Some(48_924),
                    current_blake3: None,
                    holder: None,
                });
                app.notice = Some(
                    "Dispatched dry-run verification across 15 enrolled repositories.".to_owned(),
                );
                app.filter = "kiln".to_owned();
                match tab {
                    CockpitTab::Work => {
                        app.work_show_admit_form = true;
                        app.work_mine_only = true;
                        if let Some(first_work) = app.snapshot.work.first() {
                            app.work_inspected_key =
                                Some(work_meta_key(&first_work.repository, &first_work.title));
                        }
                    }
                    CockpitTab::MergeQueue => {
                        app.mq_show_enqueue_form = true;
                        app.mq_selected_pr = Some(706);
                        app.mq_eject_confirm_open = true;
                    }
                    CockpitTab::Panes => {
                        app.hc_show_register_form = true;
                        attach_headless_rio(&mut app)?;
                    }
                    CockpitTab::Cairn => {
                        app.project_show_enroll_form = true;
                        app.cairn_show_create_form = true;
                        app.slurm_cairn_dag_open = true;
                        attach_cairn_inspector(&mut app);
                    }
                    CockpitTab::Editor => {
                        app.editor_import_open = true;
                        let _ = app.update(Message::EditorSwitchDomain(EditorDomain::Cairn));
                    }
                    _ => {}
                }
                let ctx_open = format!(
                    "dense-open tab={} {}x{} theme={}",
                    tab.as_str(),
                    w as u32,
                    h as u32,
                    if dark { "dark" } else { "light" }
                );
                all_violations.extend(inspect_app_view(&app, vp, &tags, &ctx_open));
            }
        }
    }

    if !all_violations.is_empty() {
        return Err(format_violations_report(&all_violations));
    }
    Ok(())
}

#[test]
fn bombadil_randomized_explorer_multi_seed_1100_steps() -> Result<(), String> {
    let tags = WidgetTags::probe();
    let seeds: [u64; 5] = [
        0xCAFE_BABE_0001,
        0xD1CE_F00D_0002,
        0xB0BB_AD11_0003,
        0x5EED_F00D_0004,
        0xFACE_B00C_0005,
    ];
    let steps_per_seed: usize = 220;
    let mut violations = Vec::new();
    let mut total_steps = 0usize;

    let all_tabs = [
        CockpitTab::Machines,
        CockpitTab::Claims,
        CockpitTab::Work,
        CockpitTab::MergeQueue,
        CockpitTab::Panes,
        CockpitTab::Cairn,
        CockpitTab::Editor,
        CockpitTab::Egglog,
    ];
    let filter_samples = [
        "",
        "kiln",
        "aspen3",
        "no-match-zzz-9999",
        "ultra-long-filter-query-for-stress-testing-horizontal-layout-width",
    ];
    let work_filters = [
        WorkStatusFilter::All,
        WorkStatusFilter::FleetReady,
        WorkStatusFilter::Exhausted,
        WorkStatusFilter::Blocked,
        WorkStatusFilter::Lattice,
    ];
    let mq_filters = [
        MergeQueueFilter::All,
        MergeQueueFilter::InFlight,
        MergeQueueFilter::Queued,
        MergeQueueFilter::Skipped,
        MergeQueueFilter::GreenUnder2h,
    ];
    let cairn_filters = [
        CairnStageFilter::All,
        CairnStageFilter::Proposal,
        CairnStageFilter::Design,
        CairnStageFilter::Tasks,
        CairnStageFilter::Ready,
        CairnStageFilter::Archived,
    ];

    for seed in seeds {
        let mut rng = XorShift64::new(seed);
        let mut app = build_populated_app(CockpitTab::Machines)?;
        let mut viewport = Size::new(1280.0, 800.0);

        for step in 0..steps_per_seed {
            total_steps += 1;
            let action = rng.pick(28);
            match action {
                0 => {
                    // Resize viewport
                    let &(w, h) = VIEWPORTS
                        .get(rng.pick(VIEWPORTS.len()))
                        .unwrap_or(&(1280.0, 800.0));
                    viewport = Size::new(w, h);
                }
                1 => {
                    // Select random tab (ensure enabled)
                    let &t = all_tabs
                        .get(rng.pick(all_tabs.len()))
                        .unwrap_or(&CockpitTab::Machines);
                    if !app.modules.is_enabled(t) {
                        let _ = app.update(Message::ToggleModule(t));
                    }
                    let _ = app.update(Message::SelectTab(t));
                }
                2 => {
                    let _ = app.update(Message::ToggleTheme);
                }
                3 => {
                    let _ = app.update(Message::ToggleModulesDrawer);
                }
                4 => {
                    // Toggle a module & verify min-1 module invariant!
                    let &t = all_tabs
                        .get(rng.pick(all_tabs.len()))
                        .unwrap_or(&CockpitTab::Egglog);
                    let _ = app.update(Message::ToggleModule(t));
                    if app.modules.enabled_tabs().is_empty() {
                        violations.push(Violation {
                            kind: ViolationKind::BehavioralInvariant,
                            context: format!("seed={seed:#x} step={step}"),
                            detail: "module config became empty after ToggleModule".to_owned(),
                        });
                    }
                    if !app.modules.is_enabled(app.tab) {
                        violations.push(Violation {
                            kind: ViolationKind::BehavioralInvariant,
                            context: format!("seed={seed:#x} step={step}"),
                            detail: format!("active tab {:?} is disabled", app.tab),
                        });
                    }
                }
                5 => {
                    let _ = app.update(Message::ResetModulesDefault);
                    let _ = app.update(Message::ToggleModule(CockpitTab::Egglog));
                }
                6 => {
                    let &f = filter_samples
                        .get(rng.pick(filter_samples.len()))
                        .unwrap_or(&"");
                    let _ = app.update(Message::FilterChanged(f.to_owned()));
                }
                7 => {
                    // Request a confirmation modal, inspect it, then press Escape and verify it ALWAYS closes!
                    let peer_auth = CallerAuthContext {
                        connected: true,
                        role: TokenRole::Admin,
                        is_peer_operator: true,
                        principal: "britton@onix.dev",
                        machine: "britton-desktop-primary-workstation",
                        allowed_repos: &[],
                    };
                    if let Ok(witness) = prove_dispatch_toggle(&peer_auth, "running", true) {
                        let _ =
                            app.update(Message::RequestMutation(PendingMutation::DispatchPause {
                                witness,
                            }));
                    }
                    let ctx = format!(
                        "seed={seed:#x} step={step}-modal tab={} {}x{}",
                        app.tab.as_str(),
                        viewport.width as u32,
                        viewport.height as u32
                    );
                    violations.extend(inspect_app_view(&app, viewport, &tags, &ctx));
                    let prev_focused = app.rio_focused;
                    app.rio_focused = false;
                    let _ = app.update(Message::KeyPressed(
                        Key::Named(Named::Escape),
                        Modifiers::empty(),
                    ));
                    app.rio_focused = prev_focused;
                    if app.pending.is_some() {
                        violations.push(Violation {
                            kind: ViolationKind::BehavioralInvariant,
                            context: ctx,
                            detail: "Esc failed to close pending mutation confirmation modal"
                                .to_owned(),
                        });
                    }
                }
                8 => {
                    // Press Esc to dismiss drawer or filter
                    let _ = app.update(Message::KeyPressed(
                        Key::Named(Named::Escape),
                        Modifiers::empty(),
                    ));
                }
                9 => {
                    // Ctrl+Tab cycles enabled modules
                    let _ =
                        app.update(Message::KeyPressed(Key::Named(Named::Tab), Modifiers::CTRL));
                }
                10 => {
                    // Work queue filters & forms
                    let &wf = work_filters
                        .get(rng.pick(work_filters.len()))
                        .unwrap_or(&WorkStatusFilter::All);
                    let _ = app.update(Message::SetWorkStatusFilter(wf));
                    let _ = app.update(Message::CycleWorkSortMode);
                    let _ = app.update(Message::ToggleWorkMineOnly);
                }
                11 => {
                    let _ = app.update(Message::ToggleWorkAdmitForm);
                    // Submit malformed work admit form (must not panic)
                    let _ = app.update(Message::WorkAdmitPriorityChanged("999999".to_owned()));
                    let _ = app.update(Message::SubmitWorkAdmit);
                }
                12 => {
                    if let Some(w) = app
                        .snapshot
                        .work
                        .get(rng.pick(app.snapshot.work.len().min(10)))
                    {
                        let key = work_meta_key(&w.repository, &w.title);
                        let _ = app.update(Message::ToggleInspectWork(key));
                    }
                }
                13 => {
                    // Merge queue filters, enqueue form, eject confirm
                    let &mf = mq_filters
                        .get(rng.pick(mq_filters.len()))
                        .unwrap_or(&MergeQueueFilter::All);
                    let _ = app.update(Message::SetMergeQueueFilter(mf));
                    let _ = app.update(Message::SelectMergeQueuePr(Some(706)));
                }
                14 => {
                    let _ = app.update(Message::ToggleMergeQueueEnqueueForm);
                    // Malformed enqueue input
                    let _ = app.update(Message::MergeQueueEnqueuePrChanged(
                        "not-a-number".to_owned(),
                    ));
                    let _ = app.update(Message::SubmitMergeQueueEnqueue);
                }
                15 => {
                    if app.mq_eject_confirm_open {
                        let _ = app.update(Message::CloseMergeQueueEjectConfirm);
                    } else {
                        let _ = app.update(Message::OpenMergeQueueEjectConfirm(701));
                    }
                }
                16 => {
                    // Panes: hc register form & headless Rio session
                    let _ = app.update(Message::ToggleHcRegisterForm);
                    if app.rio_session.is_none() {
                        attach_headless_rio(&mut app)?;
                    } else {
                        let _ = app.update(Message::DetachRio);
                    }
                }
                17 => {
                    // Cairn forms, filters, inspector, Slurm DAG panel
                    let &cf = cairn_filters
                        .get(rng.pick(cairn_filters.len()))
                        .unwrap_or(&CairnStageFilter::All);
                    let _ = app.update(Message::SetCairnStageFilter(cf));
                    let _ = app.update(Message::ToggleProjectEnrollForm);
                    let _ = app.update(Message::ToggleCairnCreateForm);
                }
                18 => {
                    let _ = app.update(Message::ToggleSlurmCairnDagPanel);
                    if app.cairn_inspected.is_none() {
                        attach_cairn_inspector(&mut app);
                    } else {
                        let _ = app.update(Message::CloseCairnInspector);
                    }
                }
                19 => {
                    // Cycle Cairn artifact tabs
                    let tab_choice = match rng.pick(3) {
                        0 => CairnArtifactTab::Proposal,
                        1 => CairnArtifactTab::Design,
                        _ => CairnArtifactTab::Tasks,
                    };
                    let _ = app.update(Message::SelectCairnArtifactTab(tab_choice));
                }
                20 => {
                    // Visual editor operations
                    let dom = if rng.pick(2) == 0 {
                        EditorDomain::Lattice
                    } else {
                        EditorDomain::Cairn
                    };
                    let _ = app.update(Message::EditorSwitchDomain(dom));
                    let node_kind = match dom {
                        EditorDomain::Lattice => EditorNodeKind::Lattice(LatticeNodeKind::Test),
                        EditorDomain::Cairn => EditorNodeKind::Cairn(CairnNodeKind::Task),
                    };
                    let _ = app.update(Message::EditorAddNode(node_kind));
                    let _ = app.update(Message::EditorAutoLayout);
                    let _ = app.update(Message::EditorToggleLayoutDirection);
                    let _ = app.update(Message::EditorUndo);
                    let _ = app.update(Message::EditorRedo);
                }
                21 => {
                    let _ = app.update(Message::EditorToggleImportBox);
                    let _ = app.update(Message::EditorImportDraftChanged(
                        "{not-valid-json".to_owned(),
                    ));
                    let _ = app.update(Message::EditorApplyImportJson);
                }
                22 => {
                    // Egglog offline check & sample loading
                    let sample = if rng.pick(2) == 0 {
                        SAMPLE_EGGLOG_WORKFLOW
                    } else {
                        SAMPLE_EGGLOG_MERGE
                    };
                    let _ = app.update(Message::LoadEgglogSample(sample));
                    let _ = app.update(Message::RunEgglogOffline);
                }
                23 => {
                    // Apply real incremental watch delta batches (claim, machine_scheduling,
                    // machine_drift, bookmark, 410 resync, out-of-order RV) + gauge tick!
                    let next_rv = app.last_watch_rv.saturating_add(1);
                    let ep_gen = app.endpoint_gen;
                    let batch = match rng.pick(5) {
                        0 => WatchPollBatch {
                            head_rv: next_rv,
                            bookmark_rv: next_rv,
                            events: vec![WatchEventFrame {
                                rv: next_rv,
                                kind: "bookmark".to_owned(),
                                resource: "bookmark".to_owned(),
                                key: "bookmark".to_owned(),
                                payload_json: None,
                            }],
                            resync_required: false,
                        },
                        1 => WatchPollBatch {
                            head_rv: next_rv,
                            bookmark_rv: next_rv,
                            events: vec![WatchEventFrame {
                                rv: next_rv,
                                kind: "added".to_owned(),
                                resource: "claim".to_owned(),
                                key: format!("fuzz_claim_{next_rv:054x}"),
                                payload_json: Some(format!(
                                    r#"{{"identity":"fuzz_claim_{next_rv:054x}","scope":{{"target":{{"repository":"onixresearch/kiln"}},"path":{{"path":"crates/kiln-fleet"}}}},"holder":{{"tool":"omp","host":"aspen3","session":"fuzz-sess"}},"purpose":"fuzz delta {next_rv}","fence":{next_rv},"expires_ms":1900000000000,"state":"open"}}"#
                                )),
                            }],
                            resync_required: false,
                        },
                        2 => WatchPollBatch {
                            head_rv: next_rv,
                            bookmark_rv: next_rv,
                            events: vec![WatchEventFrame {
                                rv: next_rv,
                                kind: "modified".to_owned(),
                                resource: "machine_scheduling".to_owned(),
                                key: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
                                payload_json: Some(if step.is_multiple_of(2) {
                                    r#"{"Paused":{"reason":"fuzz maintenance","since_ms":1,"drain_deadline_ms":2}}"#.to_owned()
                                } else {
                                    "\"Active\"".to_owned()
                                }),
                            }],
                            resync_required: false,
                        },
                        3 => WatchPollBatch {
                            head_rv: next_rv,
                            bookmark_rv: next_rv,
                            events: vec![WatchEventFrame {
                                rv: next_rv,
                                kind: "modified".to_owned(),
                                resource: "machine_drift".to_owned(),
                                key: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
                                payload_json: Some(
                                    r#"{"machine":"aspen3-gpu-cluster-node-us-east-01","status":{"conditions":[{"kind":"ready","status":"true","observed_generation":1,"reason":"ok"}]},"drift":{"state":"in_sync"}}"#
                                        .to_owned(),
                                ),
                            }],
                            resync_required: false,
                        },
                        _ => WatchPollBatch {
                            head_rv: 0,
                            bookmark_rv: 0,
                            events: Vec::new(),
                            resync_required: true,
                        },
                    };
                    let _ = app.update(Message::WatchChecked(
                        ep_gen,
                        WatchStepOutcome::Batch(batch),
                    ));
                    app.loading = false;
                    app.gauges.step(crate::core::TARGET_FRAME_SECS);
                }
                24 => {
                    // Simulate 409 conflict & dismissal
                    let ep_gen = app.endpoint_gen;
                    let _ = app.update(Message::MutationFinished(
                        ep_gen,
                        Err(MutationError::Conflict(ConflictBanner {
                            kind: ConflictKind::FleetCas,
                            title: "CONFLICT 409".to_owned(),
                            detail: "CAS revision mismatch during randomized step".to_owned(),
                            current_rv: Some(48_925),
                            current_blake3: None,
                            holder: None,
                        })),
                    ));
                    let _ = app.update(Message::DismissConflict);
                }
                25 => {
                    // Simulate successful mutation outcome notice & dismissal
                    let ep_gen = app.endpoint_gen;
                    let _ = app.update(Message::MutationFinished(
                        ep_gen,
                        Ok(MutationOutcome {
                            message: "Action completed cleanly.".to_owned(),
                            live_policy: None,
                            autoscale_decision: None,
                            cairn_validation: None,
                            slurm_cairn_dag_wave: None,
                            registered_hc_connection: None,
                            removed_hc_connection_id: None,
                        }),
                    ));
                    app.loading = false;
                }
                26 => {
                    // Machines: cycle compute scale provider + malformed slurm form
                    let provider = match rng.pick(5) {
                        0 => AutoscaleProviderKind::MicroVmPool,
                        1 => AutoscaleProviderKind::Slurm,
                        2 => AutoscaleProviderKind::CloudApi,
                        3 => AutoscaleProviderKind::BareMetalWake,
                        _ => AutoscaleProviderKind::DryRun,
                    };
                    let _ = app.update(Message::SelectComputeScaleProvider(provider));
                    let _ = app.update(Message::SlurmCpusChanged("0".to_owned()));
                    let _ = app.update(Message::SubmitSlurmJobForm);
                }
                _ => {
                    // Malformed finalizer reason cannot mint a witness (compile-time & runtime fail-closed).
                    let _ = app.update(Message::FinalizerReasonChanged("   ".to_owned()));
                    let auth = app.caller_auth_context();
                    if prove_finalizer_force_clear(
                        &auth,
                        "att_stuck_0196f8a1b2c3",
                        "finalizer_stuck",
                        &["worktree_pruned"],
                        "worktree_pruned",
                        "   ",
                    )
                    .is_ok()
                    {
                        violations.push(Violation {
                            kind: ViolationKind::BehavioralInvariant,
                            context: format!("seed={seed:#x} step={step}"),
                            detail: "blank finalizer reason minted a VerifiedFinalizerForceClear"
                                .to_owned(),
                        });
                    }
                    let _ = app.update(Message::DismissNotice);
                }
            }

            let ctx = format!(
                "seed={seed:#x} step={step} action={action} tab={} {}x{}",
                app.tab.as_str(),
                viewport.width as u32,
                viewport.height as u32
            );
            violations.extend(inspect_app_view(&app, viewport, &tags, &ctx));
        }

        // Verify all 8 modules remain valid in registry
        if COCKPIT_MODULES.len() != 8 {
            return Err("unexpected COCKPIT_MODULES count".to_owned());
        }
    }

    assert!(total_steps >= 1_000);
    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }
    Ok(())
}

#[test]
fn empty_readonly_paused_and_wave_receipt_edge_states_pass_invariants() -> Result<(), String> {
    let tags = WidgetTags::probe();
    let mut violations = Vec::new();
    let all_tabs = [
        CockpitTab::Machines,
        CockpitTab::Claims,
        CockpitTab::Work,
        CockpitTab::MergeQueue,
        CockpitTab::Panes,
        CockpitTab::Cairn,
        CockpitTab::Editor,
        CockpitTab::Egglog,
    ];
    let edge_viewports = [Size::new(900.0, 700.0), Size::new(1280.0, 800.0)];

    // 1. Empty / disconnected / paused dispatch snapshot across all 8 views
    for &tab in &all_tabs {
        let mut modules = CockpitModuleConfig::default();
        modules.enable(CockpitTab::Egglog);
        let (mut app, _) = CockpitApp::new("https://kiln.blr.dev".to_owned(), modules, tab);
        app.loading = false;
        app.snapshot.dispatch_state = "paused".to_owned();
        app.snapshot.error = Some(
            "coordinator unreachable at https://kiln.blr.dev: connection timed out after 5000ms"
                .to_owned(),
        );
        for &vp in &edge_viewports {
            let ctx = format!(
                "empty-paused tab={} {}x{}",
                tab.as_str(),
                vp.width as u32,
                vp.height as u32
            );
            violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
        }
    }

    // 2. Read-only caller role + paused merge train + PairProbeSecond bisect + Slurm Cairn DAG wave receipt
    let mut app = build_populated_app(CockpitTab::Machines)?;
    app.snapshot.whoami = Some(CallerWhoamiDto {
        principal: "readonly-auditor@onix.dev".to_owned(),
        machine: "audit-laptop".to_owned(),
        user_login: Some("readonly-auditor@onix.dev".to_owned()),
        token_id: Some("tok_readonly_001".to_owned()),
        role: TokenRole::ReadOnly,
        allowed_repos: vec!["onixresearch/kiln".to_owned()],
        can_mutate_work: false,
        can_write_cairn: false,
        can_manage_projects: false,
        can_control_panes: false,
        is_admin: false,
    });
    if let Some(mt) = app.snapshot.merge_train.as_mut() {
        mt.paused = true;
        mt.paused_by = Some("britton@onix.dev".to_owned());
        mt.paused_reason =
            Some("holding merge train while investigating flaky integration runner".to_owned());
        if let Some(first_entry) = mt.queue.first().cloned()
            && let Some(second_entry) = mt.queue.get(1).cloned()
            && let Some(bisect) = mt.bisect.as_mut()
        {
            bisect.phase = MergeTrainBisectPhaseView::PairProbeSecond {
                first: first_entry,
                first_landed_sha: "abcdef1234567890".to_owned(),
                first_completed_at_ms: app.snapshot.observed_at_ms.saturating_sub(30_000),
                first_conflict_iterations: 1,
                second: second_entry,
            };
        }
    }
    app.slurm_cairn_dag_open = true;
    let wave_resp: kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse =
        serde_json::from_value(serde_json::json!({
            "wave_id": "wave-0196f8-dryrun-01",
            "repository": "onixresearch/kiln",
            "agent_kind": "omp",
            "partition": "gpu-h100",
            "dry_run": true,
            "submitted_count": 2,
            "skipped_count": 1,
            "nodes": [
                {
                    "change_id": "add-kiln-deterministic-fuzzer-pipeline-00",
                    "stage": "ready",
                    "slurm_job_id": "slurm:55001",
                    "dependency_expr": null,
                    "depends_on": [],
                    "skipped_reason": null
                },
                {
                    "change_id": "add-kiln-cockpit-gui-deterministic-fuzzer-pipeline-01",
                    "stage": "tasks",
                    "slurm_job_id": null,
                    "dependency_expr": "afterok:55001",
                    "depends_on": ["add-kiln-deterministic-fuzzer-pipeline-00"],
                    "skipped_reason": null
                },
                {
                    "change_id": "archived-legacy-cairn-migration-02",
                    "stage": "proposal",
                    "slurm_job_id": null,
                    "dependency_expr": null,
                    "depends_on": [],
                    "skipped_reason": "proposal incomplete"
                }
            ]
        }))
        .map_err(|e| format!("wave receipt fixture json: {e}"))?;
    app.slurm_cairn_dag_form.last_wave = Some(wave_resp);

    for &tab in &all_tabs {
        let _ = app.update(Message::SelectTab(tab));
        for &vp in &edge_viewports {
            let ctx = format!(
                "readonly-edge tab={} {}x{}",
                tab.as_str(),
                vp.width as u32,
                vp.height as u32
            );
            violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
        }
    }

    // 3. Behavioral invariant: Esc priority chain (pending -> modules drawer -> filter)
    //    and min-1 enabled module enforcement.
    let _ = app.update(Message::SelectTab(CockpitTab::Machines));
    let peer_auth = CallerAuthContext {
        connected: true,
        role: TokenRole::Admin,
        is_peer_operator: true,
        principal: "britton@onix.dev",
        machine: "britton-desktop-primary-workstation",
        allowed_repos: &[],
    };
    app.pending = Some(PendingMutation::DispatchPause {
        witness: prove_dispatch_toggle(&peer_auth, "running", true).map_err(|b| b.reason())?,
    });
    app.modules_drawer_open = true;
    app.filter = "aspen3".to_owned();

    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    if app.pending.is_some() || !app.modules_drawer_open || app.filter.is_empty() {
        return Err("Esc #1 should close pending mutation only".to_owned());
    }
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    if app.modules_drawer_open || app.filter.is_empty() {
        return Err("Esc #2 should close modules drawer only".to_owned());
    }
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    if !app.filter.is_empty() {
        return Err("Esc #3 should clear filter".to_owned());
    }

    // Attempt to disable every module — last remaining module must stay enabled.
    for &tab in &all_tabs {
        let _ = app.update(Message::ToggleModule(tab));
    }
    if app.modules.enabled_tabs().len() != 1 {
        return Err(format!(
            "expected exactly 1 remaining enabled module, got {}",
            app.modules.enabled_tabs().len()
        ));
    }
    if !app.modules.is_enabled(app.tab) {
        return Err("active tab fell out of enabled modules".to_owned());
    }

    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }
    Ok(())
}

#[test]
fn live_scale_zero_gpu_and_pinned_confirm_bar_invariants() -> Result<(), String> {
    let tags = WidgetTags::probe();
    let mut violations = Vec::new();
    let vp = Size::new(1100.0, 760.0);

    // 1. Zero-GPU cluster fairness strip must wrap cleanly and NOT spam "GPU 0/" on every tenant
    let mut app = build_populated_app(CockpitTab::Work)?;
    if let Some(fair) = app.snapshot.fairness.as_mut() {
        fair.total_gpu_slots = 0;
        fair.active_gpu_slots = 0;
        for t in &mut fair.tenants {
            t.active_gpu_slots = 0;
        }
    }
    violations.extend(inspect_app_view(
        &app,
        vp,
        &tags,
        "live-scale-zero-gpu-work",
    ));

    let texts = {
        let mut renderer = new_test_renderer();
        let theme = app.theme();
        let element = app.view();
        let mut tree = Tree::new(&element);
        let node = element
            .as_widget()
            .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, vp));
        let layout = Layout::new(&node);
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            layout,
            mouse::Cursor::Unavailable,
            &Rectangle::with_size(vp),
        );
        extract_drawn_texts(&mut renderer)
    };
    if texts.iter().any(|t| t.content.contains("GPU 0/")) {
        violations.push(Violation {
            kind: ViolationKind::BehavioralInvariant,
            context: "live-scale-zero-gpu-work".to_owned(),
            detail: "fairness tenant pill still renders 'GPU 0/' when cluster has 0 GPU slots"
                .to_owned(),
        });
    }

    // 2. Pinned confirmation modal must render visible above the fold on every tab
    app.tab = CockpitTab::Cairn;
    let peer_auth = CallerAuthContext {
        connected: true,
        role: TokenRole::Admin,
        is_peer_operator: true,
        principal: "britton@onix.dev",
        machine: "britton-desktop-primary-workstation",
        allowed_repos: &[],
    };
    app.pending = Some(PendingMutation::CairnPromote {
        witness: prove_cairn_promote(
            &peer_auth,
            &CairnPromoteInput {
                repository: "onixresearch/kiln",
                change_id: "add-kiln-deterministic-fuzzer-pipeline-000",
                project_has_checkout: true,
                is_dispatchable: true,
                archived: false,
                validation_passed: true,
                task_done: 1,
                task_total: 4,
                priority: 75,
                budget_attempts: 3,
            },
        )
        .map_err(|b| b.reason())?,
        interactive: true,
        permitted_paths: Vec::new(),
    });
    violations.extend(inspect_app_view(
        &app,
        vp,
        &tags,
        "live-scale-pinned-confirm-cairn",
    ));
    let confirm_texts = {
        let mut confirm_renderer = new_test_renderer();
        let confirm_theme = app.theme();
        let confirm_el = app.view();
        let mut confirm_tree = Tree::new(&confirm_el);
        let confirm_node = confirm_el.as_widget().layout(
            &mut confirm_tree,
            &confirm_renderer,
            &Limits::new(Size::ZERO, vp),
        );
        let confirm_layout = Layout::new(&confirm_node);
        confirm_el.as_widget().draw(
            &confirm_tree,
            &mut confirm_renderer,
            &confirm_theme,
            &renderer::Style::default(),
            confirm_layout,
            mouse::Cursor::Unavailable,
            &Rectangle::with_size(vp),
        );
        extract_drawn_texts(&mut confirm_renderer)
    };
    let confirm_visible = confirm_texts.iter().any(|t| {
        t.content.contains("CONFIRM")
            && t.bounds.y >= 0.0
            && t.bounds.y + t.bounds.height <= vp.height
    });
    if !confirm_visible {
        violations.push(Violation {
            kind: ViolationKind::BehavioralInvariant,
            context: "live-scale-pinned-confirm-cairn".to_owned(),
            detail: "CONFIRM action banner is not visible inside viewport height".to_owned(),
        });
    }

    // 3. Cairn stage filter transitions & bounded widget count across 410 changes (210 active + 200 archived)
    let _ = app.update(Message::SetCairnStageFilter(CairnStageFilter::All));
    violations.extend(inspect_app_view(&app, vp, &tags, "live-scale-cairn-all"));
    let _ = app.update(Message::SetCairnStageFilter(CairnStageFilter::Archived));
    violations.extend(inspect_app_view(
        &app,
        vp,
        &tags,
        "live-scale-cairn-archived",
    ));

    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }
    Ok(())
}

// ============================================================================
// Pure-Rust Headless PNG Rasterizer & Live-Data Visual Audit Harness
// ============================================================================

struct RgbaCanvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl RgbaCanvas {
    fn new(width: usize, height: usize, bg: iced::Color) -> Self {
        let [r, g, b, _a] = bg.into_rgba8();
        let mut pixels = vec![0u8; width.saturating_mul(height).saturating_mul(4)];
        for chunk in pixels.chunks_exact_mut(4) {
            if let [pr, pg, pb, pa] = chunk {
                *pr = r;
                *pg = g;
                *pb = b;
                *pa = 255;
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn blend_pixel(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, alpha: f32) {
        if x < 0 || y < 0 || alpha <= 0.001 {
            return;
        }
        let ux = x as usize;
        let uy = y as usize;
        if ux >= self.width || uy >= self.height {
            return;
        }
        let idx = (uy.saturating_mul(self.width).saturating_add(ux)).saturating_mul(4);
        let a = alpha.clamp(0.0, 1.0);
        let inv = 1.0 - a;
        if let Some(dst) = self.pixels.get_mut(idx..idx + 4)
            && let [dr, dg, db, da] = dst
        {
            *dr = (f32::from(r) * a + f32::from(*dr) * inv).round() as u8;
            *dg = (f32::from(g) * a + f32::from(*dg) * inv).round() as u8;
            *db = (f32::from(b) * a + f32::from(*db) * inv).round() as u8;
            *da = 255;
        }
    }

    fn fill_rect(&mut self, rect: Rectangle, clip: Rectangle, color: iced::Color) {
        let Some(visible) = rect.intersection(&clip) else {
            return;
        };
        let [r, g, b, _] = color.into_rgba8();
        let alpha = color.a;
        if alpha <= 0.001 {
            return;
        }
        let x0 = (visible.x.floor() as i32).max(0) as usize;
        let y0 = (visible.y.floor() as i32).max(0) as usize;
        let x1 = ((visible.x + visible.width).ceil() as i32).clamp(0, self.width as i32) as usize;
        let y1 = ((visible.y + visible.height).ceil() as i32).clamp(0, self.height as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        if alpha >= 0.999 {
            let px = [r, g, b, 255];
            for y in y0..y1 {
                let row_start = (y * self.width + x0) * 4;
                let row_end = (y * self.width + x1) * 4;
                if let Some(row_slice) = self.pixels.get_mut(row_start..row_end) {
                    for chunk in row_slice.chunks_exact_mut(4) {
                        chunk.copy_from_slice(&px);
                    }
                }
            }
        } else {
            for y in y0..y1 {
                for x in x0..x1 {
                    self.blend_pixel(x as i32, y as i32, r, g, b, alpha);
                }
            }
        }
    }

    fn stroke_rect(&mut self, rect: Rectangle, clip: Rectangle, width: f32, color: iced::Color) {
        if width <= 0.0 || color.a <= 0.001 || rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let w = width.max(1.0);
        self.fill_rect(
            Rectangle::new(rect.position(), Size::new(rect.width, w)),
            clip,
            color,
        );
        self.fill_rect(
            Rectangle::new(
                Point::new(rect.x, (rect.y + rect.height - w).max(rect.y)),
                Size::new(rect.width, w),
            ),
            clip,
            color,
        );
        self.fill_rect(
            Rectangle::new(rect.position(), Size::new(w, rect.height)),
            clip,
            color,
        );
        self.fill_rect(
            Rectangle::new(
                Point::new((rect.x + rect.width - w).max(rect.x), rect.y),
                Size::new(w, rect.height),
            ),
            clip,
            color,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_cosmic_buffer(
        &mut self,
        font_system: &mut iced::advanced::graphics::text::cosmic_text::FontSystem,
        swash: &mut iced::advanced::graphics::text::cosmic_text::SwashCache,
        buffer: &iced::advanced::graphics::text::cosmic_text::Buffer,
        bounds: Rectangle,
        color: iced::Color,
        horizontal_alignment: iced::alignment::Horizontal,
        vertical_alignment: iced::alignment::Vertical,
        clip: Rectangle,
        transformation: iced::Transformation,
    ) {
        use iced::advanced::graphics::text::cosmic_text::SwashContent;

        let bounds = bounds * transformation;
        let x = match horizontal_alignment {
            iced::alignment::Horizontal::Left => bounds.x,
            iced::alignment::Horizontal::Center => bounds.x - bounds.width * 0.5,
            iced::alignment::Horizontal::Right => bounds.x - bounds.width,
        };
        let y = match vertical_alignment {
            iced::alignment::Vertical::Top => bounds.y,
            iced::alignment::Vertical::Center => bounds.y - bounds.height * 0.5,
            iced::alignment::Vertical::Bottom => bounds.y - bounds.height,
        };
        let scale = transformation.scale_factor();
        let clip_x0 = clip.x.floor() as i32;
        let clip_y0 = clip.y.floor() as i32;
        let clip_x1 = (clip.x + clip.width).ceil() as i32;
        let clip_y1 = (clip.y + clip.height).ceil() as i32;

        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let physical = glyph.physical((x, y), scale);
                let Some(image) = swash.get_image_uncached(font_system, physical.cache_key) else {
                    continue;
                };
                let w = image.placement.width as usize;
                let h = image.placement.height as usize;
                if w == 0 || h == 0 {
                    continue;
                }
                let gx = physical.x + image.placement.left;
                let gy = physical.y - image.placement.top + (run.line_y * scale).round() as i32;

                let base_color = glyph.color_opt.map_or(color, |c| {
                    let [r, g, b, a] = c.as_rgba();
                    iced::Color::from_rgba8(r, g, b, f32::from(a) / 255.0)
                });
                let [cr, cg, cb, _] = base_color.into_rgba8();

                match image.content {
                    SwashContent::Mask => {
                        for row_idx in 0..h {
                            let py = gy + row_idx as i32;
                            if py < clip_y0 || py >= clip_y1 {
                                continue;
                            }
                            for col_idx in 0..w {
                                let px = gx + col_idx as i32;
                                if px < clip_x0 || px >= clip_x1 {
                                    continue;
                                }
                                if let Some(&cov) = image.data.get(row_idx * w + col_idx)
                                    && cov > 0
                                {
                                    let a = (f32::from(cov) / 255.0) * base_color.a;
                                    self.blend_pixel(px, py, cr, cg, cb, a);
                                }
                            }
                        }
                    }
                    SwashContent::Color => {
                        for row_idx in 0..h {
                            let py = gy + row_idx as i32;
                            if py < clip_y0 || py >= clip_y1 {
                                continue;
                            }
                            for col_idx in 0..w {
                                let px = gx + col_idx as i32;
                                if px < clip_x0 || px >= clip_x1 {
                                    continue;
                                }
                                let off = (row_idx * w + col_idx) * 4;
                                if let Some(&[r, g, b, a_byte]) = image.data.get(off..off + 4)
                                    && a_byte > 0
                                {
                                    let a = (f32::from(a_byte) / 255.0) * base_color.a;
                                    self.blend_pixel(px, py, r, g, b, a);
                                }
                            }
                        }
                    }
                    SwashContent::SubpixelMask => {}
                }
            }
        }
    }

    fn encode_png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(self.height * (1 + self.width * 4));
        for y in 0..self.height {
            raw.push(0u8); // PNG filter None
            let start = y * self.width * 4;
            let end = start + self.width * 4;
            if let Some(row_slice) = self.pixels.get(start..end) {
                raw.extend_from_slice(row_slice);
            }
        }

        let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
        zlib.push(0x78);
        zlib.push(0x01);
        let mut offset = 0usize;
        while offset < raw.len() {
            let chunk_len = (raw.len() - offset).min(65535);
            let is_final = offset + chunk_len >= raw.len();
            zlib.push(u8::from(is_final));
            let len_u16 = chunk_len as u16;
            let nlen_u16 = !len_u16;
            zlib.extend_from_slice(&len_u16.to_le_bytes());
            zlib.extend_from_slice(&nlen_u16.to_le_bytes());
            if let Some(slice) = raw.get(offset..offset + chunk_len) {
                zlib.extend_from_slice(slice);
            }
            offset += chunk_len;
        }
        let mut s1: u32 = 1;
        let mut s2: u32 = 0;
        for &byte in &raw {
            s1 = (s1 + u32::from(byte)) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        let adler = (s2 << 16) | s1;
        zlib.extend_from_slice(&adler.to_be_bytes());

        let mut png = Vec::with_capacity(zlib.len() + 64);
        png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&(self.width as u32).to_be_bytes());
        ihdr.extend_from_slice(&(self.height as u32).to_be_bytes());
        ihdr.push(8);
        ihdr.push(6);
        ihdr.push(0);
        ihdr.push(0);
        ihdr.push(0);
        push_png_chunk(&mut png, *b"IHDR", &ihdr);
        push_png_chunk(&mut png, *b"IDAT", &zlib);
        push_png_chunk(&mut png, *b"IEND", &[]);
        png
    }
}

fn png_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn push_png_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(&tag);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&png_crc32(&crc_buf).to_be_bytes());
}

fn background_to_color(bg: &iced::Background) -> iced::Color {
    match bg {
        iced::Background::Color(c) => *c,
        iced::Background::Gradient(g) => match g {
            iced::Gradient::Linear(lin) => lin
                .stops
                .iter()
                .flatten()
                .next()
                .map_or(iced::Color::TRANSPARENT, |s| s.color),
        },
    }
}

struct WorkspaceScrollSnap {
    rel_y: f32,
    snapped: bool,
}

impl Operation<()> for WorkspaceScrollSnap {
    fn container(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        operate_on_children: &mut dyn FnMut(&mut dyn Operation<()>),
    ) {
        operate_on_children(self);
    }

    fn scrollable(
        &mut self,
        state: &mut dyn Scrollable,
        _id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
    ) {
        if !self.snapped && bounds.x >= 200.0 && content_bounds.height > bounds.height + 1.0 {
            state.snap_to(iced::widget::scrollable::RelativeOffset {
                x: 0.0,
                y: self.rel_y,
            });
            self.snapped = true;
        }
    }

    fn focusable(&mut self, _state: &mut dyn Focusable, _id: Option<&Id>) {}

    fn text_input(&mut self, _state: &mut dyn TextInput, _id: Option<&Id>) {}

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

fn render_app_to_png(
    app: &CockpitApp,
    viewport: Size,
    path: &std::path::Path,
) -> Result<(), String> {
    render_app_to_png_scrolled(app, viewport, 0.0, path)
}

fn render_app_to_png_scrolled(
    app: &CockpitApp,
    viewport: Size,
    scroll_rel_y: f32,
    path: &std::path::Path,
) -> Result<(), String> {
    use iced::advanced::graphics::text::{Cache as TextCache, cache, cosmic_text, font_system};

    let mut renderer = new_test_renderer();
    let theme = app.theme();
    let palette = crate::theme::KilnPalette::for_mode(app.dark_mode);
    let element = app.view();
    let mut tree = Tree::new(&element);
    let limits = Limits::new(Size::ZERO, viewport);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = Layout::new(&node);

    if scroll_rel_y > 0.0 {
        let mut snap = WorkspaceScrollSnap {
            rel_y: scroll_rel_y.clamp(0.0, 1.0),
            snapped: false,
        };
        element
            .as_widget()
            .operate(&mut tree, layout, &renderer, &mut snap);
    }

    let viewport_rect = Rectangle::with_size(viewport);
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &renderer::Style::default(),
        layout,
        mouse::Cursor::Unavailable,
        &viewport_rect,
    );

    let width = viewport.width.round().max(1.0) as usize;
    let height = viewport.height.round().max(1.0) as usize;
    let mut canvas = RgbaCanvas::new(width, height, palette.background);
    let mut swash = cosmic_text::SwashCache::new();
    let mut text_cache = TextCache::new();

    for layer in tiny_skia_layers(&mut renderer) {
        let Some(layer_clip) = layer.bounds.intersection(&viewport_rect) else {
            continue;
        };

        for (quad, bg) in &layer.quads {
            let color = background_to_color(bg);
            canvas.fill_rect(quad.bounds, layer_clip, color);
            if quad.border.width > 0.0 {
                canvas.stroke_rect(
                    quad.bounds,
                    layer_clip,
                    quad.border.width,
                    quad.border.color,
                );
            }
        }

        for item in &layer.primitives {
            let tx = item.transformation();
            let Some(prim_clip) = (item.clip_bounds() * tx).intersection(&layer_clip) else {
                continue;
            };
            for prim in item.as_slice() {
                let bounds = prim.visible_bounds() * tx;
                let tint = iced::Color::from_rgba(
                    palette.primary.r,
                    palette.primary.g,
                    palette.primary.b,
                    0.16,
                );
                canvas.fill_rect(bounds, prim_clip, tint);
                canvas.stroke_rect(bounds, prim_clip, 1.0, palette.border);
            }
        }

        let Ok(mut fs_guard) = font_system().write() else {
            return Err("failed to lock cosmic_text font_system".to_owned());
        };
        let fs = fs_guard.raw();

        for item in &layer.text {
            let item_tx = item.transformation();
            let item_clip = item.clip_bounds() * item_tx;
            for txt in item.as_slice() {
                match txt {
                    GraphicsText::Paragraph {
                        paragraph,
                        position,
                        color,
                        clip_bounds,
                        transformation,
                    } => {
                        let Some(para) = paragraph.upgrade() else {
                            continue;
                        };
                        let tx = *transformation * item_tx;
                        let Some(clip) = (*clip_bounds * tx)
                            .intersection(&item_clip)
                            .and_then(|c| c.intersection(&layer_clip))
                        else {
                            continue;
                        };
                        canvas.draw_cosmic_buffer(
                            fs,
                            &mut swash,
                            para.buffer(),
                            Rectangle::new(*position, paragraph.min_bounds),
                            *color,
                            paragraph.horizontal_alignment,
                            paragraph.vertical_alignment,
                            clip,
                            tx,
                        );
                    }
                    GraphicsText::Editor {
                        editor,
                        position,
                        color,
                        clip_bounds,
                        transformation,
                    } => {
                        let Some(ed) = editor.upgrade() else {
                            continue;
                        };
                        let tx = *transformation * item_tx;
                        let Some(clip) = (*clip_bounds * tx)
                            .intersection(&item_clip)
                            .and_then(|c| c.intersection(&layer_clip))
                        else {
                            continue;
                        };
                        canvas.draw_cosmic_buffer(
                            fs,
                            &mut swash,
                            ed.buffer(),
                            Rectangle::new(*position, editor.bounds),
                            *color,
                            iced::alignment::Horizontal::Left,
                            iced::alignment::Vertical::Top,
                            clip,
                            tx,
                        );
                    }
                    GraphicsText::Cached {
                        content,
                        bounds,
                        color,
                        size,
                        line_height,
                        font,
                        horizontal_alignment,
                        vertical_alignment,
                        shaping,
                        clip_bounds,
                    } => {
                        let Some(clip) = (*clip_bounds * item_tx)
                            .intersection(&item_clip)
                            .and_then(|c| c.intersection(&layer_clip))
                        else {
                            continue;
                        };
                        let key = cache::Key {
                            bounds: bounds.size(),
                            content,
                            font: *font,
                            size: f32::from(*size),
                            line_height: f32::from(*line_height),
                            shaping: *shaping,
                        };
                        let (_, entry) = text_cache.allocate(fs, key);
                        canvas.draw_cosmic_buffer(
                            fs,
                            &mut swash,
                            &entry.buffer,
                            Rectangle {
                                width: entry.min_bounds.width,
                                height: entry.min_bounds.height,
                                ..*bounds
                            },
                            *color,
                            *horizontal_alignment,
                            *vertical_alignment,
                            clip,
                            item_tx,
                        );
                    }
                    GraphicsText::Raw { .. } => {}
                }
            }
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    let bytes = canvas.encode_png();
    std::fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

#[test]
#[ignore = "live-data visual audit against http://127.0.0.1:8095; run with --ignored --nocapture"]
fn capture_live_audit_screenshots() -> Result<(), String> {
    let out_dir_str =
        std::env::var("KILN_GUI_AUDIT_DIR").unwrap_or_else(|_| "/tmp/kiln-gui-audit".to_owned());
    let out_dir = std::path::PathBuf::from(&out_dir_str);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("create audit dir {}: {e}", out_dir.display()))?;

    let base_url = "http://127.0.0.1:8095";
    let snapshot = crate::client::fetch_snapshot_for_connection(base_url, HC_ALL_CONNECTION_ID);
    let fairness_tenants = snapshot.fairness.as_ref().map_or(0, |f| f.tenants.len());
    let slurm_parts = snapshot
        .slurm_status
        .as_ref()
        .map_or(0, |s| s.partitions.len());
    let slurm_jobs = snapshot.slurm_status.as_ref().map_or(0, |s| s.jobs.len());

    println!(
        "LIVE SNAPSHOT: machines={} claims={} work={} fairness_tenants={} projects={} cairn_changes={} panes={} attempts={} slurm_parts={} slurm_jobs={} merge_train={} error={:?}",
        snapshot.machines.len(),
        snapshot.claims.len(),
        snapshot.work.len(),
        fairness_tenants,
        snapshot.projects.len(),
        snapshot.cairn_changes.len(),
        snapshot.panes.len(),
        snapshot.attempts.len(),
        slurm_parts,
        slurm_jobs,
        snapshot.merge_train.is_some(),
        snapshot.error,
    );

    let live_cairn_detail = snapshot
        .cairn_changes
        .iter()
        .find(|chg| !chg.archived)
        .or_else(|| snapshot.cairn_changes.first())
        .and_then(|chg| {
            crate::client::fetch_cairn_detail(
                base_url,
                &chg.repository,
                &chg.change_id,
                chg.archived,
            )
            .ok()
            .map(|detail| {
                (
                    chg.repository.clone(),
                    chg.change_id.clone(),
                    chg.archived,
                    detail,
                )
            })
        });

    let live_archived = crate::client::fetch_archived_cairn_changes(base_url).unwrap_or_default();
    let dense_fallback = dense_cockpit_snapshot()?;
    println!(
        "LIVE EXTRA: tokens={} approvals={} mq_queue={} live_archived={}",
        snapshot.tokens.len(),
        snapshot.approvals.len(),
        snapshot.merge_train.as_ref().map_or(0, |mt| mt.queue.len()),
        live_archived.len(),
    );

    let tags = WidgetTags::probe();
    let mut live_violations = Vec::new();

    let make_live_app = |tab: CockpitTab, dark: bool| -> CockpitApp {
        let mut modules = CockpitModuleConfig::default();
        modules.enable(CockpitTab::Egglog);
        let (mut app, _) = CockpitApp::new(base_url.to_owned(), modules, tab);
        app.loading = false;
        app.dark_mode = dark;
        app.snapshot = snapshot.clone();
        app.last_watch_rv = app.snapshot.head_rv;
        app.gauges.set_targets(&app.snapshot.machines);
        app.egglog_editor = Some(text_editor::Content::with_text(SAMPLE_EGGLOG_WORKFLOW));
        let _ = app.update(Message::Noop);
        app
    };

    let all_tabs = [
        CockpitTab::Machines,
        CockpitTab::Claims,
        CockpitTab::Work,
        CockpitTab::MergeQueue,
        CockpitTab::Panes,
        CockpitTab::Cairn,
        CockpitTab::Editor,
        CockpitTab::Egglog,
    ];

    // A. Narrow 800x600 across ALL 8 views (dark + paper)
    let narrow_vp = Size::new(800.0, 600.0);
    for &tab in &all_tabs {
        for &dark in &[true, false] {
            let app = make_live_app(tab, dark);
            let theme_name = if dark { "dark" } else { "paper" };
            let ctx = format!("p1-narrow tab={} 800x600 theme={theme_name}", tab.as_str());
            live_violations.extend(inspect_app_view(&app, narrow_vp, &tags, &ctx));
            render_app_to_png(
                &app,
                narrow_vp,
                &out_dir.join(format!(
                    "p1_narrow_800x600_{}_{theme_name}.png",
                    tab.as_str()
                )),
            )?;
        }
    }

    // B. Scrolled lower-half & every form/drawer audit (dark + paper) at 1100px width
    for &dark in &[true, false] {
        let theme_name = if dark { "dark" } else { "paper" };

        // B1. Machines lower half (live + populated Slurm jobs, Reconcile Plan, Remediate Plan, Compute Scale Plan, Finalizers)
        {
            let mut app = make_live_app(CockpitTab::Machines, dark);
            app.live_policy = Some(LivePolicyView {
                generation: 19,
                autonomous_reconcile: true,
                auto_remediate: false,
                machine_slot_overrides: BTreeMap::from([("aspen3".to_owned(), 12)]),
            });
            app.remediation_preview = Some(RemediationPreview {
                fingerprint: "fp_0196f8e2aabbccddeeff".to_owned(),
                action: "enqueue_repair_work".to_owned(),
                reason: "matched transient nix-eval cache miss signature".to_owned(),
            });
            app.autoscale_decision = Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "scale_up".to_owned(),
                delta: 2,
                current_workers: 4,
                target_workers: 6,
                reason: "queue depth 346 exceeds target under high load".to_owned(),
            });
            if app
                .snapshot
                .slurm_status
                .as_ref()
                .is_none_or(|s| s.jobs.is_empty())
            {
                if let (Some(live_slurm), Some(dense_slurm)) = (
                    app.snapshot.slurm_status.as_mut(),
                    dense_fallback.slurm_status.as_ref(),
                ) {
                    live_slurm.jobs = dense_slurm.jobs.clone();
                    live_slurm.active_jobs = live_slurm.jobs.len();
                } else {
                    app.snapshot.slurm_status = dense_fallback.slurm_status.clone();
                }
            }
            if app.snapshot.finalizers.is_empty() {
                app.snapshot.finalizers = dense_fallback.finalizers.clone();
                app.snapshot.finalizer_pending_keys = dense_fallback.finalizer_pending_keys.clone();
            }
            let vp = Size::new(1100.0, 2300.0);
            let ctx = format!("p1-lower machines_populated theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            render_app_to_png(
                &app,
                vp,
                &out_dir.join(format!("p1_machines_lower_{theme_name}.png")),
            )?;
        }

        // B2. Claims lower half: Renew Session bar + live claims + API Tokens panel
        {
            let mut app = make_live_app(CockpitTab::Claims, dark);
            if app.snapshot.tokens.is_empty() {
                app.snapshot.tokens = dense_fallback.tokens.clone();
            }
            let vp = Size::new(1100.0, 1800.0);
            let ctx = format!("p1-lower claims_tokens theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            render_app_to_png_scrolled(
                &app,
                vp,
                1.0,
                &out_dir.join(format!("p1_claims_lower_{theme_name}.png")),
            )?;
        }

        // B3. Merge Queue lower half: Enqueue PR drawer + Full Queue Table + PR Inspector + Eject Confirm + Recent Events
        {
            let mut app = make_live_app(CockpitTab::MergeQueue, dark);
            if app
                .snapshot
                .merge_train
                .as_ref()
                .is_none_or(|mt| mt.queue.is_empty())
            {
                app.snapshot.merge_train = dense_fallback.merge_train.clone();
            }
            app.mq_show_enqueue_form = true;
            app.mq_selected_pr = app
                .snapshot
                .merge_train
                .as_ref()
                .and_then(|mt| mt.queue.first().map(|e| e.pr_number))
                .or(Some(706));
            app.mq_eject_confirm_open = true;
            let vp = Size::new(1100.0, 2300.0);
            let ctx = format!("p1-lower merge_queue_full theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            render_app_to_png(
                &app,
                vp,
                &out_dir.join(format!("p1_mq_lower_full_{theme_name}.png")),
            )?;
        }

        // B4. Cairn lower half: (a) Create Cairn Change form + Dynamic Projects SHOW ALL 14 + Enroll form
        {
            let mut app = make_live_app(CockpitTab::Cairn, dark);
            app.cairn_show_create_form = true;
            app.project_show_enroll_form = true;
            app.projects_show_all = true;
            let vp_top = Size::new(1100.0, 1200.0);
            let ctx_top = format!("p1-lower cairn_create theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp_top, &tags, &ctx_top));
            render_app_to_png(
                &app,
                vp_top,
                &out_dir.join(format!("p1_cairn_create_{theme_name}.png")),
            )?;

            let vp_bot = Size::new(1100.0, 1800.0);
            let ctx_bot = format!("p1-lower cairn_projects_enroll theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp_bot, &tags, &ctx_bot));
            render_app_to_png_scrolled(
                &app,
                vp_bot,
                1.0,
                &out_dir.join(format!("p1_cairn_projects_enroll_{theme_name}.png")),
            )?;
        }

        // B5. Cairn Inspector + Promote form + Validation + Slurm Launch
        {
            let mut app = make_live_app(CockpitTab::Cairn, dark);
            if let Some((repo, chg_id, archived, detail)) = &live_cairn_detail {
                app.cairn_inspected = Some((repo.clone(), chg_id.clone(), *archived));
                app.cairn_artifact_editor = text_editor::Content::with_text(&detail.proposal);
                app.cairn_detail = Some(detail.clone());
                app.cairn_validation = Some(CairnValidationResultView {
                    repository: repo.clone(),
                    change_id: chg_id.clone(),
                    passed: false,
                    stage: detail.stage.clone(),
                    errors: vec!["tasks.md has unchecked verification item".to_owned()],
                    warnings: vec!["missing rollback note in design.md".to_owned()],
                    task_done: 2,
                    task_total: 4,
                });
            } else {
                attach_cairn_inspector(&mut app);
            }
            let vp = Size::new(1100.0, 2000.0);
            let ctx = format!("p1-lower cairn_promote_inspector theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            render_app_to_png(
                &app,
                vp,
                &out_dir.join(format!("p1_cairn_promote_inspector_{theme_name}.png")),
            )?;
        }

        // B6. Cairn Archived changes view
        {
            let mut app = make_live_app(CockpitTab::Cairn, dark);
            let _ = app.update(Message::SetCairnStageFilter(CairnStageFilter::Archived));
            let archived_feed = if live_archived.is_empty() {
                dense_fallback
                    .cairn_changes
                    .iter()
                    .filter(|c| c.archived)
                    .cloned()
                    .collect()
            } else {
                live_archived.clone()
            };
            let _ = app.update(Message::CairnArchivedLoaded(
                app.endpoint_gen,
                Ok(archived_feed),
            ));
            let vp = Size::new(1100.0, 1200.0);
            let ctx = format!("p1-lower cairn_archived theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            render_app_to_png(
                &app,
                vp,
                &out_dir.join(format!("p1_cairn_archived_{theme_name}.png")),
            )?;
        }

        // B7. Work lower half: Admit Work form + Pagination footer + Populated PR Contributor Approvals panel
        {
            let mut app = make_live_app(CockpitTab::Work, dark);
            app.work_show_admit_form = true;
            if app.snapshot.approvals.is_empty() {
                app.snapshot.approvals = dense_fallback.approvals.clone();
            }
            let vp_top = Size::new(1100.0, 1000.0);
            let ctx_top = format!("p1-lower work_admit theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp_top, &tags, &ctx_top));
            render_app_to_png(
                &app,
                vp_top,
                &out_dir.join(format!("p1_work_admit_{theme_name}.png")),
            )?;

            let vp_bot = Size::new(1100.0, 1200.0);
            let ctx_bot = format!("p1-lower work_pagination_approvals theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp_bot, &tags, &ctx_bot));
            render_app_to_png_scrolled(
                &app,
                vp_bot,
                1.0,
                &out_dir.join(format!("p1_work_lower_{theme_name}.png")),
            )?;
        }

        // B8. Panes lower half: + CONNECT HC drawer + Nudge bar + Rio Terminal + Takeover controls
        {
            let mut app = make_live_app(CockpitTab::Panes, dark);
            app.hc_show_register_form = true;
            attach_headless_rio(&mut app)?;
            let vp = Size::new(1100.0, 2100.0);
            let ctx = format!("p1-lower panes_rio_hc theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            render_app_to_png_scrolled(
                &app,
                vp,
                1.0,
                &out_dir.join(format!("p1_panes_lower_rio_hc_{theme_name}.png")),
            )?;
        }

        // B9. Visual Editor: CAIRN PACKAGE + LOAD CAIRN PROJECT + Diagnostics + MD/JSON/NCL Export preview
        {
            let mut app = make_live_app(CockpitTab::Editor, dark);
            let _ = app.update(Message::EditorSwitchDomain(EditorDomain::Cairn));
            if let Some(repo) = app
                .snapshot
                .projects
                .first()
                .map(|pr| pr.repository.clone())
                .or_else(|| {
                    app.snapshot
                        .cairn_changes
                        .first()
                        .map(|ch| ch.repository.clone())
                })
            {
                let _ = app.update(Message::EditorLoadCairnProject(repo));
            }
            let _ = app.update(Message::EditorSetExportFormat(
                crate::graph_editor::ExportFormat::Markdown,
            ));
            app.editor_import_open = true;
            let vp = Size::new(1100.0, 1500.0);
            let ctx = format!("p1-lower editor_cairn_md theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            render_app_to_png(
                &app,
                vp,
                &out_dir.join(format!("p1_editor_cairn_md_{theme_name}.png")),
            )?;

            let _ = app.update(Message::EditorSetExportFormat(
                crate::graph_editor::ExportFormat::Json,
            ));
            render_app_to_png_scrolled(
                &app,
                vp,
                1.0,
                &out_dir.join(format!("p1_editor_cairn_json_{theme_name}.png")),
            )?;

            let _ = app.update(Message::EditorSwitchDomain(EditorDomain::Lattice));
            let _ = app.update(Message::EditorSetExportFormat(
                crate::graph_editor::ExportFormat::Nickel,
            ));
            let ctx_ncl = format!("p1-lower editor_lattice_ncl theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx_ncl));
            render_app_to_png_scrolled(
                &app,
                vp,
                1.0,
                &out_dir.join(format!("p1_editor_lattice_ncl_{theme_name}.png")),
            )?;
        }

        // B10. Egglog: Proof Receipt panel (PASS + FAIL)
        {
            let mut app = make_live_app(CockpitTab::Egglog, dark);
            let _ = app.update(Message::RunEgglogOffline);
            let vp = Size::new(1100.0, 1050.0);
            let ctx_pass = format!("p1-lower egglog_pass theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx_pass));
            render_app_to_png(
                &app,
                vp,
                &out_dir.join(format!("p1_egglog_pass_{theme_name}.png")),
            )?;

            app.egglog_output = Some(
                "FAILED: counterexample found — merge conflict between branch-a and branch-b on rule `gate_eval`\n  expected: Equivalent\n  actual: Divergent(2 nodes)"
                    .to_owned(),
            );
            let ctx_fail = format!("p1-lower egglog_fail theme={theme_name}");
            live_violations.extend(inspect_app_view(&app, vp, &tags, &ctx_fail));
            render_app_to_png(
                &app,
                vp,
                &out_dir.join(format!("p1_egglog_fail_{theme_name}.png")),
            )?;
        }
    }

    println!(
        "LIVE INVARIANT REPORT ({} total violations):\n{}",
        live_violations.len(),
        format_violations_report(&live_violations)
    );
    if !live_violations.is_empty() {
        return Err(format_violations_report(&live_violations));
    }
    Ok(())
}

#[test]
fn flow_row_click_hit_testing_fires_messages_for_wrapped_buttons_on_lines_2_and_3()
-> Result<(), String> {
    use iced::advanced::Clipboard;
    use iced::advanced::Shell;
    use iced::advanced::clipboard::Kind as ClipboardKind;
    use iced::event::Event;

    struct NullClipboard;
    impl Clipboard for NullClipboard {
        fn read(&self, _kind: ClipboardKind) -> Option<String> {
            None
        }
        fn write(&mut self, _kind: ClipboardKind, _contents: String) {}
    }

    // Build 12 buttons inside a 260px-wide FlowRow so they wrap cleanly across 3+ lines.
    let items: Vec<Element<'_, usize>> = (0..12usize)
        .map(|idx| {
            button(
                text(format!("CHIP-{idx:02}"))
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5, 10])
            .on_press(idx)
            .into()
        })
        .collect();

    let mut flow: Element<'_, usize> = crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into();
    let renderer = new_test_renderer();
    let mut tree = Tree::new(&flow);
    let vp = Size::new(260.0, 400.0);
    let node = flow
        .as_widget()
        .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, vp));
    let layout = Layout::new(&node);
    let child_bounds: Vec<Rectangle> = layout.children().map(|c| c.bounds()).collect();
    if child_bounds.len() != 12 {
        return Err(format!(
            "expected 12 FlowRow children, got {}",
            child_bounds.len()
        ));
    }

    // Group children by distinct wrapped line Y coordinate.
    let mut line_ys: Vec<f32> = Vec::new();
    for b in &child_bounds {
        if !line_ys.iter().any(|&y| (y - b.y).abs() < 1.0) {
            line_ys.push(b.y);
        }
    }
    if line_ys.len() < 3 {
        return Err(format!(
            "expected FlowRow to wrap across >= 3 lines at 260px, got {} lines ({line_ys:?})",
            line_ys.len()
        ));
    }

    let line2_idx = child_bounds
        .iter()
        .position(|b| (b.y - line_ys.get(1).copied().unwrap_or(0.0)).abs() < 1.0)
        .ok_or_else(|| "missing line 2 child".to_owned())?;
    let line3_idx = child_bounds
        .iter()
        .position(|b| (b.y - line_ys.get(2).copied().unwrap_or(0.0)).abs() < 1.0)
        .ok_or_else(|| "missing line 3 child".to_owned())?;

    let viewport_rect = Rectangle::new(Point::ORIGIN, vp);
    let mut clipboard = NullClipboard;

    for target_idx in [line2_idx, line3_idx] {
        let Some(rect) = child_bounds.get(target_idx).copied() else {
            return Err("missing target rect".to_owned());
        };
        let click_pt = Point::new(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
        let cursor = mouse::Cursor::Available(click_pt);
        let mut published: Vec<usize> = Vec::new();
        let mut shell = Shell::new(&mut published);

        let _ = flow.as_widget_mut().on_event(
            &mut tree,
            Event::Mouse(mouse::Event::CursorMoved { position: click_pt }),
            layout,
            cursor,
            &renderer,
            &mut clipboard,
            &mut shell,
            &viewport_rect,
        );
        let _ = flow.as_widget_mut().on_event(
            &mut tree,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            layout,
            cursor,
            &renderer,
            &mut clipboard,
            &mut shell,
            &viewport_rect,
        );
        let _ = flow.as_widget_mut().on_event(
            &mut tree,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            layout,
            cursor,
            &renderer,
            &mut clipboard,
            &mut shell,
            &viewport_rect,
        );
        if published != vec![target_idx] {
            return Err(format!(
                "clicking FlowRow child #{target_idx} at {click_pt:?} (bounds={rect:?}) published {published:?}, expected [{target_idx}]"
            ));
        }
    }
    Ok(())
}

#[test]
fn round3_runtime_invariants_cairn_lazy_archive_machines_drift_slots_and_editor_contrast()
-> Result<(), String> {
    // 1. Cairn lazy archived loading caches across active-only snapshots and clears on endpoint switch.
    let mut app = build_populated_app(CockpitTab::Cairn)?;
    app.snapshot.cairn_changes.retain(|c| !c.archived);
    assert!(!app.cairn_archived_loaded);
    assert!(!app.cairn_archived_loading);

    let _ = app.update(Message::SetCairnStageFilter(CairnStageFilter::Archived));
    assert!(app.cairn_archived_loading);

    let archived_item = CairnChangeSummaryView {
        repository: "onixresearch/kiln".to_owned(),
        change_id: "archived-change-01".to_owned(),
        stage: "archived".to_owned(),
        archived: true,
        ..CairnChangeSummaryView::default()
    };
    let _ = app.update(Message::CairnArchivedLoaded(
        app.endpoint_gen,
        Ok(vec![archived_item.clone()]),
    ));
    assert!(app.cairn_archived_loaded);
    assert!(!app.cairn_archived_loading);
    assert!(
        app.snapshot
            .cairn_changes
            .iter()
            .any(|c| c.change_id == "archived-change-01" && c.archived)
    );

    // Subsequent active-only snapshot preserves cached archived items!
    let mut active_only_snap = app.snapshot.clone();
    active_only_snap.cairn_changes.retain(|c| !c.archived);
    let _ = app.update(Message::SnapshotLoaded(
        app.endpoint_gen,
        Box::new(active_only_snap),
    ));
    assert!(
        app.snapshot
            .cairn_changes
            .iter()
            .any(|c| c.change_id == "archived-change-01" && c.archived)
    );

    // Endpoint switch clears archived cache cleanly.
    let _ = app.update(Message::SwitchEndpoint("https://kiln.blr.dev".to_owned()));
    assert!(!app.cairn_archived_loaded);
    assert!(app.cairn_archived_changes.is_empty());

    // 2. Machines view: bare "UNKNOWN" drift badge is replaced by "DRIFT: UNKNOWN",
    //    and unavailable 0/0 host disables slot adjustments.
    let mut mach_app = build_populated_app(CockpitTab::Machines)?;
    mach_app.snapshot.machines = vec![MachineRow {
        name: "aspen1".to_owned(),
        health: "unavailable".to_owned(),
        draining: false,
        free_slots: 0,
        cap_slots: 0,
        drift_state: Some("unknown".to_owned()),
        drift_detail: Some("missing machine spec".to_owned()),
        ..MachineRow::default()
    }];
    let vp = Size::new(1100.0, 760.0);
    let mut renderer = new_test_renderer();
    let theme = mach_app.theme();
    let element = mach_app.view();
    let mut tree = Tree::new(&element);
    let node = element
        .as_widget()
        .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, vp));
    let layout = Layout::new(&node);
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &renderer::Style::default(),
        layout,
        mouse::Cursor::Unavailable,
        &Rectangle::new(Point::ORIGIN, vp),
    );
    let texts = extract_drawn_texts(&mut renderer);
    assert!(
        texts.iter().any(|t| t.content.trim() == "DRIFT: UNKNOWN"),
        "expected DRIFT: UNKNOWN badge"
    );
    assert!(
        !texts.iter().any(|t| t.content.trim() == "UNKNOWN"),
        "bare UNKNOWN badge must not appear"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.content.contains("SLOTS 0/0 (UNCONFIGURED)")),
        "expected unconfigured slot indicator for unavailable 0/0 host"
    );

    // 3. Editor dark & paper canvas badge contrast meets WCAG AA (>= 4.5:1) for every accent!
    for dark in [false, true] {
        let p = crate::theme::KilnPalette::for_mode(dark);
        let accents = [
            p.warning,
            p.info,
            p.success,
            p.primary,
            crate::theme::BRAND_RED,
        ];
        for bg in accents {
            let fg = crate::views::editor::contrasting_ink(bg);
            let ratio = contrast_ratio(fg, bg);
            if ratio < 4.5 {
                return Err(format!(
                    "editor badge contrast too low ({ratio:.2}:1) in dark={dark} for bg={bg:?} fg={fg:?}"
                ));
            }
        }
    }

    // 4. Editor timeout clearing sets timeout_ms = 0 instead of sticking on old value.
    let mut ed_app = build_populated_app(CockpitTab::Editor)?;
    let _ = ed_app.update(Message::EditorSelectedTimeoutChanged(String::new()));
    if let Some(nid) = ed_app.graph_editor.selected_node() {
        assert_eq!(ed_app.graph_editor.meta(nid).map(|m| m.timeout_ms), Some(0));
    }

    Ok(())
}

#[test]
fn pass1_narrow_800x600_and_lower_half_forms_drawers_pass_invariants() -> Result<(), String> {
    let tags = WidgetTags::probe();
    let mut violations = Vec::new();
    let all_tabs = [
        CockpitTab::Machines,
        CockpitTab::Claims,
        CockpitTab::Work,
        CockpitTab::MergeQueue,
        CockpitTab::Panes,
        CockpitTab::Cairn,
        CockpitTab::Editor,
        CockpitTab::Egglog,
    ];
    let check_viewports = [
        Size::new(800.0, 600.0),
        Size::new(800.0, 2200.0),
        Size::new(1100.0, 2300.0),
    ];

    for &tab in &all_tabs {
        for &dark in &[false, true] {
            let theme_name = if dark { "dark" } else { "paper" };
            let mut app = build_populated_app(tab)?;
            app.dark_mode = dark;
            app.modules_drawer_open = true;

            match tab {
                CockpitTab::Machines => {
                    // Dense app already populates slurm_status (with jobs), reconcile_plan,
                    // remediation_preview, autoscale_decision, live_policy, workload_identity, finalizers.
                }
                CockpitTab::Claims => {
                    app.claim_renew_session_input =
                        "01a22d92-ae72-70c8-ad91-28a001425d56".to_owned();
                }
                CockpitTab::Work => {
                    app.work_show_admit_form = true;
                    if let Some(first_work) = app.snapshot.work.first() {
                        app.work_inspected_key =
                            Some(work_meta_key(&first_work.repository, &first_work.title));
                    }
                }
                CockpitTab::MergeQueue => {
                    app.mq_show_enqueue_form = true;
                    app.mq_selected_pr = Some(706);
                    app.mq_eject_confirm_open = true;
                }
                CockpitTab::Panes => {
                    app.hc_show_register_form = true;
                    attach_headless_rio(&mut app)?;
                }
                CockpitTab::Cairn => {
                    app.projects_show_all = true;
                    app.project_show_enroll_form = true;
                    app.cairn_show_create_form = true;
                    app.slurm_cairn_dag_open = true;
                    attach_cairn_inspector(&mut app);
                }
                CockpitTab::Editor => {
                    let _ = app.update(Message::EditorSwitchDomain(EditorDomain::Cairn));
                    let _ = app.update(Message::EditorLoadCairnProject(
                        "onixresearch/kiln".to_owned(),
                    ));
                    let _ = app.update(Message::EditorSetExportFormat(
                        crate::graph_editor::ExportFormat::Markdown,
                    ));
                    app.editor_import_open = true;
                }
                CockpitTab::Egglog => {
                    app.egglog_output = Some(
                        "FAILED: counterexample found — merge conflict between branch-a and branch-b"
                            .to_owned(),
                    );
                }
            }

            for &vp in &check_viewports {
                let ctx = format!(
                    "p1-offline tab={} {}x{} theme={theme_name}",
                    tab.as_str(),
                    vp.width as u32,
                    vp.height as u32
                );
                violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
            }
        }
    }

    // Also test Cairn Archived view at 800x600 & 1100x1600
    for &dark in &[false, true] {
        let mut app = build_populated_app(CockpitTab::Cairn)?;
        app.dark_mode = dark;
        let _ = app.update(Message::SetCairnStageFilter(CairnStageFilter::Archived));
        for &vp in &[Size::new(800.0, 600.0), Size::new(1100.0, 1600.0)] {
            let ctx = format!(
                "p1-offline cairn_archived {}x{} dark={dark}",
                vp.width as u32, vp.height as u32
            );
            violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
        }
    }

    // Also test Editor Lattice NCL & Cairn JSON export modes
    for &dark in &[false, true] {
        let mut app = build_populated_app(CockpitTab::Editor)?;
        app.dark_mode = dark;
        let _ = app.update(Message::EditorSetExportFormat(
            crate::graph_editor::ExportFormat::Nickel,
        ));
        violations.extend(inspect_app_view(
            &app,
            Size::new(800.0, 1400.0),
            &tags,
            &format!("p1-offline editor_lattice_ncl 800x1400 dark={dark}"),
        ));
        let _ = app.update(Message::EditorSwitchDomain(EditorDomain::Cairn));
        let _ = app.update(Message::EditorSetExportFormat(
            crate::graph_editor::ExportFormat::Json,
        ));
        violations.extend(inspect_app_view(
            &app,
            Size::new(800.0, 1400.0),
            &tags,
            &format!("p1-offline editor_cairn_json 800x1400 dark={dark}"),
        ));
    }

    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }
    Ok(())
}

#[test]
fn pass5_adversarial_strings_unicode_ansi_offline_and_simultaneous_banners() -> Result<(), String> {
    let tags = WidgetTags::probe();
    let mut violations = Vec::new();
    let all_tabs = [
        CockpitTab::Machines,
        CockpitTab::Claims,
        CockpitTab::Work,
        CockpitTab::MergeQueue,
        CockpitTab::Panes,
        CockpitTab::Cairn,
        CockpitTab::Editor,
        CockpitTab::Egglog,
    ];
    let check_viewports = [
        Size::new(800.0, 600.0),
        Size::new(1100.0, 750.0),
        Size::new(1440.0, 900.0),
        Size::new(1920.0, 1080.0),
    ];

    // 1. Adversarial snapshot: 200-char unbroken repo/change/title/scope strings,
    //    multi-byte Unicode/CJK/accented text, raw ANSI escapes, plus simultaneous
    //    error + conflict + confirm + notice banners!
    let long_repo = format!("onixresearch/{}", "ultra-long-repo-segment-".repeat(8));
    let long_change = format!("add-{}", "unbroken-cairn-change-identifier-".repeat(6));
    let long_title = format!(
        "Übersicht café résumé 日本語テスト \x1b[31mANSI-RED\x1b[0m {}",
        "W".repeat(180)
    );
    let long_reason = format!(
        "Schlüsselprüfung 制御テスト \x1b[1;33mWARN\x1b[0m {}",
        "reason_token_".repeat(16)
    );

    let mut snap = dense_cockpit_snapshot()?;
    snap.error = Some(format!(
        "Coordinator degraded: \x1b[31mHTTP 503\x1b[0m upstream timeout on {}",
        "node-".repeat(30)
    ));
    if let Some(m) = snap.machines.first_mut() {
        m.pause_reason = Some(long_reason.clone());
        m.drift_detail = Some(format!("rev café/日本語 {}", "a".repeat(120)));
    }
    if let Some(c) = snap.claims.first_mut() {
        c.scope = format!("{long_repo} crates/{}", "path_".repeat(25));
        c.purpose = long_title.clone();
    }
    if let Some(w) = snap.work.first_mut() {
        w.repository = long_repo.clone();
        w.title = long_title.clone();
    }
    if let Some(chg) = snap.cairn_changes.first_mut() {
        chg.repository = long_repo.clone();
        chg.change_id = long_change.clone();
        chg.summary = long_title.clone();
    }

    for &tab in &all_tabs {
        let mut modules = CockpitModuleConfig::default();
        modules.enable(CockpitTab::Egglog);
        let (mut app, _) = CockpitApp::new("http://127.0.0.1:8095".to_owned(), modules, tab);
        let ep_gen = app.endpoint_gen;
        let _ = app.update(Message::SnapshotLoaded(ep_gen, Box::new(snap.clone())));
        app.loading = false;
        app.conflict_banner = Some(ConflictBanner {
            kind: ConflictKind::CairnCas,
            title: "CAIRN CAS CONFLICT (409)".to_owned(),
            detail: long_reason.clone(),
            current_rv: Some(99_999),
            current_blake3: Some("a".repeat(64)),
            holder: Some("alice@onix.dev".to_owned()),
        });
        let peer_auth = CallerAuthContext {
            connected: true,
            role: TokenRole::Admin,
            is_peer_operator: true,
            principal: "britton@onix.dev",
            machine: "britton-desktop-primary-workstation",
            allowed_repos: &[],
        };
        app.pending = Some(PendingMutation::PauseMachine {
            witness: prove_machine_pause(
                &peer_auth,
                "aspen3-gpu-cluster-node-us-east-01",
                &[],
                &BTreeSet::new(),
            )
            .map_err(|b| b.reason())?,
            reason: long_reason.clone(),
        });
        app.notice = Some(format!("Notice café 日本語: {}", "x".repeat(160)));

        for &vp in &check_viewports {
            let ctx = format!(
                "p5-adversarial tab={} {}x{}",
                tab.as_str(),
                vp.width as u32,
                vp.height as u32
            );
            violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
        }
    }

    // 2. Offline / disconnected -> live recovery transition across all 8 tabs.
    let mut modules = CockpitModuleConfig::default();
    modules.enable(CockpitTab::Egglog);
    let (mut app, _) = CockpitApp::new(
        "http://127.0.0.1:8095".to_owned(),
        modules,
        CockpitTab::Machines,
    );
    let ep_gen = app.endpoint_gen;
    let offline_snap = CockpitSnapshot {
        dispatch_state: "unreachable".to_owned(),
        error: Some("GET http://127.0.0.1:8095/v1/snapshot: connection refused".to_owned()),
        observed_at_ms: 0,
        head_rv: 0,
        ..CockpitSnapshot::default()
    };
    let _ = app.update(Message::SnapshotLoaded(ep_gen, Box::new(offline_snap)));
    if app.snapshot.dispatch_state != "unreachable" || app.snapshot.error.is_none() {
        return Err("offline snapshot did not transition into unreachable error state".to_owned());
    }
    for &tab in &all_tabs {
        let _ = app.update(Message::SelectTab(tab));
        violations.extend(inspect_app_view(
            &app,
            Size::new(900.0, 700.0),
            &tags,
            &format!("p5-offline tab={}", tab.as_str()),
        ));
    }

    // Recover with live dense snapshot and confirm error clears & gauges animate smoothly.
    let recovered = dense_cockpit_snapshot()?;
    let _ = app.update(Message::SnapshotLoaded(ep_gen, Box::new(recovered)));
    if app.snapshot.error.is_some() || app.snapshot.observed_at_ms == 0 {
        return Err("recovery snapshot failed to clear offline error state".to_owned());
    }
    for &tab in &all_tabs {
        let _ = app.update(Message::SelectTab(tab));
        violations.extend(inspect_app_view(
            &app,
            Size::new(1100.0, 750.0),
            &tags,
            &format!("p5-recovered tab={}", tab.as_str()),
        ));
    }

    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }
    Ok(())
}

#[test]
fn hidpi_visual_editor_and_merge_queue_canvas_clipping_under_real_tiny_skia() -> Result<(), String>
{
    for (tab, label) in [
        (CockpitTab::Editor, "editor"),
        (CockpitTab::MergeQueue, "merge-queue"),
    ] {
        let mut app = build_populated_app(tab)?;
        app.dark_mode = false;
        let logical_w = 1532.0_f32;
        let logical_h = 966.0_f32;
        let scale = 1.25_f32;
        let phys_w = (logical_w * scale).round() as u32;
        let phys_h = (logical_h * scale).round() as u32;
        let vp = Size::new(logical_w, logical_h);

        let mut renderer = new_test_renderer();
        let theme = app.theme();
        let element = app.view();
        let mut tree = Tree::new(&element);
        let node = element
            .as_widget()
            .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, vp));
        let layout = Layout::new(&node);
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            layout,
            mouse::Cursor::Unavailable,
            &Rectangle::new(Point::ORIGIN, vp),
        );

        let Some(skia) = tiny_skia_renderer_mut(&mut renderer) else {
            return Err("expected tiny-skia secondary renderer".to_owned());
        };
        let mut pixmap = tiny_skia::Pixmap::new(phys_w, phys_h)
            .ok_or_else(|| "failed to allocate tiny-skia pixmap".to_owned())?;
        let mut clip_mask = tiny_skia::Mask::new(phys_w, phys_h)
            .ok_or_else(|| "failed to allocate tiny-skia clip mask".to_owned())?;
        let mut pixels = pixmap.as_mut();
        let viewport = iced_tiny_skia::graphics::Viewport::with_physical_size(
            Size::new(phys_w, phys_h),
            f64::from(scale),
        );
        let bg = crate::theme::KilnPalette::for_mode(app.dark_mode).background;
        skia.draw::<&str>(
            &mut pixels,
            &mut clip_mask,
            &viewport,
            &[Rectangle::new(Point::ORIGIN, vp)],
            bg,
            &[],
        );

        if let Ok(dir) = std::env::var("KILN_GUI_HIDPI_PNG_DIR") {
            let out_dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&out_dir);
            let out_path = out_dir.join(format!("hidpi-125x-{label}.png"));
            // iced_tiny_skia writes BGRA pixels into the framebuffer; swap B/R for PNG readability.
            if let Some(mut rgba_pm) = tiny_skia::Pixmap::new(phys_w, phys_h) {
                let src = pixmap.data();
                let dst = rgba_pm.data_mut();
                for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    if let ([b, g, r, a], [dr, dg, db, da]) = (s, d) {
                        *dr = *r;
                        *dg = *g;
                        *db = *b;
                        *da = *a;
                    }
                }
                rgba_pm
                    .save_png(&out_path)
                    .map_err(|e| format!("failed to save {}: {e}", out_path.display()))?;
            }
        }

        if tab == CockpitTab::Editor {
            // In Paper mode, canvas_bg is #F5F5F2 (245, 245, 242).
            let data = pixmap.data();
            let mut leaked_toolbar = 0usize;
            let mut leaked_inspector = 0usize;
            let mut bottom_right_canvas_hits = 0usize;
            for y in 0..phys_h {
                for x in 0..phys_w {
                    let idx = ((y * phys_w + x) * 4) as usize;
                    let c0 = data.get(idx).copied().unwrap_or(0);
                    let c1 = data.get(idx + 1).copied().unwrap_or(0);
                    let c2 = data.get(idx + 2).copied().unwrap_or(0);
                    let is_canvas_bg = (c0 == 245 && c1 == 245 && c2 == 242)
                        || (c0 == 242 && c1 == 245 && c2 == 245);
                    if is_canvas_bg {
                        if y < 340 {
                            leaked_toolbar += 1;
                        }
                        if x >= 1520 {
                            leaked_inspector += 1;
                        }
                        if (1160..1420).contains(&x) && (800..960).contains(&y) {
                            bottom_right_canvas_hits += 1;
                        }
                    }
                }
            }
            if leaked_toolbar > 0 {
                return Err(format!(
                    "Editor canvas_bg leaked {leaked_toolbar} pixels up into toolbar at 1.25x HiDPI"
                ));
            }
            if leaked_inspector > 0 {
                return Err(format!(
                    "Editor canvas_bg leaked {leaked_inspector} pixels right into inspector at 1.25x HiDPI"
                ));
            }
            if bottom_right_canvas_hits < 1000 {
                return Err(format!(
                    "Editor canvas_bg failed to fill lower-right canvas quadrant at 1.25x HiDPI (hits={bottom_right_canvas_hits})"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn work_queue_live_slurm_subview_invariants_and_detail_log_parsing() -> Result<(), String> {
    use crate::core::{
        SlurmJobDetailView, SlurmJobFilter, SlurmLogStream, WorkQueueSubView,
        build_slurm_job_detail_subpath, count_slurm_active_jobs, format_slurm_job_log_text,
        parse_slurm_job_detail_json, slurm_job_matches_filter,
    };

    // Negative & positive path validation for GET /v1/slurm/jobs/{id}
    assert!(build_slurm_job_detail_subpath("../etc/passwd").is_err());
    assert!(build_slurm_job_detail_subpath("   ").is_err());
    assert_eq!(build_slurm_job_detail_subpath("1042")?, "/slurm/jobs/1042");

    let detail_json = serde_json::json!({
        "job": {
            "correlation_id": "slurm-1042",
            "external_ref": "1042",
            "name": "cairn-dag:kiln-linear",
            "partition": "compute",
            "state": "RUNNING",
            "phase": "running",
            "cpus": 8,
            "memory_mb": 16384,
            "gpus": 0,
            "elapsed_secs": 95,
            "time_limit_minutes": 60,
            "node_list": "aspen3"
        },
        "stdout_tail": "\u{001b}[32mRunning cargo test...\u{001b}[0m\n42 passed",
        "stderr_tail": "warning: none"
    });
    let detail: SlurmJobDetailView = parse_slurm_job_detail_json(&detail_json)
        .ok_or_else(|| "expected valid SlurmJobDetailView".to_owned())?;
    assert!(parse_slurm_job_detail_json(&serde_json::json!({"bad": true})).is_none());

    let both = format_slurm_job_log_text(&detail, SlurmLogStream::Both);
    assert!(!both.contains('\x1b'), "ANSI leaked into Slurm log: {both}");
    assert!(both.contains("Running cargo test..."));
    assert!(both.contains("warning: none"));
    assert_eq!(
        format_slurm_job_log_text(&detail, SlurmLogStream::Stdout),
        "Running cargo test...\n42 passed"
    );
    assert_eq!(
        format_slurm_job_log_text(&detail, SlurmLogStream::Stderr),
        "warning: none"
    );

    assert!(slurm_job_matches_filter(
        &detail.job,
        SlurmJobFilter::Running,
        "aspen3"
    ));
    assert!(!slurm_job_matches_filter(
        &detail.job,
        SlurmJobFilter::Pending,
        ""
    ));

    let mut app = build_populated_app(CockpitTab::Work)?;
    let (active, total) = count_slurm_active_jobs(app.snapshot.slurm_status.as_ref());
    assert!(total >= active);

    app.work_sub_view = WorkQueueSubView::LiveSlurm;
    app.slurm_selected_job_id = Some(detail.job.external_ref.clone());
    app.slurm_job_detail = Some(detail);
    app.slurm_work_submit_open = true;

    let tags = WidgetTags::probe();
    let mut violations = Vec::new();
    for dark in [false, true] {
        app.dark_mode = dark;
        for vp in [Size::new(800.0, 600.0), Size::new(1532.0, 966.0)] {
            violations.extend(inspect_app_view(
                &app,
                vp,
                &tags,
                &format!("live-slurm dark={dark} {}x{}", vp.width, vp.height),
            ));
        }
    }
    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }

    if let Ok(dir) = std::env::var("KILN_GUI_HIDPI_PNG_DIR") {
        app.dark_mode = false;
        app.slurm_work_submit_open = false;
        let logical_w = 1532.0_f32;
        let logical_h = 966.0_f32;
        let scale = 1.25_f32;
        let phys_w = (logical_w * scale).round() as u32;
        let phys_h = (logical_h * scale).round() as u32;
        let vp = Size::new(logical_w, logical_h);
        let mut renderer = new_test_renderer();
        let theme = app.theme();
        let element = app.view();
        let mut tree = Tree::new(&element);
        let node = element
            .as_widget()
            .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, vp));
        let layout = Layout::new(&node);
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            layout,
            mouse::Cursor::Unavailable,
            &Rectangle::new(Point::ORIGIN, vp),
        );
        if let Some(skia) = tiny_skia_renderer_mut(&mut renderer)
            && let Some(mut pixmap) = tiny_skia::Pixmap::new(phys_w, phys_h)
            && let Some(mut clip_mask) = tiny_skia::Mask::new(phys_w, phys_h)
        {
            let mut pixels = pixmap.as_mut();
            let viewport = iced_tiny_skia::graphics::Viewport::with_physical_size(
                Size::new(phys_w, phys_h),
                f64::from(scale),
            );
            let bg = crate::theme::KilnPalette::for_mode(app.dark_mode).background;
            skia.draw::<&str>(
                &mut pixels,
                &mut clip_mask,
                &viewport,
                &[Rectangle::new(Point::ORIGIN, vp)],
                bg,
                &[],
            );
            let out_dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&out_dir);
            let out_path = out_dir.join("hidpi-125x-live-slurm.png");
            if let Some(mut rgba_pm) = tiny_skia::Pixmap::new(phys_w, phys_h) {
                for (s, d) in pixmap
                    .data()
                    .chunks_exact(4)
                    .zip(rgba_pm.data_mut().chunks_exact_mut(4))
                {
                    if let ([b, g, r, a], [dr, dg, db, da]) = (s, d) {
                        *dr = *r;
                        *dg = *g;
                        *db = *b;
                        *da = *a;
                    }
                }
                let _ = rgba_pm.save_png(&out_path);
            }
        }
    }

    Ok(())
}

#[test]
fn completed_or_unlaunchable_cairn_changes_cannot_trigger_live_slurm_launch() -> Result<(), String>
{
    use crate::core::{
        CairnChangeSummaryView, CairnDagLaunchability, evaluate_cairn_dag_launchability,
        slurm_cairn_dag_candidate_changes,
    };

    let mut app = build_populated_app(CockpitTab::Cairn)?;
    app.slurm_cairn_dag_open = true;
    app.snapshot.projects.push(ProjectRecordView {
        repository: "onixcomputer/onix-core".to_owned(),
        project: "onix-core-ext".to_owned(),
        checkout: Some("/home/brittonr/git/onixcomputer/onix-core".to_owned()),
        mode: "dispatchable".to_owned(),
        source: "dynamic".to_owned(),
        enabled: true,
        cairn_detected: true,
        added_at_ms: 1_796_228_000_000,
    });
    app.snapshot.cairn_changes = vec![
        CairnChangeSummaryView {
            repository: "onixcomputer/onix-core".to_owned(),
            change_id: "done-only".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 60,
            task_total: 60,
            depends_on: Vec::new(),
            summary: "Already finished all tasks".to_owned(),
            updated_ms: 1_796_228_000_000,
        },
        CairnChangeSummaryView {
            repository: "onixcomputer/onix-core".to_owned(),
            change_id: "archived-change".to_owned(),
            stage: "archived".to_owned(),
            archived: true,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 0,
            task_total: 4,
            depends_on: Vec::new(),
            summary: "Archived".to_owned(),
            updated_ms: 1_796_228_000_000,
        },
        CairnChangeSummaryView {
            repository: "onixresearch/cyclic".to_owned(),
            change_id: "cyc-a".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 0,
            task_total: 2,
            depends_on: vec!["cyc-b".to_owned()],
            summary: "Cycle A".to_owned(),
            updated_ms: 1_796_228_000_000,
        },
        CairnChangeSummaryView {
            repository: "onixresearch/cyclic".to_owned(),
            change_id: "cyc-b".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 0,
            task_total: 2,
            depends_on: vec!["cyc-a".to_owned()],
            summary: "Cycle B".to_owned(),
            updated_ms: 1_796_228_000_000,
        },
    ];
    app.slurm_cairn_dag_form.repository = "onixcomputer/onix-core".to_owned();
    app.slurm_cairn_dag_form.root_change_id = None;

    assert_eq!(
        evaluate_cairn_dag_launchability(
            &app.snapshot.cairn_changes,
            "onixcomputer/onix-core",
            None,
        ),
        CairnDagLaunchability::AllTasksCompleted { active_nodes: 1 }
    );
    assert!(
        slurm_cairn_dag_candidate_changes(&app.snapshot.cairn_changes, "onixcomputer/onix-core")
            .is_empty()
    );

    // 1. UI layout invariants pass in light & dark modes at 800x600 and 1532x966.
    let tags = WidgetTags::probe();
    let mut violations = Vec::new();
    for dark in [false, true] {
        app.dark_mode = dark;
        for vp in [Size::new(800.0, 600.0), Size::new(1532.0, 966.0)] {
            violations.extend(inspect_app_view(
                &app,
                vp,
                &tags,
                &format!("cairn-all-done dark={dark} {}x{}", vp.width, vp.height),
            ));
        }
    }
    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }

    // 2. Programmatic defense-in-depth: live launch MUST NEVER arm pending_mutation
    // for completed changes, all-completed repos, archived roots, cyclic DAGs, or disabled Slurm.
    for (repo, root) in [
        ("onixcomputer/onix-core", Some("done-only")),
        ("onixcomputer/onix-core", None),
        ("onixcomputer/onix-core", Some("archived-change")),
        ("onixresearch/cyclic", Some("cyc-a")),
        ("onixresearch/cyclic", None),
    ] {
        app.pending = None;
        app.notice = None;
        let _ = if let Some(cid) = root {
            app.update(Message::RunSlurmCairnDagForChange {
                repository: repo.to_owned(),
                change_id: cid.to_owned(),
                dry_run: false,
            })
        } else {
            app.slurm_cairn_dag_form.repository = repo.to_owned();
            app.slurm_cairn_dag_form.root_change_id = None;
            app.update(Message::RunSlurmCairnDag { dry_run: false })
        };
        if app.pending.is_some() {
            return Err(format!(
                "unlaunchable Cairn selection ({repo}, {root:?}) unexpectedly armed pending"
            ));
        }
        if app.notice.is_none() {
            return Err(format!(
                "unlaunchable Cairn selection ({repo}, {root:?}) did not set refusal notice"
            ));
        }
    }

    // 3. Adding an incomplete change DOES allow live launch (unless Slurm is disabled).
    app.snapshot.cairn_changes.push(CairnChangeSummaryView {
        repository: "onixcomputer/onix-core".to_owned(),
        change_id: "still-open".to_owned(),
        stage: "ready".to_owned(),
        archived: false,
        has_proposal: true,
        has_design: true,
        has_tasks: true,
        task_done: 1,
        task_total: 4,
        depends_on: Vec::new(),
        summary: "Remaining work".to_owned(),
        updated_ms: 1_796_228_000_000,
    });
    app.pending = None;
    let _ = app.update(Message::RunSlurmCairnDagForChange {
        repository: "onixcomputer/onix-core".to_owned(),
        change_id: "still-open".to_owned(),
        dry_run: false,
    });
    if app.pending.is_none() {
        return Err("incomplete active Cairn change should arm pending".to_owned());
    }

    // 4. When Slurm is disabled, even incomplete active changes cannot arm live launch.
    if let Some(slurm) = app.snapshot.slurm_status.as_mut() {
        slurm.enabled = false;
    }
    app.pending = None;
    let _ = app.update(Message::RunSlurmCairnDagForChange {
        repository: "onixcomputer/onix-core".to_owned(),
        change_id: "still-open".to_owned(),
        dry_run: false,
    });
    if app.pending.is_some() {
        return Err("disabled Slurm must never arm live launch pending".to_owned());
    }

    Ok(())
}

#[test]
#[allow(clippy::too_many_lines)]
fn all_views_illegal_mutations_are_unrepresentable() -> Result<(), String> {
    use crate::core::{
        CairnCreateForm, CairnDependInput, LivePolicyReloadMode, MergeTrainEnqueueForm,
        PaneInputKind, ProjectEnrollForm, SlurmSubmitForm, WorkAdmitForm, prove_attempt_interrupt,
        prove_attempt_prompt, prove_cairn_archive, prove_cairn_depend, prove_cairn_promote,
        prove_claim_release, prove_claim_renew, prove_compute_scale_apply, prove_dispatch_toggle,
        prove_finalizer_force_clear, prove_hc_connection_remove, prove_live_policy_reload,
        prove_machine_resume, prove_merge_train_dequeue, prove_merge_train_flush,
        prove_merge_train_pause, prove_merge_train_reorder, prove_merge_train_resume,
        prove_pane_window_input, prove_pr_approval_decision, prove_remediation_apply,
        prove_slurm_cancel, prove_token_revoke, prove_work_budget_reset, prove_work_reprioritize,
    };
    use crate::rio_terminal::RioTerminalAction;
    use kiln_fleet_core::autoscaler::ComputeProviderKind;

    let tags = WidgetTags::probe();
    let mut violations = Vec::new();
    let all_tabs = [
        CockpitTab::Machines,
        CockpitTab::Claims,
        CockpitTab::Work,
        CockpitTab::MergeQueue,
        CockpitTab::Panes,
        CockpitTab::Cairn,
        CockpitTab::Editor,
        CockpitTab::Egglog,
    ];

    let make_whoami = |role: TokenRole,
                       token_id: Option<&str>,
                       allowed_repos: Vec<&str>,
                       machine: &str|
     -> CallerWhoamiDto {
        let is_admin = matches!(role, TokenRole::Admin);
        CallerWhoamiDto {
            principal: "tester@onix.dev".to_owned(),
            machine: machine.to_owned(),
            user_login: Some("tester@onix.dev".to_owned()),
            token_id: token_id.map(ToOwned::to_owned),
            role,
            allowed_repos: allowed_repos.into_iter().map(ToOwned::to_owned).collect(),
            can_mutate_work: !matches!(role, TokenRole::ReadOnly),
            can_write_cairn: matches!(role, TokenRole::RepoWriter | TokenRole::Admin),
            can_manage_projects: is_admin,
            can_control_panes: !matches!(role, TokenRole::ReadOnly),
            is_admin,
        }
    };

    // -------------------------------------------------------------------------
    // 1. Role Matrix + Global Header (G1) + Layout Invariants (light/dark, 800x600 & 1532x966)
    // -------------------------------------------------------------------------
    let role_cases: Vec<(&str, Option<CallerWhoamiDto>)> = vec![
        (
            "read-only",
            Some(make_whoami(
                TokenRole::ReadOnly,
                Some("tok_ro"),
                vec!["*"],
                "audit-box",
            )),
        ),
        (
            "pr-author",
            Some(make_whoami(
                TokenRole::PrAuthor,
                Some("tok_pr"),
                vec!["*"],
                "pr-box",
            )),
        ),
        (
            "repo-writer-wild",
            Some(make_whoami(
                TokenRole::RepoWriter,
                Some("tok_rw"),
                vec!["*"],
                "dev-box",
            )),
        ),
        (
            "repo-writer-narrow",
            Some(make_whoami(
                TokenRole::RepoWriter,
                Some("tok_rw_narrow"),
                vec!["onixresearch/only-this"],
                "dev-box",
            )),
        ),
        (
            "admin-token",
            Some(make_whoami(
                TokenRole::Admin,
                Some("tok_admin_non_peer"),
                vec!["*"],
                "admin-laptop",
            )),
        ),
        ("whoami-none", None),
    ];

    for (label, whoami) in &role_cases {
        let mut app = build_populated_app(CockpitTab::Machines)?;
        app.snapshot.whoami.clone_from(whoami);
        let auth = app.caller_auth_context();

        // G1: Every non-peer caller (including Admin-with-token & whoami: None) is blocked from DispatchPause
        assert!(
            prove_dispatch_toggle(&auth, "running", true).is_err(),
            "G1: role={label} must not prove DispatchPause"
        );
        // Also peer-operator cannot toggle to the already-active state (no-op rejected).
        let peer_auth = CallerAuthContext {
            connected: true,
            role: TokenRole::Admin,
            is_peer_operator: true,
            principal: "britton",
            machine: "britton-desktop",
            allowed_repos: &[],
        };
        assert!(
            prove_dispatch_toggle(&peer_auth, "unreachable", true).is_err(),
            "G1: toggling dispatch when state is unreachable must fail"
        );
        assert!(
            prove_dispatch_toggle(&peer_auth, "unknown", false).is_err(),
            "G1: toggling dispatch when state is unknown must fail"
        );

        // Render check across Views 01..08 in light & dark at 800x600 and 1532x966
        // (sample 2 roles across all 8 views and all roles across critical views to keep runtime fast)
        let tabs_to_render: &[CockpitTab] = if *label == "read-only" || *label == "admin-token" {
            &all_tabs
        } else {
            &[
                CockpitTab::Machines,
                CockpitTab::Claims,
                CockpitTab::Work,
                CockpitTab::MergeQueue,
                CockpitTab::Panes,
                CockpitTab::Cairn,
            ]
        };
        for &tab in tabs_to_render {
            let _ = app.update(Message::SelectTab(tab));
            for dark in [false, true] {
                app.dark_mode = dark;
                for vp in [Size::new(800.0, 600.0), Size::new(1532.0, 966.0)] {
                    let ctx = format!(
                        "witness-matrix role={label} tab={} dark={dark} {}x{}",
                        tab.as_str(),
                        vp.width as u32,
                        vp.height as u32
                    );
                    violations.extend(inspect_app_view(&app, vp, &tags, &ctx));
                }
            }
        }
    }

    // -------------------------------------------------------------------------
    // 2. View 01 — Machines (M1–M7)
    // -------------------------------------------------------------------------
    {
        let mut app = build_populated_app(CockpitTab::Machines)?;
        let peer_whoami = make_whoami(
            TokenRole::Admin,
            None,
            vec!["*"],
            "britton-desktop-primary-workstation",
        );
        app.snapshot.whoami = Some(peer_whoami.clone());
        let peer_auth = CallerAuthContext::from_whoami(Some(&peer_whoami), true);

        // M1: Degraded paused host cannot be resumed
        assert!(
            prove_machine_resume(&peer_auth, "aspen4-aarch64-builder-node", true).is_err(),
            "M1: degraded paused host must not prove resume"
        );

        // M2: Non-admin LivePolicy reload rejected
        let rw_whoami = make_whoami(TokenRole::RepoWriter, Some("tok_rw"), vec!["*"], "dev-box");
        let rw_auth = CallerAuthContext::from_whoami(Some(&rw_whoami), true);
        assert!(
            prove_live_policy_reload(&rw_auth, LivePolicyReloadMode::ReloadDisk).is_err(),
            "M2: RepoWriter must not reload live policy"
        );
        assert!(
            prove_live_policy_reload(&rw_auth, LivePolicyReloadMode::Reconcile).is_err(),
            "M2: RepoWriter must not toggle autonomous_reconcile"
        );

        // M3: Fail-closed compute providers (CloudApi, BareMetalWake, DryRun, disabled Slurm)
        for bad_provider in [
            ComputeProviderKind::CloudApi,
            ComputeProviderKind::BareMetalWake,
            ComputeProviderKind::DryRun,
        ] {
            assert!(
                prove_compute_scale_apply(&peer_auth, "nix-builders", bad_provider, true).is_err(),
                "M3: provider {bad_provider:?} must fail closed"
            );
        }
        assert!(
            prove_compute_scale_apply(&peer_auth, "slurm-pool", ComputeProviderKind::Slurm, false)
                .is_err(),
            "M3: disabled Slurm provider must fail closed"
        );

        // M4: Terminal Slurm job cancel & RepoWriter cancel rejected
        let readiness =
            crate::core::slurm_readiness_from_status(app.snapshot.slurm_status.as_ref());
        for terminal_state in ["COMPLETED", "FAILED", "CANCELLED", "TIMEOUT"] {
            assert!(
                prove_slurm_cancel(
                    &peer_auth,
                    readiness.as_ref(),
                    "slurm:48291",
                    terminal_state
                )
                .is_err(),
                "M4: terminal Slurm job ({terminal_state}) must not prove cancel"
            );
        }
        assert!(
            prove_slurm_cancel(&rw_auth, readiness.as_ref(), "slurm:48291", "RUNNING").is_err(),
            "M4: RepoWriter must not prove Slurm cancel"
        );

        // M5: Slurm submit with full capacity, unknown partition, empty command, or slurm_status == None
        app.slurm_submit_form = SlurmSubmitForm {
            partition: "gpu-h100".to_owned(),
            cpus: "4".to_owned(),
            gpus: "0".to_owned(),
            mem_mb: "4096".to_owned(),
            time_min: "30".to_owned(),
            command: "   ".to_owned(),
        };
        app.pending = None;
        let _ = app.update(Message::SubmitSlurmJobForm);
        assert!(
            app.pending.is_none(),
            "M5: empty command must never arm Slurm submit"
        );

        app.slurm_submit_form.command = "echo hi".to_owned();
        app.slurm_submit_form.partition = "nonexistent-partition".to_owned();
        let _ = app.update(Message::SubmitSlurmJobForm);
        assert!(
            app.pending.is_none(),
            "M5: unknown partition must never arm Slurm submit"
        );

        app.slurm_submit_form.partition = "gpu-h100".to_owned();
        if let Some(slurm) = app.snapshot.slurm_status.as_mut() {
            slurm.active_jobs = slurm.max_in_flight;
        }
        let _ = app.update(Message::SubmitSlurmJobForm);
        assert!(
            app.pending.is_none(),
            "M5: full Slurm capacity must never arm Slurm submit"
        );

        app.snapshot.slurm_status = None;
        let _ = app.update(Message::SubmitSlurmJobForm);
        assert!(
            app.pending.is_none(),
            "M5: slurm_status == None must fail closed"
        );

        // M6: PrAuthor & ReadOnly cannot apply remediation
        let pr_whoami = make_whoami(TokenRole::PrAuthor, Some("tok_pr"), vec!["*"], "pr-box");
        let pr_auth = CallerAuthContext::from_whoami(Some(&pr_whoami), true);
        assert!(
            prove_remediation_apply(&pr_auth, "onixresearch/kiln:cand-1:cargo-test").is_err(),
            "M6: PrAuthor must not prove remediation apply"
        );

        // M7: running-phase finalizer, token-admin, and empty reason rejected
        assert!(
            prove_finalizer_force_clear(
                &peer_auth,
                "att-running",
                "running",
                &["worktree_pruned"],
                "worktree_pruned",
                "verified clean",
            )
            .is_err(),
            "M7: running-phase finalizer must not prove force-clear"
        );
        assert!(
            prove_finalizer_force_clear(
                &peer_auth,
                "att-stuck",
                "finalizer_stuck",
                &["worktree_pruned"],
                "worktree_pruned",
                "   ",
            )
            .is_err(),
            "M7: blank reason must not prove force-clear"
        );
        let tok_admin = make_whoami(TokenRole::Admin, Some("tok_adm"), vec!["*"], "laptop");
        let tok_admin_auth = CallerAuthContext::from_whoami(Some(&tok_admin), true);
        assert!(
            prove_finalizer_force_clear(
                &tok_admin_auth,
                "att-stuck",
                "finalizer_stuck",
                &["worktree_pruned"],
                "worktree_pruned",
                "verified clean",
            )
            .is_err(),
            "M7: API-token Admin must not prove peer-only force-clear"
        );
    }

    // -------------------------------------------------------------------------
    // 3. View 02 — Claims & Tokens (C1–C4)
    // -------------------------------------------------------------------------
    {
        let mut app = build_populated_app(CockpitTab::Claims)?;
        let now_ms = app.snapshot.observed_at_ms;
        let peer_whoami = make_whoami(TokenRole::Admin, None, vec!["*"], "britton-desktop");
        let peer_auth = CallerAuthContext::from_whoami(Some(&peer_whoami), true);

        // C1: Expired claim cannot be renewed
        assert!(
            prove_claim_renew(
                &peer_auth,
                "claim-001",
                1900,
                true,
                Some(now_ms.saturating_sub(1_000)),
                now_ms,
                Some("britton-desktop"),
            )
            .is_err(),
            "C1: expired claim must not prove renew"
        );

        // C2: Foreign-host non-operator cannot renew or release another host's claim
        let rw_whoami = make_whoami(
            TokenRole::RepoWriter,
            Some("tok_rw"),
            vec!["*"],
            "other-host",
        );
        let rw_auth = CallerAuthContext::from_whoami(Some(&rw_whoami), true);
        assert!(
            prove_claim_renew(
                &rw_auth,
                "claim-001",
                1900,
                true,
                Some(now_ms.saturating_add(60_000)),
                now_ms,
                Some("aspen3"),
            )
            .is_err(),
            "C2: non-operator on foreign host must not prove claim renew"
        );
        assert!(
            prove_claim_release(&rw_auth, "claim-001", 1900, true, Some("aspen3")).is_err(),
            "C2: non-operator on foreign host must not prove claim release"
        );

        // C3: ReadOnly & empty session cannot arm RequestRenewSession
        app.snapshot.whoami = Some(make_whoami(
            TokenRole::ReadOnly,
            Some("tok_ro"),
            vec!["*"],
            "audit-box",
        ));
        app.pending = None;
        let _ = app.update(Message::RequestRenewSession(Some(
            "agy-session-00".to_owned(),
        )));
        assert!(
            app.pending.is_none(),
            "C3: ReadOnly must never arm RenewSession"
        );
        app.snapshot.whoami = Some(peer_whoami.clone());
        app.snapshot.claims.clear();
        app.snapshot.claim_meta.clear();
        app.claim_renew_session_input.clear();
        let _ = app.update(Message::RequestRenewSession(None));
        assert!(
            app.pending.is_none(),
            "C3: empty session must never arm RenewSession"
        );

        // C4: Non-admin & already-revoked token cannot be revoked
        assert!(
            prove_token_revoke(&rw_auth, "tok_01", false).is_err(),
            "C4: RepoWriter must not prove token revoke"
        );
        assert!(
            prove_token_revoke(&peer_auth, "tok_revoked", true).is_err(),
            "C4: already-revoked token must not prove revoke"
        );
    }

    // -------------------------------------------------------------------------
    // 4. View 03 — Work Queue & PR Approvals (W1–W4)
    // -------------------------------------------------------------------------
    {
        let mut app = build_populated_app(CockpitTab::Work)?;
        let ro_whoami = make_whoami(TokenRole::ReadOnly, Some("tok_ro"), vec!["*"], "box");
        let ro_auth = CallerAuthContext::from_whoami(Some(&ro_whoami), true);
        let pr_whoami = make_whoami(TokenRole::PrAuthor, Some("tok_pr"), vec!["*"], "box");
        let pr_auth = CallerAuthContext::from_whoami(Some(&pr_whoami), true);
        let peer_whoami = make_whoami(TokenRole::Admin, None, vec!["*"], "britton-desktop");
        let peer_auth = CallerAuthContext::from_whoami(Some(&peer_whoami), true);

        // W1: ReadOnly / PrAuthor & already-decided PR approvals rejected
        assert!(
            prove_pr_approval_decision(
                &ro_auth,
                "apr_1",
                Some("onixresearch/kiln"),
                "cand_1",
                true,
                true,
                None,
            )
            .is_err(),
            "W1: ReadOnly must not prove PR approval"
        );
        assert!(
            prove_pr_approval_decision(
                &pr_auth,
                "apr_1",
                Some("onixresearch/kiln"),
                "cand_1",
                true,
                true,
                None,
            )
            .is_err(),
            "W1: PrAuthor must not prove PR approval"
        );
        assert!(
            prove_pr_approval_decision(
                &peer_auth,
                "apr_2",
                Some("onixresearch/kiln"),
                "cand_2",
                false,
                true,
                None,
            )
            .is_err(),
            "W1: already-approved PR gate must not prove decision"
        );

        // W2: +2 RETRY rejected when budget/attempts already at 10 cap
        let valid_wid = "0123456789abcdef".repeat(4);
        assert!(
            prove_work_budget_reset(&peer_auth, &valid_wid, "onixresearch/kiln", 10, 10).is_err(),
            "W2: budget at 10 cap must not prove +2 retry"
        );

        // W3: Work-inspector LAUNCH ON SLURM fails on completed/archived/cyclic Cairn & disabled/None Slurm
        app.snapshot.cairn_changes.push(CairnChangeSummaryView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "w3-done-change".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 5,
            task_total: 5,
            depends_on: Vec::new(),
            summary: "Completed".to_owned(),
            updated_ms: 1_796_228_000_000,
        });
        app.pending = None;
        let _ = app.update(Message::RunSlurmCairnDagForChange {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "w3-done-change".to_owned(),
            dry_run: false,
        });
        assert!(
            app.pending.is_none(),
            "W3: completed Cairn change must never arm live Slurm launch"
        );

        // W4: Narrow allowed_repos & unenrolled repo AdmitWork rejected; unchanged priority rejected
        app.snapshot.whoami = Some(make_whoami(
            TokenRole::RepoWriter,
            Some("tok_rw_narrow"),
            vec!["onixresearch/only-this"],
            "dev-box",
        ));
        app.work_admit_form = WorkAdmitForm {
            repository: "onixresearch/kiln".to_owned(),
            title: "out-of-scope-task".to_owned(),
            requested_outcome: "Should fail scope check".to_owned(),
            permitted_paths: String::new(),
            priority: "80".to_owned(),
            interactive: true,
            budget_attempts: "3".to_owned(),
        };
        app.pending = None;
        let _ = app.update(Message::SubmitWorkAdmit);
        assert!(
            app.pending.is_none(),
            "W4: narrow allowed_repos must block AdmitWork for out-of-scope repo"
        );

        app.snapshot.whoami = Some(peer_whoami.clone());
        app.work_admit_form.repository = "onixresearch/not-enrolled".to_owned();
        let _ = app.update(Message::SubmitWorkAdmit);
        assert!(
            app.pending.is_none(),
            "W4: unenrolled repo must block AdmitWork"
        );
        assert!(
            prove_work_reprioritize(&peer_auth, &valid_wid, "onixresearch/kiln", 80, 80).is_err(),
            "W4: unchanged priority must not prove reprioritize"
        );
    }

    // -------------------------------------------------------------------------
    // 5. View 04 — Merge Queue (Q1–Q4)
    // -------------------------------------------------------------------------
    {
        let mut app = build_populated_app(CockpitTab::MergeQueue)?;
        let peer_whoami = make_whoami(TokenRole::Admin, None, vec!["*"], "britton-desktop");
        let peer_auth = CallerAuthContext::from_whoami(Some(&peer_whoami), true);

        // Q1: FLUSH BATCH rejected while active_batch is present
        assert!(
            prove_merge_train_flush(&peer_auth, false, true, false, 5, true).is_err(),
            "Q1: FLUSH BATCH must fail while active batch is in flight"
        );
        assert!(
            prove_merge_train_flush(&peer_auth, true, false, false, 5, true).is_err(),
            "Q1: FLUSH BATCH must fail while train is paused"
        );
        assert!(
            prove_merge_train_flush(&peer_auth, false, false, false, 0, true).is_err(),
            "Q1: FLUSH BATCH must fail when queue is empty"
        );

        // Q2: RepoWriter & whoami: None blocked on ALL merge train mutations
        for (lbl, whoami_opt) in [
            (
                "repo-writer",
                Some(make_whoami(
                    TokenRole::RepoWriter,
                    Some("tok_rw"),
                    vec!["*"],
                    "dev",
                )),
            ),
            ("whoami-none", None),
        ] {
            app.snapshot.whoami = whoami_opt;
            let auth = app.caller_auth_context();
            assert!(
                prove_merge_train_pause(&auth, "tester", false).is_err(),
                "Q2: {lbl} must not prove MergeTrainPause"
            );
            assert!(
                prove_merge_train_resume(&auth, "tester", true).is_err(),
                "Q2: {lbl} must not prove MergeTrainResume"
            );
            assert!(
                prove_merge_train_flush(&auth, false, false, false, 2, true).is_err(),
                "Q2: {lbl} must not prove MergeTrainFlush"
            );
            assert!(
                prove_merge_train_reorder(&auth, "tester", 705, Some(2), 1, 5).is_err(),
                "Q2: {lbl} must not prove MergeTrainReorder"
            );
            assert!(
                prove_merge_train_dequeue(&auth, "tester", 705).is_err(),
                "Q2: {lbl} must not prove MergeTrainDequeue"
            );
            app.mq_enqueue_form = MergeTrainEnqueueForm {
                pr_number: "999".to_owned(),
                repository: "onixresearch/kiln".to_owned(),
                target_branch: "dev".to_owned(),
                head_sha: "deadbeef1234".to_owned(),
                change_id: String::new(),
                author: "tester".to_owned(),
                reviewed: true,
                touched_paths: "src/lib.rs".to_owned(),
            };
            app.pending = None;
            let _ = app.update(Message::SubmitMergeQueueEnqueue);
            assert!(
                app.pending.is_none(),
                "Q2: {lbl} must never arm MergeTrainEnqueue"
            );
        }

        // Q3: ENQUEUE PR rejected for reviewed == false, duplicate PR, wrong repo/branch, empty form
        app.snapshot.whoami = Some(peer_whoami);
        for (case_name, mut form) in [
            (
                "unreviewed",
                MergeTrainEnqueueForm {
                    pr_number: "991".to_owned(),
                    repository: "onixresearch/kiln".to_owned(),
                    target_branch: "dev".to_owned(),
                    head_sha: "deadbeef1234".to_owned(),
                    change_id: String::new(),
                    author: "tester".to_owned(),
                    reviewed: false,
                    touched_paths: String::new(),
                },
            ),
            (
                "duplicate-pr",
                MergeTrainEnqueueForm {
                    pr_number: "705".to_owned(), // already in dense queue
                    repository: "onixresearch/kiln".to_owned(),
                    target_branch: "dev".to_owned(),
                    head_sha: "deadbeef1234".to_owned(),
                    change_id: String::new(),
                    author: "tester".to_owned(),
                    reviewed: true,
                    touched_paths: String::new(),
                },
            ),
            (
                "wrong-branch",
                MergeTrainEnqueueForm {
                    pr_number: "992".to_owned(),
                    repository: "onixresearch/kiln".to_owned(),
                    target_branch: "main".to_owned(),
                    head_sha: "deadbeef1234".to_owned(),
                    change_id: String::new(),
                    author: "tester".to_owned(),
                    reviewed: true,
                    touched_paths: String::new(),
                },
            ),
            (
                "wrong-repo",
                MergeTrainEnqueueForm {
                    pr_number: "993".to_owned(),
                    repository: "onixresearch/other-repo".to_owned(),
                    target_branch: "dev".to_owned(),
                    head_sha: "deadbeef1234".to_owned(),
                    change_id: String::new(),
                    author: "tester".to_owned(),
                    reviewed: true,
                    touched_paths: String::new(),
                },
            ),
            ("empty-form", MergeTrainEnqueueForm::default()),
        ] {
            app.mq_enqueue_form = std::mem::take(&mut form);
            app.pending = None;
            let _ = app.update(Message::SubmitMergeQueueEnqueue);
            assert!(
                app.pending.is_none(),
                "Q3: {case_name} must never arm MergeTrainEnqueue"
            );
        }

        // Q4: REORDER on same position or empty queue rejected
        app.mq_reorder_pos_input = "1".to_owned();
        app.pending = None;
        let _ = app.update(Message::SubmitMergeQueueReorder(705)); // 705 is already at pos 1
        assert!(
            app.pending.is_none(),
            "Q4: reorder to same position must never arm pending"
        );
        if let Some(mt) = app.snapshot.merge_train.as_mut() {
            mt.queue.clear();
        }
        let _ = app.update(Message::SubmitMergeQueueReorder(705));
        assert!(
            app.pending.is_none(),
            "Q4: reorder on empty queue must never arm pending"
        );
    }

    // -------------------------------------------------------------------------
    // 6. View 05 — Live Panes & Rio (P1–P3)
    // -------------------------------------------------------------------------
    {
        let mut app = build_populated_app(CockpitTab::Panes)?;
        attach_headless_rio(&mut app)?;
        let peer_whoami = make_whoami(TokenRole::Admin, None, vec!["*"], "britton-desktop");
        let peer_auth = CallerAuthContext::from_whoami(Some(&peer_whoami), true);
        let tok_admin = make_whoami(TokenRole::Admin, Some("tok_adm"), vec!["*"], "laptop");
        let tok_admin_auth = CallerAuthContext::from_whoami(Some(&tok_admin), true);

        // P1: PROMPT/INTERRUPT rejected on API token, handoff_received, empty agent_name, empty nudge
        assert!(
            prove_attempt_prompt(&tok_admin_auth, "att_1", "running", "agent-1", "hi").is_err(),
            "P1: API-token Admin must not prove attempt prompt"
        );
        assert!(
            prove_attempt_interrupt(&tok_admin_auth, "att_1", "running", "agent-1").is_err(),
            "P1: API-token Admin must not prove attempt interrupt"
        );
        assert!(
            prove_attempt_prompt(&peer_auth, "att_1", "handoff_received", "agent-1", "hi").is_err(),
            "P1: handoff_received attempt must not prove prompt"
        );
        assert!(
            prove_attempt_prompt(&peer_auth, "att_1", "running", "   ", "hi").is_err(),
            "P1: empty agent_name must not prove prompt"
        );
        assert!(
            prove_attempt_prompt(&peer_auth, "att_1", "running", "agent-1", "   ").is_err(),
            "P1: empty nudge must not prove prompt"
        );

        // P2: Rio SEND/CTRL+C/ESC/INTERRUPT/PASTE rejected while another user holds active pane_control
        let now_ms = crate::client::unix_now_ms();
        app.snapshot.whoami = Some(peer_whoami);
        app.rio_interactive = true;
        app.pane_control = Some(PaneControlStateDto {
            machine: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
            pane_id: "pane-00".to_owned(),
            controller: Some("other-operator@onix.dev".to_owned()),
            controller_machine: Some("other-box".to_owned()),
            expires_ms: Some(now_ms.saturating_add(120_000)),
            fence: 1,
            observers: Vec::new(),
            observer_count: 0,
        });
        let holder = app.current_pane_control_holder();
        let auth = app.caller_auth_context();
        for (kind, payload) in [
            (PaneInputKind::SendText, Some("echo hi")),
            (PaneInputKind::SendKeys, Some("C-c")),
            (PaneInputKind::SendKeys, Some("Escape")),
            (PaneInputKind::Interrupt, None),
            (PaneInputKind::Paste, Some("clipboard")),
        ] {
            assert!(
                prove_pane_window_input(
                    &auth,
                    "aspen3-gpu-cluster-node-us-east-01",
                    "pane-00",
                    holder.as_ref(),
                    now_ms,
                    kind,
                    payload,
                )
                .is_err(),
                "P2: Rio input {kind:?} must fail while another operator holds pane_control"
            );
        }
        app.rio_quick_send = "echo blocked".to_owned();
        app.notice = None;
        let _ = app.update(Message::RioQuickSendSubmit);
        assert!(
            app.notice.is_some(),
            "P2: RioQuickSendSubmit must refuse when another operator holds floor"
        );
        app.notice = None;
        let _ = app.update(Message::RioSendCtrlC);
        assert!(app.notice.is_some(), "P2: RioSendCtrlC must refuse");
        app.notice = None;
        let _ = app.update(Message::RioSendEsc);
        assert!(app.notice.is_some(), "P2: RioSendEsc must refuse");
        app.notice = None;
        let _ = app.update(Message::RioInterruptPane);
        assert!(app.notice.is_some(), "P2: RioInterruptPane must refuse");
        for raw_key in [b"ls".as_slice(), b"\r".as_slice(), b"\x03".as_slice()] {
            app.notice = None;
            let _ = app.update(Message::RioAction(RioTerminalAction::KeyInput(
                raw_key.to_vec(),
            )));
            assert!(
                app.notice.is_some(),
                "P2: Rio KeyInput ({raw_key:?}) must refuse when another operator holds floor"
            );
        }

        // P3: REMOVE another user's dynamic hc connection as non-admin & empty/reserved REGISTER rejected
        let rw_whoami = make_whoami(TokenRole::RepoWriter, Some("tok_rw"), vec!["*"], "dev-box");
        let rw_auth = CallerAuthContext::from_whoami(Some(&rw_whoami), true);
        assert!(
            prove_hc_connection_remove(&rw_auth, "hc-britton-local", true, "britton").is_err(),
            "P3: non-admin must not remove another user's dynamic hc connection"
        );
        app.snapshot.whoami = Some(rw_whoami);
        app.pending = None;
        let _ = app.update(Message::RequestRemoveHcConnection(
            "hc-britton-local".to_owned(),
            "britton-desktop-local".to_owned(),
        ));
        assert!(
            app.pending.is_none(),
            "P3: RequestRemoveHcConnection for another owner must not arm pending"
        );
        app.hc_register_form.label = "all".to_owned();
        let _ = app.update(Message::SubmitHcRegister);
        assert!(
            app.pending.is_none(),
            "P3: reserved label 'all' must not arm RegisterHcConnection"
        );
        app.hc_register_form.label.clear();
        let _ = app.update(Message::SubmitHcRegister);
        assert!(
            app.pending.is_none(),
            "P3: empty label must not arm RegisterHcConnection"
        );
    }

    // -------------------------------------------------------------------------
    // 7. View 06 — Cairn & Projects (K1–K7)
    // -------------------------------------------------------------------------
    {
        let mut app = build_populated_app(CockpitTab::Cairn)?;
        attach_cairn_inspector(&mut app);

        // K1: RepoWriter cannot run SyncAllCairns (requires ProjectManage / Admin)
        app.snapshot.whoami = Some(make_whoami(
            TokenRole::RepoWriter,
            Some("tok_rw"),
            vec!["*"],
            "dev-box",
        ));
        app.cairn_sync_inflight = false;
        let _ = app.update(Message::SyncAllCairns);
        assert!(
            !app.cairn_sync_inflight,
            "K1: RepoWriter must never start SyncAllCairns"
        );

        // K2: VALIDATE blocked on archived change and for ReadOnly
        let peer_whoami = make_whoami(TokenRole::Admin, None, vec!["*"], "britton-desktop");
        app.snapshot.whoami = Some(peer_whoami.clone());
        assert!(
            app.prove_cairn_validate_target(
                "onixresearch/kiln",
                "archived-kiln-legacy-wave-000",
                Some(true),
            )
            .is_err(),
            "K2: archived change must fail CairnValidate"
        );
        app.snapshot.whoami = Some(make_whoami(
            TokenRole::ReadOnly,
            Some("tok_ro"),
            vec!["*"],
            "audit-box",
        ));
        assert!(
            app.prove_cairn_validate_target(
                "onixresearch/kiln",
                "add-kiln-deterministic-fuzzer-pipeline-000",
                Some(false),
            )
            .is_err(),
            "K2: ReadOnly must fail CairnValidate"
        );

        // K3: CairnDepend rejected on archived, self-dep, missing target, and cycle
        app.snapshot.whoami = Some(peer_whoami.clone());
        let peer_auth = CallerAuthContext::from_whoami(Some(&peer_whoami), true);
        let mut graph = BTreeMap::new();
        graph.insert("chg-a".to_owned(), vec!["chg-b".to_owned()]);
        graph.insert("chg-b".to_owned(), Vec::new());
        for (case_name, archived, cid, dep) in [
            ("archived", true, "chg-a", "chg-b"),
            ("self-dep", false, "chg-a", "chg-a"),
            ("missing-target", false, "chg-a", "does-not-exist"),
            ("cycle", false, "chg-b", "chg-a"),
        ] {
            assert!(
                prove_cairn_depend(
                    &peer_auth,
                    &CairnDependInput {
                        repository: "onixresearch/kiln",
                        change_id: cid,
                        dependency: dep,
                        add: true,
                        project_has_checkout: true,
                        archived,
                        active_graph: &graph,
                    },
                )
                .is_err(),
                "K3: CairnDepend ({case_name}) must fail"
            );
        }

        // K4: CairnPromote rejected on PrAuthor, observed project, incomplete stage, or 100%-completed change
        let pr_whoami = make_whoami(TokenRole::PrAuthor, Some("tok_pr"), vec!["*"], "pr-box");
        let pr_auth = CallerAuthContext::from_whoami(Some(&pr_whoami), true);
        assert!(
            prove_cairn_promote(
                &pr_auth,
                &CairnPromoteInput {
                    repository: "onixresearch/kiln",
                    change_id: "chg-a",
                    project_has_checkout: true,
                    is_dispatchable: true,
                    archived: false,
                    validation_passed: true,
                    task_done: 1,
                    task_total: 4,
                    priority: 80,
                    budget_attempts: 3,
                },
            )
            .is_err(),
            "K4: PrAuthor must not prove CairnPromote"
        );
        for (case_name, is_dispatchable, validation_passed, done, total) in [
            ("observed-project", false, true, 1, 4),
            ("gates-failed", true, false, 1, 4),
            ("all-tasks-done", true, true, 4, 4),
        ] {
            assert!(
                prove_cairn_promote(
                    &peer_auth,
                    &CairnPromoteInput {
                        repository: "onixresearch/kiln",
                        change_id: "chg-a",
                        project_has_checkout: true,
                        is_dispatchable,
                        archived: false,
                        validation_passed,
                        task_done: done,
                        task_total: total,
                        priority: 80,
                        budget_attempts: 3,
                    },
                )
                .is_err(),
                "K4: CairnPromote ({case_name}) must fail"
            );
        }
        // Structural gate check in cockpit GUI rejects proposal / design / tasks(0/0) stages.
        for (stage, has_design, has_tasks, total) in [
            ("proposal", false, false, 0),
            ("design", true, false, 0),
            ("tasks", true, true, 0),
        ] {
            let summary = CairnChangeSummaryView {
                repository: "onixresearch/kiln".to_owned(),
                change_id: format!("k4-stage-{stage}"),
                stage: stage.to_owned(),
                archived: false,
                has_proposal: true,
                has_design,
                has_tasks,
                task_done: 0,
                task_total: total,
                depends_on: Vec::new(),
                summary: "Incomplete stage".to_owned(),
                updated_ms: 1,
            };
            assert!(
                !crate::core::cairn_structural_gates_pass(&summary, &[]),
                "K4: stage={stage} (total={total}) must fail cairn_structural_gates_pass"
            );
        }
        // Also verify inspector SubmitCairnPromote rejects tasks(0/0) through the real app handler.
        app.cairn_inspected = Some((
            "onixresearch/kiln".to_owned(),
            "k4-zero-tasks".to_owned(),
            false,
        ));
        app.cairn_validation = None;
        app.cairn_detail = Some(CairnChangeDetailView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "k4-zero-tasks".to_owned(),
            stage: "tasks".to_owned(),
            archived: false,
            proposal: "# Proposal".to_owned(),
            design: "# Design".to_owned(),
            tasks: "# Tasks".to_owned(),
            specs: Vec::new(),
            depends_on: Vec::new(),
            task_items: Vec::new(),
            proposal_blake3: None,
            design_blake3: None,
            tasks_blake3: None,
        });
        app.pending = None;
        let _ = app.update(Message::SubmitCairnPromote);
        assert!(
            app.pending.is_none(),
            "K4: inspector SubmitCairnPromote on tasks(0/0) must never arm pending"
        );

        // K5: PREVIEW DAG & LAUNCH ON SLURM rejected on no-checkout, slurm_status == None, full capacity
        app.snapshot.projects.push(ProjectRecordView {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            project: "no-checkout".to_owned(),
            checkout: None,
            mode: "dispatchable".to_owned(),
            source: "dynamic".to_owned(),
            enabled: true,
            cairn_detected: true,
            added_at_ms: 1,
        });
        app.snapshot.cairn_changes.push(CairnChangeSummaryView {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            change_id: "nc-1".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 0,
            task_total: 2,
            depends_on: Vec::new(),
            summary: "No checkout".to_owned(),
            updated_ms: 1,
        });
        app.pending = None;
        app.slurm_cairn_dag_inflight = false;
        let _ = app.update(Message::RunSlurmCairnDagForChange {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            change_id: "nc-1".to_owned(),
            dry_run: true,
        });
        assert!(
            !app.slurm_cairn_dag_inflight,
            "K5: dry-run preview without checkout must never fire"
        );
        let _ = app.update(Message::RunSlurmCairnDagForChange {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            change_id: "nc-1".to_owned(),
            dry_run: false,
        });
        assert!(
            app.pending.is_none(),
            "K5: live launch without checkout must never arm pending"
        );

        // K6: CairnCreate rejected on duplicate ID or no-checkout project
        app.cairn_create_form = CairnCreateForm {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            change_id: "nc-1".to_owned(),
            request: "Duplicate ID and no checkout".to_owned(),
            domain: String::new(),
        };
        let _ = app.update(Message::SubmitCairnCreate);
        assert!(
            app.pending.is_none(),
            "K6: duplicate / no-checkout CairnCreate must never arm pending"
        );

        // K7: SaveCairnArtifact on archived change, CairnArchive on archived, EnrollProject as RepoWriter
        if let Some(detail) = app.cairn_detail.as_mut() {
            detail.archived = true;
        }
        let _ = app.update(Message::SaveCairnArtifact);
        assert!(
            app.pending.is_none(),
            "K7: SaveCairnArtifact on archived change must never arm pending"
        );
        assert!(
            prove_cairn_archive(&peer_auth, "onixresearch/kiln", "chg-a", true, true).is_err(),
            "K7: archiving already-archived change must fail"
        );
        app.snapshot.whoami = Some(make_whoami(
            TokenRole::RepoWriter,
            Some("tok_rw"),
            vec!["*"],
            "dev-box",
        ));
        app.project_enroll_form = ProjectEnrollForm {
            repository: "onixresearch/new-repo".to_owned(),
            project: "new-repo".to_owned(),
            checkout: "/home/brittonr/git/onixresearch/new-repo".to_owned(),
            dispatchable: true,
        };
        let _ = app.update(Message::SubmitProjectEnroll);
        assert!(
            app.pending.is_none(),
            "K7: RepoWriter must never arm EnrollProject"
        );
    }

    // -------------------------------------------------------------------------
    // 8. View 08 — Egglog Verifier (E1)
    // -------------------------------------------------------------------------
    {
        let mut app = build_populated_app(CockpitTab::Egglog)?;
        // E1: Local /v1 endpoint cannot run remote egglog proof
        app.url = "http://127.0.0.1:8095".to_owned();
        app.egglog_inflight = false;
        let _ = app.update(Message::RunEgglogRemote);
        assert!(
            !app.egglog_inflight,
            "E1: local /v1 endpoint must never launch remote egglog proof"
        );
        // E1: Empty editor cannot run remote egglog proof even on remote /api/fleet endpoint
        app.url = "https://kiln.blr.dev".to_owned();
        app.egglog_editor = Some(text_editor::Content::new());
        let _ = app.update(Message::RunEgglogRemote);
        assert!(
            !app.egglog_inflight,
            "E1: empty egglog editor must never launch remote egglog proof"
        );
        for dark in [false, true] {
            app.dark_mode = dark;
            for vp in [Size::new(800.0, 600.0), Size::new(1532.0, 966.0)] {
                violations.extend(inspect_app_view(
                    &app,
                    vp,
                    &tags,
                    &format!(
                        "witness-egglog dark={dark} {}x{}",
                        vp.width as u32, vp.height as u32
                    ),
                ));
            }
        }
    }

    if !violations.is_empty() {
        return Err(format_violations_report(&violations));
    }
    Ok(())
}
