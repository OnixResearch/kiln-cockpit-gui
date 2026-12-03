//! Interactive GPU canvas program for the spatial factory floor: drag pan, scroll zoom,
//! click entity selection, and live hover tooltip tracking.

#[derive(Default)]
struct PointerState {
    dragging: bool,
    drag_moved: bool,
    last_cursor: Option<iced::Point>,
    hovered: Option<crate::core::factory::EntityId>,
}

struct FloorCanvas<'a> {
    palette: crate::theme::KilnPalette,
    scene: crate::core::factory::FloorScene,
    camera: crate::core::factory::ViewportCamera,
    selected: Option<crate::core::factory::EntityId>,
    phase_secs: f32,
    static_cache: &'a iced::widget::canvas::Cache,
    dynamic_cache: &'a iced::widget::canvas::Cache,
}

impl iced::widget::canvas::Program<crate::shell::Message> for FloorCanvas<'_> {
    type State = PointerState;

    fn update(
        &self,
        state: &mut Self::State,
        event: iced::widget::canvas::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> (iced::event::Status, Option<crate::shell::Message>) {
        let local = cursor.position_in(bounds);
        match event {
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                self.on_cursor_moved(state, local)
            }
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Left | iced::mouse::Button::Middle,
            )) => {
                if let Some(pos) = local {
                    state.dragging = true;
                    state.drag_moved = false;
                    state.last_cursor = Some(pos);
                    return (iced::event::Status::Captured, None);
                }
                (iced::event::Status::Ignored, None)
            }
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left | iced::mouse::Button::Middle,
            )) => self.on_button_released(state, local),
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
                on_wheel_scrolled(local, delta)
            }
            _ => (iced::event::Status::Ignored, None),
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let mut cam = self.camera;
        if !cam.initialized && bounds.width > 10.0 && bounds.height > 10.0 {
            crate::core::factory::fit_bounds(
                &mut cam,
                &self.scene,
                crate::core::factory::CameraSpan {
                    width: bounds.width,
                    height: bounds.height,
                },
            );
        }
        let ctx = super::paint::RenderContext {
            palette: self.palette,
            scene: &self.scene,
            camera: &cam,
        };
        let static_geo = self.static_cache.draw(renderer, bounds.size(), |frame| {
            super::paint::draw_static_floor(
                frame,
                bounds,
                &ctx,
                self.selected.as_ref(),
                state.hovered.as_ref(),
            );
        });
        let dynamic_geo = self.dynamic_cache.draw(renderer, bounds.size(), |frame| {
            super::paint::draw_dynamic_floor(
                frame,
                bounds,
                &ctx,
                &super::paint::DynamicOverlay {
                    phase_secs: self.phase_secs,
                    hovered: state.hovered.as_ref(),
                    cursor_local: cursor.position_in(bounds),
                },
            );
        });
        vec![static_geo, dynamic_geo]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if state.dragging {
            iced::mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) && state.hovered.is_some() {
            iced::mouse::Interaction::Pointer
        } else if cursor.is_over(bounds) {
            iced::mouse::Interaction::Grab
        } else {
            iced::mouse::Interaction::None
        }
    }
}

impl FloorCanvas<'_> {
    fn on_cursor_moved(
        &self,
        state: &mut PointerState,
        local: Option<iced::Point>,
    ) -> (iced::event::Status, Option<crate::shell::Message>) {
        if let Some(pos) = local {
            if state.dragging
                && let Some(prev) = state.last_cursor
            {
                let dx = pos.x - prev.x;
                let dy = pos.y - prev.y;
                state.last_cursor = Some(pos);
                if dx.hypot(dy) > 1.5 {
                    state.drag_moved = true;
                }
                return (
                    iced::event::Status::Captured,
                    Some(crate::shell::Message::Ui(
                        crate::shell::UiMsg::FactoryPan { dx, dy },
                    )),
                );
            }
            state.last_cursor = Some(pos);
            let world = crate::core::factory::screen_to_world(
                &self.camera,
                crate::core::factory::ScreenPoint { x: pos.x, y: pos.y },
            );
            let next_hover = crate::core::factory::hit_test_entity(&self.scene, world);
            if next_hover != state.hovered {
                state.hovered = next_hover;
                self.static_cache.clear();
            }
        } else if state.hovered.is_some() {
            state.hovered = None;
            self.static_cache.clear();
        }
        (iced::event::Status::Ignored, None)
    }

    fn on_button_released(
        &self,
        state: &mut PointerState,
        local: Option<iced::Point>,
    ) -> (iced::event::Status, Option<crate::shell::Message>) {
        let was_dragging = state.dragging;
        let was_moved = state.drag_moved;
        state.dragging = false;
        state.drag_moved = false;
        if was_dragging
            && !was_moved
            && let Some(pos) = local
        {
            let world = crate::core::factory::screen_to_world(
                &self.camera,
                crate::core::factory::ScreenPoint { x: pos.x, y: pos.y },
            );
            let picked = crate::core::factory::hit_test_entity(&self.scene, world);
            return (
                iced::event::Status::Captured,
                Some(crate::shell::Message::Ui(
                    crate::shell::UiMsg::FactorySelect(picked),
                )),
            );
        }
        (iced::event::Status::Ignored, None)
    }
}

fn on_wheel_scrolled(
    local: Option<iced::Point>,
    delta: iced::mouse::ScrollDelta,
) -> (iced::event::Status, Option<crate::shell::Message>) {
    let Some(pos) = local else {
        return (iced::event::Status::Ignored, None);
    };
    let scroll_y = match delta {
        iced::mouse::ScrollDelta::Lines { y, .. } => y,
        iced::mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
    };
    if scroll_y.abs() <= 0.01 {
        return (iced::event::Status::Ignored, None);
    }
    let factor = if scroll_y > 0.0 { 1.12 } else { 0.89 };
    (
        iced::event::Status::Captured,
        Some(crate::shell::Message::Ui(
            crate::shell::UiMsg::FactoryZoom {
                anchor_x: pos.x,
                anchor_y: pos.y,
                factor,
            },
        )),
    )
}

impl crate::shell::CockpitApp {
    pub(super) fn render_factory_canvas<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        scene: crate::core::factory::FloorScene,
    ) -> iced::Element<'a, crate::shell::Message> {
        iced::widget::canvas(FloorCanvas {
            palette: p,
            scene,
            camera: self.hud.factory_camera,
            selected: self.hud.factory_selected.clone(),
            phase_secs: self.hud.factory_phase_secs,
            static_cache: &self.hud.factory_static_cache,
            dynamic_cache: &self.hud.factory_dynamic_cache,
        })
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .into()
    }
}
