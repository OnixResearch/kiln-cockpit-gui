//! Pointer interaction state and `ClippedCanvasProgram` implementation for the blueprint canvas.

/// Ephemeral pointer interaction state owned by the `iced` canvas widget.
#[derive(Default)]
pub struct CanvasPointerState {
    dragging_node: Option<(rat_nodegraph::model::NodeId, f32, f32, i32, i32, bool)>,
    panning_from: Option<iced::Point>,
    cursor_world: Option<(f32, f32)>,
    pub(super) hovered_port: Option<rat_nodegraph::model::PortId>,
    pub(super) hovered_node: Option<rat_nodegraph::model::NodeId>,
}

pub(crate) struct CanvasProgram<'a> {
    pub(crate) state: &'a crate::blueprint::GraphEditorState,
    pub(crate) palette: crate::theme::KilnPalette,
    pub(crate) node_severity: std::collections::BTreeMap<
        rat_nodegraph::model::NodeId,
        crate::blueprint::DiagnosticSeverity,
    >,
}

fn click_port(
    state: &crate::blueprint::GraphEditorState,
    nid: rat_nodegraph::model::NodeId,
    pid: rat_nodegraph::model::PortId,
    dir: rat_nodegraph::model::PortDirection,
) -> (
    iced::widget::canvas::event::Status,
    Option<crate::shell::Message>,
) {
    let msg = match (state.wiring_source().is_some(), dir) {
        (true, rat_nodegraph::model::PortDirection::Input) => {
            crate::shell::Message::EditorCommitWiring(pid)
        }
        (_, rat_nodegraph::model::PortDirection::Output) => {
            crate::shell::Message::EditorStartWiring(pid)
        }
        (false, rat_nodegraph::model::PortDirection::Input) => {
            crate::shell::Message::EditorSelectNode(nid)
        }
    };
    (iced::widget::canvas::event::Status::Captured, Some(msg))
}

fn handle_left_press(
    graph_state: &crate::blueprint::GraphEditorState,
    pointer: &mut CanvasPointerState,
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
) -> (
    iced::widget::canvas::event::Status,
    Option<crate::shell::Message>,
) {
    let Some(pos) = cursor.position_in(bounds) else {
        return (iced::widget::canvas::event::Status::Ignored, None);
    };
    let (wx, wy) = graph_state.screen_to_world(pos.x, pos.y);
    let hit_r = super::style::PORT_HIT_RADIUS_WORLD / graph_state.zoom.max(0.5);

    if let Some((nid, pid, dir)) = graph_state.hit_test_port(wx, wy, hit_r) {
        return click_port(graph_state, nid, pid, dir);
    }

    if let Some(nid) = graph_state.hit_test_node(wx, wy) {
        if let Some(node) = graph_state.graph().node(nid) {
            pointer.dragging_node = Some((
                nid,
                wx - node.x as f32,
                wy - node.y as f32,
                node.x,
                node.y,
                false,
            ));
        }
        return (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::shell::Message::EditorSelectNode(nid)),
        );
    }

    if graph_state.wiring_source().is_some() {
        return (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::shell::Message::EditorCancelWiring),
        );
    }

    pointer.panning_from = Some(pos);
    (
        iced::widget::canvas::event::Status::Captured,
        Some(crate::shell::Message::EditorClearSelection),
    )
}

fn step_node_drag(
    pointer: &mut CanvasPointerState,
    wx: f32,
    wy: f32,
) -> Option<(
    iced::widget::canvas::event::Status,
    Option<crate::shell::Message>,
)> {
    let (nid, ox, oy, start_x, start_y, is_checkpointed) = pointer.dragging_node.as_mut()?;
    let nx = (wx - *ox).round() as i32;
    let ny = (wy - *oy).round() as i32;
    let target = *nid;
    if !*is_checkpointed {
        if nx == *start_x && ny == *start_y {
            return Some((iced::widget::canvas::event::Status::Captured, None));
        }
        *is_checkpointed = true;
        return Some((
            iced::widget::canvas::event::Status::Captured,
            Some(crate::shell::Message::EditorBeginDragNode(target, nx, ny)),
        ));
    }
    Some((
        iced::widget::canvas::event::Status::Captured,
        Some(crate::shell::Message::EditorDragNode(target, nx, ny)),
    ))
}

fn handle_cursor_move(
    graph_state: &crate::blueprint::GraphEditorState,
    pointer: &mut CanvasPointerState,
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
) -> (
    iced::widget::canvas::event::Status,
    Option<crate::shell::Message>,
) {
    let pos_opt = cursor.position_in(bounds).or_else(|| {
        if pointer.dragging_node.is_some() || pointer.panning_from.is_some() {
            cursor
                .position()
                .map(|global| iced::Point::new(global.x - bounds.x, global.y - bounds.y))
        } else {
            None
        }
    });
    let Some(pos) = pos_opt else {
        pointer.cursor_world = None;
        pointer.hovered_port = None;
        pointer.hovered_node = None;
        return (iced::widget::canvas::event::Status::Ignored, None);
    };
    let (wx, wy) = graph_state.screen_to_world(pos.x, pos.y);
    pointer.cursor_world = Some((wx, wy));

    if let Some(drag_res) = step_node_drag(pointer, wx, wy) {
        return drag_res;
    }

    if let Some(prev) = pointer.panning_from {
        let dx = pos.x - prev.x;
        let dy = pos.y - prev.y;
        pointer.panning_from = Some(pos);
        return (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::shell::Message::EditorPan(dx, dy)),
        );
    }

    let hit_r = super::style::PORT_HIT_RADIUS_WORLD / graph_state.zoom.max(0.5);
    pointer.hovered_port = graph_state
        .hit_test_port(wx, wy, hit_r)
        .map(|(_, pid, _)| pid);
    pointer.hovered_node = graph_state.hit_test_node(wx, wy);
    (iced::widget::canvas::event::Status::Ignored, None)
}

fn handle_wheel_scroll(
    bounds: iced::Rectangle,
    cursor: iced::mouse::Cursor,
    delta: iced::mouse::ScrollDelta,
) -> (
    iced::widget::canvas::event::Status,
    Option<crate::shell::Message>,
) {
    if cursor.position_in(bounds).is_none() {
        return (iced::widget::canvas::event::Status::Ignored, None);
    }
    let y = match delta {
        iced::mouse::ScrollDelta::Lines { y, .. } => y,
        iced::mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
    };
    if y.abs() > 0.01 {
        let step = if y > 0.0 { 0.10 } else { -0.10 };
        return (
            iced::widget::canvas::event::Status::Captured,
            Some(crate::shell::Message::EditorZoomDelta(step)),
        );
    }
    (iced::widget::canvas::event::Status::Ignored, None)
}

impl crate::views::ClippedCanvasProgram<crate::shell::Message> for CanvasProgram<'_> {
    type State = CanvasPointerState;

    fn update(
        &self,
        state: &mut Self::State,
        event: iced::widget::canvas::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> (
        iced::widget::canvas::event::Status,
        Option<crate::shell::Message>,
    ) {
        match event {
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Left,
            )) => handle_left_press(self.state, state, bounds, cursor),
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Right,
            )) => {
                if cursor.position_in(bounds).is_some() && self.state.wiring_source().is_some() {
                    return (
                        iced::widget::canvas::event::Status::Captured,
                        Some(crate::shell::Message::EditorCancelWiring),
                    );
                }
                (iced::widget::canvas::event::Status::Ignored, None)
            }
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                handle_cursor_move(self.state, state, bounds, cursor)
            }
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )) => {
                let has_drag = state.dragging_node.take().is_some();
                let has_pan = state.panning_from.take().is_some();
                if has_drag || has_pan {
                    (iced::widget::canvas::event::Status::Captured, None)
                } else {
                    (iced::widget::canvas::event::Status::Ignored, None)
                }
            }
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
                handle_wheel_scroll(bounds, cursor, delta)
            }
            _ => (iced::widget::canvas::event::Status::Ignored, None),
        }
    }

    fn draw_frame(
        &self,
        state: &Self::State,
        frame: &mut iced::widget::canvas::Frame,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) {
        let canvas_bg = if self.palette.dark {
            crate::theme::hex(0x090A0C)
        } else {
            crate::theme::hex(0xF5F5F2)
        };
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), canvas_bg);
        super::paint::draw_blueprint_grid(frame, bounds.size(), self.state, self.palette);
        super::paint::draw_edges(frame, self.state, self.palette);
        super::paint::draw_wire_preview(frame, self.state, state.cursor_world);

        let ctx = super::items::NodeRenderCtx {
            state: self.state,
            pointer: state,
            palette: self.palette,
            node_severity: &self.node_severity,
        };
        super::items::draw_node_cards(frame, &ctx);
        super::paint::draw_hud_overlay(frame, bounds, self.state, self.palette);
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if cursor.position_in(bounds).is_none() {
            return iced::mouse::Interaction::None;
        }
        if state.dragging_node.is_some() || state.panning_from.is_some() {
            iced::mouse::Interaction::Grabbing
        } else if self.state.wiring_source().is_some() || state.hovered_port.is_some() {
            iced::mouse::Interaction::Crosshair
        } else if state.hovered_node.is_some() {
            iced::mouse::Interaction::Pointer
        } else {
            iced::mouse::Interaction::Grab
        }
    }
}
