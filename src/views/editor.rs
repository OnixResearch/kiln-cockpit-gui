//! Interactive Cairn & Lattice Visual Editor view powered by `rat-nodegraph`
//! and `iced::widget::canvas`.
//!
//! Renders a NASA-1975 industrial blueprint canvas with background grid,
//! smooth Bezier typed edges with directional arrowheads, styled node cards
//! with kind badges and typed port sockets, live wiring preview, drag-to-move,
//! drag-to-pan, zoom controls, Sugiyama auto-layout, and a right-hand
//! Inspector + Diagnostics + Live Export panel.

use std::collections::BTreeMap;

use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Event as CanvasEvent, Frame, Path, Stroke, Text};
use iced::widget::{button, column, container, horizontal_rule, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Pixels, Point, Rectangle, Size};
use rat_nodegraph::layout::LayoutDirection;
use rat_nodegraph::model::{NodeId, PortDirection, PortId};

use crate::graph_editor::{
    CairnNodeKind, DiagnosticSeverity, EditorDomain, EditorNodeKind, ExportFormat, GraphDiagnostic,
    GraphEditorState, LatticeNodeKind, NODE_CARD_WIDTH, NODE_HEADER_HEIGHT, ZOOM_STEP,
    describe_incident_edges, node_card_height, port_world_position,
};
use crate::theme::{self, BRAND_RED, EDITOR_FG, EDITOR_MUTED, KilnPalette, SignalTone};
use crate::views::{
    AdaptiveSplitRatio, ClippedCanvasProgram, FONT_MONO, FONT_MONO_BOLD, FONT_SANS_BOLD,
    adaptive_split, clipped_canvas, panel_header, signal_badge, wrap_row,
};
use crate::{CockpitApp, Message};

const PORT_SOCKET_RADIUS: f32 = 5.5;
const PORT_HIT_RADIUS_WORLD: f32 = 13.0;
const GRID_PITCH_WORLD: f32 = 32.0;
pub(crate) const DEFAULT_FIT_WIDTH: f32 = 820.0;
pub(crate) const DEFAULT_FIT_HEIGHT: f32 = 520.0;

/// Ephemeral pointer interaction state owned by the `iced` canvas widget.
#[derive(Default)]
pub struct EditorCanvasState {
    dragging_node: Option<(NodeId, f32, f32, i32, i32, bool)>,
    panning_from: Option<Point>,
    cursor_world: Option<(f32, f32)>,
    hovered_port: Option<PortId>,
    hovered_node: Option<NodeId>,
}

struct GraphCanvasProgram<'a> {
    editor: &'a GraphEditorState,
    palette: KilnPalette,
    node_severity: BTreeMap<NodeId, DiagnosticSeverity>,
}

impl ClippedCanvasProgram<Message> for GraphCanvasProgram<'_> {
    type State = EditorCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: CanvasEvent,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            CanvasEvent::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(pos) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let (wx, wy) = self.editor.screen_to_world(pos.x, pos.y);
                let hit_r = PORT_HIT_RADIUS_WORLD / self.editor.zoom.max(0.5);

                if let Some((nid, pid, dir)) = self.editor.hit_test_port(wx, wy, hit_r) {
                    if self.editor.wiring_source().is_some() {
                        return match dir {
                            PortDirection::Input => (
                                canvas::event::Status::Captured,
                                Some(Message::EditorCommitWiring(pid)),
                            ),
                            PortDirection::Output => (
                                canvas::event::Status::Captured,
                                Some(Message::EditorStartWiring(pid)),
                            ),
                        };
                    }
                    return match dir {
                        PortDirection::Output => (
                            canvas::event::Status::Captured,
                            Some(Message::EditorStartWiring(pid)),
                        ),
                        PortDirection::Input => (
                            canvas::event::Status::Captured,
                            Some(Message::EditorSelectNode(nid)),
                        ),
                    };
                }

                if let Some(nid) = self.editor.hit_test_node(wx, wy) {
                    if let Some(node) = self.editor.graph().node(nid) {
                        state.dragging_node = Some((
                            nid,
                            wx - node.x as f32,
                            wy - node.y as f32,
                            node.x,
                            node.y,
                            false,
                        ));
                    }
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::EditorSelectNode(nid)),
                    );
                }

                if self.editor.wiring_source().is_some() {
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::EditorCancelWiring),
                    );
                }

                state.panning_from = Some(pos);
                (
                    canvas::event::Status::Captured,
                    Some(Message::EditorClearSelection),
                )
            }
            CanvasEvent::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if cursor.position_in(bounds).is_some() && self.editor.wiring_source().is_some() {
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::EditorCancelWiring),
                    );
                }
                (canvas::event::Status::Ignored, None)
            }
            CanvasEvent::Mouse(mouse::Event::CursorMoved { .. }) => {
                // Keep active node drags and canvas pans responsive even if the pointer moves
                // past the canvas edge; otherwise clear hover state once outside bounds.
                let pos_opt = cursor.position_in(bounds).or_else(|| {
                    if state.dragging_node.is_some() || state.panning_from.is_some() {
                        cursor
                            .position()
                            .map(|global| Point::new(global.x - bounds.x, global.y - bounds.y))
                    } else {
                        None
                    }
                });
                let Some(pos) = pos_opt else {
                    state.cursor_world = None;
                    state.hovered_port = None;
                    state.hovered_node = None;
                    return (canvas::event::Status::Ignored, None);
                };
                let (wx, wy) = self.editor.screen_to_world(pos.x, pos.y);
                state.cursor_world = Some((wx, wy));

                if let Some((nid, ox, oy, start_x, start_y, checkpointed)) =
                    state.dragging_node.as_mut()
                {
                    let nx = (wx - *ox).round() as i32;
                    let ny = (wy - *oy).round() as i32;
                    if !*checkpointed {
                        if nx == *start_x && ny == *start_y {
                            return (canvas::event::Status::Captured, None);
                        }
                        *checkpointed = true;
                        let target = *nid;
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::EditorBeginDragNode(target, nx, ny)),
                        );
                    }
                    let target = *nid;
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::EditorDragNode(target, nx, ny)),
                    );
                }

                if let Some(prev) = state.panning_from {
                    let dx = pos.x - prev.x;
                    let dy = pos.y - prev.y;
                    state.panning_from = Some(pos);
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::EditorPan(dx, dy)),
                    );
                }

                let hit_r = PORT_HIT_RADIUS_WORLD / self.editor.zoom.max(0.5);
                state.hovered_port = self
                    .editor
                    .hit_test_port(wx, wy, hit_r)
                    .map(|(_, pid, _)| pid);
                state.hovered_node = self.editor.hit_test_node(wx, wy);
                (canvas::event::Status::Ignored, None)
            }
            CanvasEvent::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let had_drag = state.dragging_node.take().is_some();
                let had_pan = state.panning_from.take().is_some();
                if had_drag || had_pan {
                    (canvas::event::Status::Captured, None)
                } else {
                    (canvas::event::Status::Ignored, None)
                }
            }
            CanvasEvent::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if cursor.position_in(bounds).is_none() {
                    return (canvas::event::Status::Ignored, None);
                }
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
                };
                if y.abs() > 0.01 {
                    let step = if y > 0.0 { 0.10 } else { -0.10 };
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::EditorZoomDelta(step)),
                    );
                }
                (canvas::event::Status::Ignored, None)
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn draw_frame(
        &self,
        state: &Self::State,
        frame: &mut Frame,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) {
        let p = self.palette;

        // 1. Blueprint canvas fill + grid.
        let canvas_bg = if p.dark {
            theme::hex(0x090A0C)
        } else {
            theme::hex(0xF5F5F2)
        };
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), canvas_bg);
        draw_blueprint_grid(frame, bounds.size(), self.editor, p);

        // 2. Directed Bezier edges with port-type coloring & directional arrowheads.
        let selected_edge = self.editor.selected_edge();
        for edge in self.editor.graph().edges() {
            let Some(src_node_id) = self.editor.graph().port_owner(edge.source) else {
                continue;
            };
            let Some(tgt_node_id) = self.editor.graph().port_owner(edge.target) else {
                continue;
            };
            let (Some(src_node), Some(tgt_node)) = (
                self.editor.graph().node(src_node_id),
                self.editor.graph().node(tgt_node_id),
            ) else {
                continue;
            };
            let (Some((sx_w, sy_w)), Some((tx_w, ty_w))) = (
                port_world_position(src_node, edge.source),
                port_world_position(tgt_node, edge.target),
            ) else {
                continue;
            };

            let (sx, sy) = self.editor.world_to_screen(sx_w, sy_w);
            let (tx, ty) = self.editor.world_to_screen(tx_w, ty_w);
            let is_selected = selected_edge
                .is_some_and(|sel| sel.source == edge.source && sel.target == edge.target);
            let type_tag = self
                .editor
                .graph()
                .port(edge.source)
                .map_or("dep", |port| port.type_tag.as_str());
            let edge_color = if is_selected {
                BRAND_RED
            } else {
                port_type_color(type_tag, p)
            };
            let stroke_w = if is_selected { 3.0 } else { 2.0 };
            draw_bezier_edge(
                frame,
                Point::new(sx, sy),
                Point::new(tx, ty),
                edge_color,
                stroke_w,
            );
        }

        // 3. In-progress wire preview from active wiring source port to cursor.
        if let Some(source_port_id) = self.editor.wiring_source()
            && let Some(src_owner) = self.editor.graph().port_owner(source_port_id)
            && let Some(src_node) = self.editor.graph().node(src_owner)
            && let Some((sx_w, sy_w)) = port_world_position(src_node, source_port_id)
            && let Some((cx_w, cy_w)) = state.cursor_world
        {
            let (sx, sy) = self.editor.world_to_screen(sx_w, sy_w);
            let (cx, cy) = self.editor.world_to_screen(cx_w, cy_w);
            draw_bezier_edge(
                frame,
                Point::new(sx, sy),
                Point::new(cx, cy),
                BRAND_RED,
                2.5,
            );
        }

        // 4. Styled NASA-1975 node cards with kind badges and typed port sockets.
        let selected_node = self.editor.selected_node();
        let wiring_source = self.editor.wiring_source();
        let wiring_source_tag = wiring_source
            .and_then(|pid| self.editor.graph().port(pid))
            .map(|port| port.type_tag.as_str());

        for node in self.editor.graph().nodes() {
            let meta = self.editor.meta(node.id);
            let is_selected = selected_node == Some(node.id);
            let is_hovered = state.hovered_node == Some(node.id);
            let diag_sev = self.node_severity.get(&node.id).copied();

            let (x, y) = self.editor.world_to_screen(node.x as f32, node.y as f32);
            let w = NODE_CARD_WIDTH * self.editor.zoom;
            let h = node_card_height(node) * self.editor.zoom;
            let header_h = NODE_HEADER_HEIGHT * self.editor.zoom;

            // Hard offset industrial shadow (zero radius).
            let shadow_off = if is_selected { 4.0 } else { 2.0 };
            frame.fill_rectangle(
                Point::new(x + shadow_off, y + shadow_off),
                Size::new(w, h),
                p.shadow_color,
            );

            // Card surface & header bar with high-contrast dark/paper separation.
            let card_bg = if p.dark {
                theme::hex(0x16181D)
            } else {
                p.secondary
            };
            frame.fill_rectangle(Point::new(x, y), Size::new(w, h), card_bg);

            // Header bar with kind badge accent strip.
            let kind_accent = meta.map_or(p.primary, |m| kind_accent_color(m.kind, p));
            let header_bg = if p.dark {
                theme::hex(0x20232B)
            } else {
                p.muted
            };
            frame.fill_rectangle(Point::new(x, y), Size::new(w, header_h), header_bg);
            let badge_w = (42.0 * self.editor.zoom).max(26.0);
            frame.fill_rectangle(Point::new(x, y), Size::new(badge_w, header_h), kind_accent);

            // Header hairline separator.
            let sep = Path::line(Point::new(x, y + header_h), Point::new(x + w, y + header_h));
            frame.stroke(&sep, Stroke::default().with_color(p.border).with_width(1.0));

            // Card outline.
            let (border_color, border_w) = if is_selected {
                (BRAND_RED, 2.2)
            } else if diag_sev == Some(DiagnosticSeverity::Error) {
                (p.danger, 2.0)
            } else if diag_sev == Some(DiagnosticSeverity::Warning) {
                (p.warning, 1.5)
            } else if is_hovered {
                (p.border_emphasis, 1.5)
            } else {
                (p.frame, 1.0)
            };
            frame.stroke(
                &Path::rectangle(Point::new(x, y), Size::new(w, h)),
                Stroke::default()
                    .with_color(border_color)
                    .with_width(border_w),
            );

            let card_muted_fg = if p.dark {
                theme::hex(0xC2C8D4)
            } else {
                p.muted_foreground
            };

            // Badge & Title text.
            if self.editor.zoom >= 0.30 {
                let badge_text = meta.map_or("NOD", |m| m.kind.badge());
                frame.fill_text(Text {
                    content: badge_text.to_owned(),
                    position: Point::new(x + badge_w * 0.5, y + header_h * 0.5),
                    color: contrasting_ink(kind_accent),
                    size: Pixels((10.0 * self.editor.zoom).clamp(7.0, 14.0)),
                    font: FONT_MONO_BOLD,
                    horizontal_alignment: Horizontal::Center,
                    vertical_alignment: Vertical::Center,
                    ..Text::default()
                });

                let title_px = (11.0 * self.editor.zoom).clamp(7.5, 16.0);
                let max_title_chars = ((w - badge_w - 14.0) / (title_px * 0.66)).max(4.0) as usize;
                frame.fill_text(Text {
                    content: clip_text(&node.label, max_title_chars),
                    position: Point::new(x + badge_w + 8.0 * self.editor.zoom, y + header_h * 0.5),
                    color: p.foreground,
                    size: Pixels(title_px),
                    font: FONT_SANS_BOLD,
                    horizontal_alignment: Horizontal::Left,
                    vertical_alignment: Vertical::Center,
                    ..Text::default()
                });
            }

            // Input & Output port sockets + port labels.
            let socket_r = (PORT_SOCKET_RADIUS * self.editor.zoom).clamp(3.0, 9.0);
            for port in node.input_ports.iter().chain(node.output_ports.iter()) {
                let Some((px_w, py_w)) = port_world_position(node, port.id) else {
                    continue;
                };
                let (px, py) = self.editor.world_to_screen(px_w, py_w);
                let is_port_hovered = state.hovered_port == Some(port.id);
                let is_wiring_src = wiring_source == Some(port.id);
                let is_compat_target = wiring_source_tag.is_some_and(|src_tag| {
                    port.direction == PortDirection::Input
                        && src_tag == port.type_tag
                        && self.editor.graph().port_owner(port.id)
                            != wiring_source.and_then(|s| self.editor.graph().port_owner(s))
                });

                let p_color = port_type_color(&port.type_tag, p);
                let draw_r = if is_port_hovered || is_wiring_src || is_compat_target {
                    socket_r * 1.35
                } else {
                    socket_r
                };

                let circle = Path::circle(Point::new(px, py), draw_r);
                frame.fill(&circle, if is_wiring_src { BRAND_RED } else { p_color });
                frame.stroke(
                    &circle,
                    Stroke::default()
                        .with_color(if is_compat_target || is_port_hovered {
                            p.foreground
                        } else {
                            card_bg
                        })
                        .with_width(if is_compat_target { 2.0 } else { 1.2 }),
                );

                if self.editor.zoom >= 0.6 {
                    let (tx, align) = match port.direction {
                        PortDirection::Input => (px + draw_r + 5.0, Horizontal::Left),
                        PortDirection::Output => (px - draw_r - 5.0, Horizontal::Right),
                    };
                    frame.fill_text(Text {
                        content: format!("{}:{}", port.label, short_type_tag(&port.type_tag)),
                        position: Point::new(tx, py),
                        color: card_muted_fg,
                        size: Pixels((9.5 * self.editor.zoom).clamp(7.0, 13.0)),
                        font: FONT_MONO,
                        horizontal_alignment: align,
                        vertical_alignment: Vertical::Center,
                        ..Text::default()
                    });
                }
            }

            // Footer strip showing command/spec snippet & slug.
            if self.editor.zoom >= 0.55 {
                let footer_y = y + h - 13.0 * self.editor.zoom;
                let detail_str = meta.map_or("", |m| m.detail.as_str());
                let max_footer_chars = ((w - 16.0) / (6.0 * self.editor.zoom)).max(8.0) as usize;
                let footer_line = if detail_str.trim().is_empty() {
                    "(missing spec/command)".to_owned()
                } else {
                    clip_text(detail_str, max_footer_chars)
                };
                frame.fill_text(Text {
                    content: footer_line,
                    position: Point::new(x + 8.0 * self.editor.zoom, footer_y),
                    color: if detail_str.trim().is_empty() {
                        p.danger
                    } else {
                        card_muted_fg
                    },
                    size: Pixels((9.0 * self.editor.zoom).clamp(7.0, 12.0)),
                    font: FONT_MONO,
                    horizontal_alignment: Horizontal::Left,
                    vertical_alignment: Vertical::Center,
                    ..Text::default()
                });
            }
        }

        // 5. Compact bottom-left HUD overlay.
        let hud_text = if self.editor.wiring_source().is_some() {
            format!(
                "WIRING ACTIVE · CLICK COMPATIBLE INPUT PORT · RIGHT-CLICK TO CANCEL · ZOOM {:.0}%",
                self.editor.zoom * 100.0
            )
        } else {
            format!(
                "{} · {} NODES · {} EDGES · ZOOM {:.0}% · DRAG NODE/CANVAS",
                self.editor.domain.label(),
                self.editor.graph().node_count(),
                self.editor.graph().edge_count(),
                self.editor.zoom * 100.0
            )
        };
        let hud_bg = if p.dark {
            theme::hex_alpha(0x050505, 0.88)
        } else {
            theme::hex_alpha(0xFFFFFF, 0.90)
        };
        let hud_rect_h = 22.0;
        let hud_rect_y = (bounds.height - hud_rect_h - 8.0).max(4.0);
        frame.fill_rectangle(
            Point::new(8.0, hud_rect_y),
            Size::new((bounds.width - 16.0).max(40.0), hud_rect_h),
            hud_bg,
        );
        frame.stroke(
            &Path::rectangle(
                Point::new(8.0, hud_rect_y),
                Size::new((bounds.width - 16.0).max(40.0), hud_rect_h),
            ),
            Stroke::default().with_color(p.border).with_width(1.0),
        );
        let max_hud_chars = ((bounds.width - 32.0) / 6.4).floor().max(12.0) as usize;
        let clipped_hud = clip_text(&hud_text, max_hud_chars);
        frame.fill_text(Text {
            content: clipped_hud,
            position: Point::new(16.0, hud_rect_y + hud_rect_h * 0.5),
            color: if self.editor.wiring_source().is_some() {
                BRAND_RED
            } else {
                p.muted_foreground
            },
            size: Pixels(10.0),
            font: FONT_MONO_BOLD,
            horizontal_alignment: Horizontal::Left,
            vertical_alignment: Vertical::Center,
            ..Text::default()
        });
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.position_in(bounds).is_none() {
            return mouse::Interaction::default();
        }
        if state.dragging_node.is_some() || state.panning_from.is_some() {
            mouse::Interaction::Grabbing
        } else if self.editor.wiring_source().is_some() || state.hovered_port.is_some() {
            mouse::Interaction::Crosshair
        } else if state.hovered_node.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Grab
        }
    }
}

fn draw_blueprint_grid(frame: &mut Frame, size: Size, editor: &GraphEditorState, p: KilnPalette) {
    let pitch = GRID_PITCH_WORLD * editor.zoom;
    if pitch < 10.0 {
        return;
    }
    let grid_color = if p.dark {
        theme::hex_alpha(0xFFFFFF, 0.05)
    } else {
        theme::hex_alpha(0x000000, 0.06)
    };
    let major_color = if p.dark {
        theme::hex_alpha(0xFFFFFF, 0.11)
    } else {
        theme::hex_alpha(0x000000, 0.12)
    };

    let start_x = editor.pan_x.rem_euclid(pitch);
    let mut gx = start_x;
    let mut step = 0i32;
    while gx < size.width {
        let color = if step % 4 == 0 {
            major_color
        } else {
            grid_color
        };
        frame.stroke(
            &Path::line(Point::new(gx, 0.0), Point::new(gx, size.height)),
            Stroke::default().with_color(color).with_width(1.0),
        );
        gx += pitch;
        step += 1;
    }

    let start_y = editor.pan_y.rem_euclid(pitch);
    let mut gy = start_y;
    let mut y_step = 0i32;
    while gy < size.height {
        let color = if y_step % 4 == 0 {
            major_color
        } else {
            grid_color
        };
        frame.stroke(
            &Path::line(Point::new(0.0, gy), Point::new(size.width, gy)),
            Stroke::default().with_color(color).with_width(1.0),
        );
        gy += pitch;
        y_step += 1;
    }
}

fn draw_bezier_edge(frame: &mut Frame, from: Point, to: Point, color: Color, width: f32) {
    let dx = (to.x - from.x).abs();
    let ctrl_offset = (dx * 0.45).clamp(36.0, 180.0);
    let cp1 = Point::new(from.x + ctrl_offset, from.y);
    let cp2 = Point::new(to.x - ctrl_offset, to.y);

    let curve = Path::new(|b| {
        b.move_to(from);
        b.bezier_curve_to(cp1, cp2, to);
    });
    frame.stroke(
        &curve,
        Stroke::default().with_color(color).with_width(width),
    );

    // Directional arrowhead pointing into `to` along the incoming tangent (cp2 -> to).
    let vx = to.x - cp2.x;
    let vy = to.y - cp2.y;
    let len = (vx * vx + vy * vy).sqrt();
    let (ux, uy) = if len > 0.001 {
        (vx / len, vy / len)
    } else {
        (1.0, 0.0)
    };
    let arrow_len = 9.0;
    let arrow_half_w = 4.2;
    let tip = Point::new(to.x - ux * 5.0, to.y - uy * 5.0);
    let base = Point::new(tip.x - ux * arrow_len, tip.y - uy * arrow_len);
    let px = -uy * arrow_half_w;
    let py = ux * arrow_half_w;
    let arrow = Path::new(|b| {
        b.move_to(tip);
        b.line_to(Point::new(base.x + px, base.y + py));
        b.line_to(Point::new(base.x - px, base.y - py));
        b.close();
    });
    frame.fill(&arrow, color);
}

fn port_type_color(type_tag: &str, p: KilnPalette) -> Color {
    match type_tag {
        "event" | "rationale" => p.warning,
        "artifact" | "spec" => p.info,
        "gate" | "evidence" => p.success,
        "dep" | "task" => {
            if p.dark {
                theme::hex(0x9BA3B0)
            } else {
                theme::hex(0x525866)
            }
        }
        _ => p.primary,
    }
}

/// Pick high-contrast ink (`#0B0B0B` or `#FFFFFF`) against an arbitrary badge fill color
/// using WCAG 2.x relative luminance so dark-mode pastel accents remain razor-sharp.
pub(crate) fn contrasting_ink(bg: Color) -> Color {
    let lin = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * lin(bg.r) + 0.7152 * lin(bg.g) + 0.0722 * lin(bg.b);
    if lum > 0.179 {
        theme::hex(0x0B0B0B)
    } else {
        Color::WHITE
    }
}

fn kind_accent_color(kind: EditorNodeKind, p: KilnPalette) -> Color {
    match kind {
        EditorNodeKind::Lattice(LatticeNodeKind::Trigger)
        | EditorNodeKind::Cairn(CairnNodeKind::Proposal) => p.warning,
        EditorNodeKind::Lattice(LatticeNodeKind::Build | LatticeNodeKind::Artifact)
        | EditorNodeKind::Cairn(CairnNodeKind::Design | CairnNodeKind::SpecReq) => p.info,
        EditorNodeKind::Lattice(LatticeNodeKind::Test | LatticeNodeKind::Gate)
        | EditorNodeKind::Cairn(CairnNodeKind::VerifyGate | CairnNodeKind::Evidence) => p.success,
        EditorNodeKind::Lattice(LatticeNodeKind::Deploy) => BRAND_RED,
        EditorNodeKind::Lattice(LatticeNodeKind::Hook)
        | EditorNodeKind::Cairn(CairnNodeKind::Task) => {
            if p.dark {
                theme::hex(0x5A6372)
            } else {
                theme::hex(0x2F3540)
            }
        }
    }
}

fn short_type_tag(tag: &str) -> &str {
    match tag {
        "event" => "evt",
        "artifact" => "art",
        "gate" => "gat",
        "dep" => "dep",
        "rationale" => "rat",
        "spec" => "spc",
        "task" => "tsk",
        "evidence" => "evd",
        other => other,
    }
}

fn clip_text(raw: &str, max_chars: usize) -> String {
    let clean = raw.lines().next().unwrap_or("").trim();
    if clean.chars().count() <= max_chars {
        return clean.to_owned();
    }
    let mut out: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

impl CockpitApp {
    pub(crate) fn view_editor(&self, p: KilnPalette) -> Element<'_, Message> {
        let ed = &self.graph_editor;
        let diags = ed.validate();
        let mut node_severity: BTreeMap<NodeId, DiagnosticSeverity> = BTreeMap::new();
        let mut err_count = 0usize;
        let mut warn_count = 0usize;
        for d in &diags {
            match d.severity {
                DiagnosticSeverity::Error => err_count += 1,
                DiagnosticSeverity::Warning => warn_count += 1,
            }
            if let Some(nid) = d.node_id {
                node_severity
                    .entry(nid)
                    .and_modify(|existing| {
                        if d.severity < *existing {
                            *existing = d.severity;
                        }
                    })
                    .or_insert(d.severity);
            }
        }

        // --- Row 1: Domain switcher, layout, zoom, history, Cairn project loader ---
        let mut toolbar_left: Vec<Element<'_, Message>> = vec![
            button(
                text("LATTICE WORKFLOW")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(
                p,
                ed.domain == EditorDomain::Lattice,
            ))
            .padding([6, 10])
            .on_press(Message::EditorSwitchDomain(EditorDomain::Lattice))
            .into(),
            button(
                text("CAIRN PACKAGE")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(
                p,
                ed.domain == EditorDomain::Cairn,
            ))
            .padding([6, 10])
            .on_press(Message::EditorSwitchDomain(EditorDomain::Cairn))
            .into(),
            button(
                text("AUTO-LAYOUT")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([6, 10])
            .on_press(Message::EditorAutoLayout)
            .into(),
            button(
                text(match ed.layout_direction {
                    LayoutDirection::LeftToRight => "DIR: L->R",
                    LayoutDirection::TopToBottom => "DIR: T->B",
                })
                .font(FONT_MONO)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([6, 8])
            .on_press(Message::EditorToggleLayoutDirection)
            .into(),
            button(
                text("FIT VIEW")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([6, 9])
            .on_press(Message::EditorFitView(
                DEFAULT_FIT_WIDTH,
                DEFAULT_FIT_HEIGHT,
            ))
            .into(),
            button(
                text("-")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::ghost_button_style(p))
            .padding([6, 8])
            .on_press(Message::EditorZoomDelta(-ZOOM_STEP))
            .into(),
            button(
                text(format!("{:.0}%", ed.zoom * 100.0))
                    .font(FONT_MONO)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::ghost_button_style(p))
            .padding([6, 7])
            .on_press(Message::EditorZoomSet(1.0))
            .into(),
            button(
                text("+")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::ghost_button_style(p))
            .padding([6, 8])
            .on_press(Message::EditorZoomDelta(ZOOM_STEP))
            .into(),
            button(
                text("UNDO")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([6, 9])
            .on_press_maybe(ed.can_undo().then_some(Message::EditorUndo))
            .into(),
            button(
                text("REDO")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([6, 9])
            .on_press_maybe(ed.can_redo().then_some(Message::EditorRedo))
            .into(),
            button(
                text("DELETE")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::danger_button_style(p))
            .padding([6, 9])
            .on_press_maybe(
                (ed.selected_node().is_some() || ed.selected_edge().is_some())
                    .then_some(Message::EditorDeleteSelected),
            )
            .into(),
        ];

        // Live Cairn project loader button when projects/changes exist in snapshot.
        let loadable_repo = self
            .cairn_repo_filter
            .clone()
            .or_else(|| {
                self.snapshot
                    .projects
                    .first()
                    .map(|pr| pr.repository.clone())
            })
            .or_else(|| {
                self.snapshot
                    .cairn_changes
                    .first()
                    .map(|ch| ch.repository.clone())
            });
        if let Some(repo) = loadable_repo {
            toolbar_left.push(
                button(
                    text(format!("LOAD CAIRN PROJECT ({})", clip_text(&repo, 18)))
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([6, 10])
                .on_press(Message::EditorLoadCairnProject(repo))
                .into(),
            );
        }

        // Export format toggles pinned right (domain-scoped so format & extension always match).
        let active_fmt = ed.export_format.normalize_for_domain(ed.domain);
        let mut export_toggles = row![].spacing(6).align_y(Alignment::Center);
        for fmt in ExportFormat::for_domain(ed.domain) {
            export_toggles = export_toggles.push(
                button(
                    text(fmt.label())
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, active_fmt == fmt))
                .padding([6, 8])
                .on_press(Message::EditorSetExportFormat(fmt)),
            );
        }

        let toolbar_top = row![
            wrap_row(toolbar_left).spacing(6.0).line_spacing(6.0),
            export_toggles,
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        // --- Row 2: + ADD NODE palette chips + live diagnostic pill ---
        let mut node_items: Vec<Element<'_, Message>> = vec![
            text("+ ADD NODE")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None)
                .into(),
        ];
        for kind in ed.domain.palette_kinds() {
            node_items.push(
                button(
                    text(format!("+ {} {}", kind.badge(), kind.label()))
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 8])
                .on_press(Message::EditorAddNode(kind))
                .into(),
            );
        }

        let (diag_tone, diag_text) = if err_count > 0 {
            (
                SignalTone::Danger,
                format!("{err_count} ERR · {warn_count} WARN"),
            )
        } else if warn_count > 0 {
            (SignalTone::Warning, format!("0 ERR · {warn_count} WARN"))
        } else {
            (SignalTone::Success, "DAG VALID · 0 ERR".to_owned())
        };
        let palette_row = row![
            wrap_row(node_items).spacing(6.0).line_spacing(6.0),
            signal_badge(p, diag_tone, diag_text),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut toolbar_col = column![toolbar_top, palette_row].spacing(8);

        if let Some(err) = &ed.last_error {
            toolbar_col = toolbar_col.push(
                container(
                    text(format!("VALIDATION NOTICE: {err}"))
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.danger),
                )
                .padding([5, 10])
                .width(Length::Fill)
                .style(theme::error_banner_style(p)),
            );
        } else if let Some(status) = &ed.last_status {
            toolbar_col = toolbar_col.push(
                text(status)
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            );
        }

        let toolbar_panel = container(toolbar_col)
            .padding([10, 12])
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        // --- Left: Interactive Canvas ---
        let canvas_widget = clipped_canvas(GraphCanvasProgram {
            editor: ed,
            palette: p,
            node_severity,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let canvas_panel = container(canvas_widget)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(theme::framed_panel_style(p));

        // --- Right: Inspector, Diagnostics & Live Export ---
        let inspector = self.view_editor_inspector(p, &diags);
        let right_panel = container(inspector)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        let workspace = adaptive_split(canvas_panel, right_panel)
            .min_row_width(640.0)
            .spacing(12.0)
            .ratio(AdaptiveSplitRatio::FixedSecondary(312.0))
            .row_height(560.0)
            .stacked_heights(360.0, None);

        column![toolbar_panel, workspace]
            .spacing(10)
            .width(Length::Fill)
            .into()
    }

    fn view_editor_inspector(
        &self,
        p: KilnPalette,
        diags: &[GraphDiagnostic],
    ) -> Element<'_, Message> {
        let ed = &self.graph_editor;
        let mut sections = column![].spacing(10).width(Length::Fill);

        // 1. Selected Node Properties & Incident Edges.
        let mut node_sec = column![
            panel_header(
                p,
                "NODE INSPECTOR",
                ed.selected_node()
                    .map_or_else(|| "NONE SELECTED".to_owned(), |id| id.to_string()),
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ]
        .width(Length::Fill);

        if let Some(node_id) = ed.selected_node()
            && let Some(node) = ed.graph().node(node_id)
        {
            let meta = ed.meta(node_id);
            let kind_label = meta.map_or("Node", |m| m.kind.label());
            let badge_label = meta.map_or("NOD", |m| m.kind.badge());
            let slug_val = meta.map_or("", |m| m.slug.as_str());
            let detail_val = meta.map_or("", |m| m.detail.as_str());
            let profile_val = meta.map_or("", |m| m.profile.as_str());
            let timeout_str = meta
                .filter(|m| m.timeout_ms > 0)
                .map_or_else(String::new, |m| m.timeout_ms.to_string());

            let mut props = column![
                wrap_row(vec![
                    signal_badge(p, SignalTone::Info, format!("{badge_label} · {kind_label}")),
                    button(
                        text("SNAP")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([4, 7])
                    .on_press(Message::EditorSnapSelectedNode)
                    .into(),
                    button(
                        text("DELETE")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(p))
                    .padding([4, 8])
                    .on_press(Message::EditorDeleteSelected)
                    .into(),
                ])
                .spacing(6.0)
                .line_spacing(4.0),
                text("TITLE")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
                text_input("Node title…", &node.label)
                    .style(theme::input_style(p))
                    .on_input(Message::EditorSelectedTitleChanged)
                    .padding([5, 8])
                    .size(11),
                text("DETERMINISTIC ID (SLUG)")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
                text_input("step-id…", slug_val)
                    .style(theme::input_style(p))
                    .on_input(Message::EditorSelectedSlugChanged)
                    .padding([5, 8])
                    .size(11),
                text(if ed.domain == EditorDomain::Lattice {
                    "COMMAND / SPEC BODY"
                } else {
                    "SPECIFICATION / TASK BODY"
                })
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
                text_input("Command or specification…", detail_val)
                    .style(theme::input_style(p))
                    .on_input(Message::EditorSelectedDetailChanged)
                    .padding([5, 8])
                    .size(11),
            ]
            .spacing(5);

            if ed.domain == EditorDomain::Lattice {
                props = props.push(
                    row![
                        column![
                            text("PROFILE")
                                .font(FONT_MONO)
                                .size(9)
                                .color(p.muted_foreground),
                            text_input("profile", profile_val)
                                .style(theme::input_style(p))
                                .on_input(Message::EditorSelectedProfileChanged)
                                .padding([4, 7])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                        column![
                            text("TIMEOUT (MS)")
                                .font(FONT_MONO)
                                .size(9)
                                .color(p.muted_foreground),
                            text_input("300000", &timeout_str)
                                .style(theme::input_style(p))
                                .on_input(Message::EditorSelectedTimeoutChanged)
                                .padding([4, 7])
                                .size(11),
                        ]
                        .spacing(3)
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(6),
                );
            }

            // Quick port wiring chips inside inspector.
            if !node.output_ports.is_empty() || !node.input_ports.is_empty() {
                let mut port_items: Vec<Element<'_, Message>> = Vec::new();
                for port in &node.output_ports {
                    let is_active = ed.wiring_source() == Some(port.id);
                    port_items.push(
                        button(
                            text(format!("OUT:{}", port.label))
                                .font(FONT_MONO_BOLD)
                                .size(9)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::action_button_style(p, is_active))
                        .padding([3, 6])
                        .on_press(Message::EditorStartWiring(port.id))
                        .into(),
                    );
                }
                if ed.wiring_source().is_some() {
                    for port in &node.input_ports {
                        port_items.push(
                            button(
                                text(format!("->IN:{}", port.label))
                                    .font(FONT_MONO_BOLD)
                                    .size(9)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::primary_button_style(p))
                            .padding([3, 6])
                            .on_press(Message::EditorCommitWiring(port.id))
                            .into(),
                        );
                    }
                    port_items.push(
                        button(
                            text("CANCEL WIRE")
                                .font(FONT_MONO)
                                .size(9)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::ghost_button_style(p))
                        .padding([3, 6])
                        .on_press(Message::EditorCancelWiring)
                        .into(),
                    );
                }
                props = props.push(
                    text("PORTS (CLICK OUT THEN IN TO WIRE)")
                        .font(FONT_MONO)
                        .size(9)
                        .color(p.muted_foreground),
                );
                props = props.push(wrap_row(port_items).spacing(4.0).line_spacing(4.0));
            }

            // Incident edges with UNWIRE buttons.
            let incident = describe_incident_edges(ed.graph(), node_id);
            props = props.push(
                text(format!("EDGES ({})", incident.len()))
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
            );
            if incident.is_empty() {
                props = props.push(
                    text("No incoming or outgoing wires.")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                );
            } else {
                for (is_out, edge_id, peer_label, port_desc) in incident {
                    let dir_tag = if is_out { "OUT ->" } else { "IN <-" };
                    props = props.push(
                        row![
                            text(format!("{dir_tag} {peer_label} ({port_desc})"))
                                .font(FONT_MONO)
                                .size(10)
                                .color(p.foreground)
                                .wrapping(text::Wrapping::WordOrGlyph)
                                .width(Length::Fill),
                            button(
                                text("UNWIRE")
                                    .font(FONT_MONO_BOLD)
                                    .size(9)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::danger_button_style(p))
                            .padding([2, 6])
                            .on_press(Message::EditorDisconnectEdge(edge_id)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    );
                }
            }

            node_sec = node_sec.push(container(props).padding([10, 12]));
        } else {
            node_sec = node_sec.push(
                container(
                    text("Click any node on the canvas to inspect or edit its title, command/spec, and wires.")
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                )
                .padding([10, 12]),
            );
        }
        sections = sections.push(node_sec);

        // 2. Live Diagnostics Panel.
        let mut diag_col = column![
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            panel_header(
                p,
                "DIAGNOSTICS & TRACEABILITY",
                format!("{} ITEMS", diags.len())
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ]
        .width(Length::Fill);

        let mut diag_body = column![].spacing(5);
        if diags.is_empty() {
            diag_body = diag_body.push(signal_badge(
                p,
                SignalTone::Success,
                if ed.domain == EditorDomain::Lattice {
                    "ALL LATTICE CHECKS PASS".to_owned()
                } else {
                    "ALL CAIRN TRACEABILITY CHECKS PASS".to_owned()
                },
            ));
        } else {
            for diag in diags {
                let (tone, tag) = match diag.severity {
                    DiagnosticSeverity::Error => (SignalTone::Danger, "ERR"),
                    DiagnosticSeverity::Warning => (SignalTone::Warning, "WRN"),
                };
                let mut drow = row![
                    signal_badge(p, tone, tag.to_owned()),
                    text(diag.message.clone())
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);
                if let Some(nid) = diag.node_id {
                    drow = drow.push(
                        button(
                            text("FOCUS")
                                .font(FONT_MONO_BOLD)
                                .size(9)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::ghost_button_style(p))
                        .padding([2, 6])
                        .on_press(Message::EditorFocusDiagnosticNode(nid)),
                    );
                }
                diag_body = diag_body.push(drow);
            }
        }
        diag_col = diag_col.push(container(diag_body).padding([10, 12]));
        sections = sections.push(diag_col);

        // 3. Live Export & Import Panel.
        let export_title = match (ed.domain, ed.export_format) {
            (EditorDomain::Lattice, ExportFormat::Json) => "LATTICE WORKFLOW JSON",
            (EditorDomain::Lattice, ExportFormat::Nickel | ExportFormat::Markdown) => {
                "LATTICE NICKEL (.NCL)"
            }
            (EditorDomain::Cairn, ExportFormat::Json) => "CAIRN GRAPH JSON",
            (EditorDomain::Cairn, ExportFormat::Markdown | ExportFormat::Nickel) => {
                "CAIRN MARKDOWN (PROPOSAL / TASKS)"
            }
        };
        let export_actions: Vec<Element<'_, Message>> = vec![
            button(
                text("COPY")
                    .font(FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([4, 8])
            .on_press(Message::EditorCopyExport)
            .into(),
            button(
                text("SAVE FILE")
                    .font(FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([4, 8])
            .on_press(Message::EditorSaveExport)
            .into(),
            button(
                text(if self.editor_import_open {
                    "HIDE IMPORT"
                } else {
                    "IMPORT JSON"
                })
                .font(FONT_MONO_BOLD)
                .size(9)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, self.editor_import_open))
            .padding([4, 8])
            .on_press(Message::EditorToggleImportBox)
            .into(),
        ];

        let mut export_body =
            column![wrap_row(export_actions).spacing(6.0).line_spacing(4.0)].spacing(8);

        if self.editor_import_open {
            export_body = export_body.push(
                row![
                    text_input("Paste Lattice or Cairn JSON…", &self.editor_import_draft)
                        .style(theme::input_style(p))
                        .on_input(Message::EditorImportDraftChanged)
                        .padding([5, 8])
                        .size(10)
                        .width(Length::Fill),
                    button(
                        text("APPLY")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::primary_button_style(p))
                    .padding([5, 9])
                    .on_press_maybe(
                        (!self.editor_import_draft.trim().is_empty())
                            .then_some(Message::EditorApplyImportJson),
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );
        }

        let active_fmt = ed.export_format.normalize_for_domain(ed.domain);
        let preview = ed.render_export_preview();
        export_body = export_body.push(
            container(
                scrollable(
                    container(
                        text(preview)
                            .font(FONT_MONO)
                            .size(10)
                            .color(EDITOR_FG)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                    )
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 10.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .width(Length::Fill),
                )
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new()
                        .width(4)
                        .scroller_width(4)
                        .spacing(2),
                ))
                .style(theme::sidebar_scrollable_style())
                .width(Length::Fill)
                .height(Length::Fixed(210.0)),
            )
            .padding(10)
            .width(Length::Fill)
            .style(theme::terminal_panel_style()),
        );

        let export_sec = column![
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            panel_header(p, export_title, active_fmt.label()),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(export_body).padding([10, 12]),
        ]
        .width(Length::Fill);

        sections = sections.push(export_sec);

        // Suppress unused import warning on EDITOR_MUTED if theme layout adjusts.
        let _ = EDITOR_MUTED;
        sections.into()
    }
}
