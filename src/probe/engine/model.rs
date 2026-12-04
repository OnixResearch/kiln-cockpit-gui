//! Shared data types for widget tree scanning and layout violation reporting.

#[derive(Clone, Debug)]
pub(crate) struct WidgetTags {
    pub(crate) button: iced::advanced::widget::tree::Tag,
    pub(crate) text: iced::advanced::widget::tree::Tag,
    pub(crate) text_input: iced::advanced::widget::tree::Tag,
    pub(crate) text_editor: iced::advanced::widget::tree::Tag,
}

impl WidgetTags {
    pub(crate) fn detect() -> Self {
        let btn: iced::Element<'_, ()> =
            iced::widget::button(iced::widget::Space::new(0, 0)).into();
        let txt: iced::Element<'_, ()> = iced::widget::text("x").into();
        let ti: iced::Element<'_, ()> = iced::widget::text_input("", "").into();
        let content = iced::widget::text_editor::Content::new();
        let te: iced::Element<'_, ()> = iced::widget::text_editor(&content).into();
        Self {
            button: iced::advanced::widget::Tree::new(&btn).tag,
            text: iced::advanced::widget::Tree::new(&txt).tag,
            text_input: iced::advanced::widget::Tree::new(&ti).tag,
            text_editor: iced::advanced::widget::Tree::new(&te).tag,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ScrolledRegion {
    pub(crate) bounds: iced::Rectangle,
    pub(crate) content_bounds: iced::Rectangle,
    pub(crate) is_horizontal: bool,
}

pub(crate) struct ScrollableScanner {
    pub(crate) hscroll_id: iced::advanced::widget::Id,
    pub(crate) scrollables: Vec<ScrolledRegion>,
    pub(crate) id_counts: std::collections::BTreeMap<String, usize>,
}

impl ScrollableScanner {
    pub(crate) fn new() -> Self {
        Self {
            hscroll_id: iced::advanced::widget::Id::new(super::HSCROLL_ID_STR),
            scrollables: Vec::new(),
            id_counts: std::collections::BTreeMap::new(),
        }
    }
}

impl iced::advanced::widget::Operation<()> for ScrollableScanner {
    fn container(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        _bounds: iced::Rectangle,
        operate_on_children: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<()>),
    ) {
        operate_on_children(self);
    }

    fn scrollable(
        &mut self,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        id: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        _translation: iced::Vector,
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

    fn focusable(
        &mut self,
        _state: &mut dyn iced::advanced::widget::operation::Focusable,
        _id: Option<&iced::advanced::widget::Id>,
    ) {
    }

    fn text_input(
        &mut self,
        _state: &mut dyn iced::advanced::widget::operation::TextInput,
        _id: Option<&iced::advanced::widget::Id>,
    ) {
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<()> {
        iced::advanced::widget::operation::Outcome::None
    }
}

#[derive(Clone, Debug)]
pub(crate) struct DrawnTextSample {
    pub(crate) content: String,
    pub(crate) bounds: iced::Rectangle,
    pub(crate) clip_bounds: iced::Rectangle,
    pub(crate) min_bounds: iced::Size,
    pub(crate) color: iced::Color,
    pub(crate) from_canvas: bool,
    pub(crate) layer_idx: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct DrawnQuadSample {
    pub(crate) bounds: iced::Rectangle,
    pub(crate) color: iced::Color,
    pub(crate) layer_idx: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct InteractiveBox {
    pub(crate) kind: &'static str,
    pub(crate) bounds: iced::Rectangle,
    pub(crate) scroll_scope: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ViolationKind {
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
pub(crate) struct Violation {
    pub(crate) kind: ViolationKind,
    pub(crate) context: String,
    pub(crate) detail: String,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{:?}] {} :: {}", self.kind, self.context, self.detail)
    }
}
