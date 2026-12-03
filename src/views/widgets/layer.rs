//! Layer-clipped canvas widget that avoids `iced_tiny_skia` HiDPI translation bugs.

/// Program trait for [`ClippedCanvas`], mirroring `iced::widget::canvas::Program`
/// while drawing into a layer-clipped frame without `renderer.with_translation`.
///
/// Avoiding `renderer.with_translation` and wrapping drawing in `renderer.with_layer`
/// prevents both:
/// 1. `iced_tiny_skia 0.13.0` untranslated `clip_bounds` + reversed `group.transformation() * scale`
///    HiDPI offset bugs (which shifted `Canvas` up-left onto the toolbar at 1.25x/1.5x scale).
/// 2. Unclipped `Canvas` primitives/text bleeding over adjacent sidebar panels.
pub trait ClippedCanvasProgram<M> {
    type State: Default + 'static;

    fn update(
        &self,
        _state: &mut Self::State,
        _event: iced::widget::canvas::Event,
        _bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> (iced::widget::canvas::event::Status, Option<M>) {
        (iced::widget::canvas::event::Status::Ignored, None)
    }

    fn draw_frame(
        &self,
        state: &Self::State,
        frame: &mut iced::widget::canvas::Frame,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    );

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        _bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        iced::mouse::Interaction::None
    }
}

pub struct ClippedCanvas<P> {
    program: P,
    width: iced::Length,
    height: iced::Length,
}

impl<P> ClippedCanvas<P> {
    pub fn new(program: P) -> Self {
        Self {
            program,
            width: iced::Length::Fixed(100.0),
            height: iced::Length::Fixed(100.0),
        }
    }

    pub fn width(mut self, width: impl Into<iced::Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<iced::Length>) -> Self {
        self.height = height.into();
        self
    }
}

pub fn clipped_canvas<P>(program: P) -> ClippedCanvas<P> {
    ClippedCanvas::new(program)
}

impl<P, M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for ClippedCanvas<P>
where
    P: ClippedCanvasProgram<M>,
{
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<P::State>()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(P::State::default())
    }

    fn size(&self) -> iced::Size<iced::Length> {
        iced::Size {
            width: self.width,
            height: self.height,
        }
    }

    fn layout(
        &self,
        _tree: &mut iced::advanced::widget::Tree,
        _renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        iced::advanced::layout::atomic(limits, self.width, self.height)
    }

    fn on_event(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: iced::event::Event,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        _viewport: &iced::Rectangle,
    ) -> iced::event::Status {
        let bounds = layout.bounds();
        let canvas_event = match event {
            iced::event::Event::Mouse(mouse_event) => {
                iced::widget::canvas::Event::Mouse(mouse_event)
            }
            iced::event::Event::Touch(touch_event) => {
                iced::widget::canvas::Event::Touch(touch_event)
            }
            iced::event::Event::Keyboard(keyboard_event) => {
                iced::widget::canvas::Event::Keyboard(keyboard_event)
            }
            iced::event::Event::Window(_) => return iced::event::Status::Ignored,
        };
        let state = tree.state.downcast_mut::<P::State>();
        let (status, message) = self.program.update(state, canvas_event, bounds, cursor);
        if let Some(msg) = message {
            shell.publish(msg);
        }
        match status {
            iced::widget::canvas::event::Status::Captured => iced::event::Status::Captured,
            iced::widget::canvas::event::Status::Ignored => iced::event::Status::Ignored,
        }
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        _viewport: &iced::Rectangle,
        _renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        let state = tree.state.downcast_ref::<P::State>();
        self.program
            .mouse_interaction(state, layout.bounds(), cursor)
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &iced::advanced::renderer::Style,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        // Clip the layer to the enclosing Scrollable's visible viewport so
        // scrolled canvases never bleed over sticky headers or sidebars.
        let Some(visible_bounds) = bounds.intersection(viewport) else {
            return;
        };
        if visible_bounds.width < 1.0 || visible_bounds.height < 1.0 {
            return;
        }
        let state = tree.state.downcast_ref::<P::State>();
        <iced::Renderer as iced::advanced::renderer::Renderer>::with_layer(
            renderer,
            visible_bounds,
            |renderer| {
                let mut outer = iced::widget::canvas::Frame::new(
                    renderer,
                    iced::Size::new(
                        (bounds.x + bounds.width).max(1.0),
                        (bounds.y + bounds.height).max(1.0),
                    ),
                );
                outer.with_clip(bounds, |frame| {
                    self.program.draw_frame(state, frame, bounds, cursor);
                });
                <iced::Renderer as iced::advanced::graphics::geometry::Renderer>::draw_geometry(
                    renderer,
                    outer.into_geometry(),
                );
            },
        );
    }
}

impl<'a, P, M> From<ClippedCanvas<P>> for iced::Element<'a, M>
where
    P: ClippedCanvasProgram<M> + 'a,
    M: 'a,
{
    fn from(canvas: ClippedCanvas<P>) -> Self {
        iced::Element::new(canvas)
    }
}
