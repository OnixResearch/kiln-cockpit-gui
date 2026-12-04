//! Viewport camera transforms, framing, and world-space hit testing.

impl super::GraphEditorState {
    /// Adjust zoom clamped to `[MIN_ZOOM, MAX_ZOOM]`.
    pub fn set_zoom(&mut self, next_zoom: f32) {
        if !next_zoom.is_finite() {
            return;
        }
        self.zoom = next_zoom.clamp(crate::blueprint::MIN_ZOOM, crate::blueprint::MAX_ZOOM);
    }

    /// Pan camera by screen-space deltas `(dx, dy)`.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.pan_x += dx;
        self.pan_y += dy;
    }

    /// Select `node_id` and pan/center the canvas viewport on that node (used by diagnostic FOCUS).
    pub fn focus_and_center_node(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
        width: f32,
        height: f32,
    ) -> bool {
        let Some((cx, cy)) = self.graph.node(node_id).map(|node| {
            let h = super::super::geom::node_card_height(node);
            (
                node.x as f32 + super::super::defs::limits::NODE_CARD_WIDTH * 0.5,
                node.y as f32 + h * 0.5,
            )
        }) else {
            return false;
        };
        self.select_node(node_id, false);
        if width.is_finite() && height.is_finite() && width > 1.0 && height > 1.0 {
            if self.zoom < 0.75 {
                self.zoom = 0.75;
            }
            self.pan_x = width * 0.5 - cx * self.zoom;
            self.pan_y = height * 0.5 - cy * self.zoom;
        }
        true
    }

    /// Convert world coordinates to screen coordinates inside the canvas.
    #[must_use]
    pub fn world_to_screen(&self, wx: f32, wy: f32) -> (f32, f32) {
        (wx * self.zoom + self.pan_x, wy * self.zoom + self.pan_y)
    }

    /// Convert screen coordinates inside the canvas to world coordinates.
    #[must_use]
    pub fn screen_to_world(&self, sx: f32, sy: f32) -> (f32, f32) {
        let z = self.zoom.max(super::super::defs::limits::MIN_ZOOM);
        ((sx - self.pan_x) / z, (sy - self.pan_y) / z)
    }

    /// Center and scale the viewport to fit all nodes cleanly inside `(width, height)`.
    pub fn fit_to_viewport(&mut self, width: f32, height: f32) {
        let padding = crate::blueprint::FIT_VIEW_PADDING;
        if self.graph.node_count() == 0
            || !width.is_finite()
            || !height.is_finite()
            || width <= 1.0
            || height <= 1.0
        {
            self.pan_x = padding;
            self.pan_y = padding;
            self.zoom = 1.0;
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for node in self.graph.nodes() {
            let x = node.x as f32;
            let y = node.y as f32;
            let h = super::super::geom::node_card_height(node);
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + super::super::defs::limits::NODE_CARD_WIDTH);
            max_y = max_y.max(y + h);
        }

        let content_w = (max_x - min_x).max(1.0);
        let content_h = (max_y - min_y).max(1.0);
        let avail_w = (width - padding * 2.0).max(80.0);
        let avail_h = (height - padding * 2.0).max(80.0);

        let scale = (avail_w / content_w)
            .min(avail_h / content_h)
            .clamp(super::super::defs::limits::MIN_ZOOM, 1.15);
        self.zoom = scale;
        let scaled_w = content_w * scale;
        let scaled_h = content_h * scale;
        // Center when the graph fits inside the viewport; when clamped at
        // MIN_ZOOM on a large graph (e.g. a 125-node Cairn project), anchor
        // the top-left corner at `padding` so root nodes stay visible instead
        // of panning off-screen to negative coordinates.
        self.pan_x = if scaled_w + padding * 2.0 <= width {
            (width - scaled_w) * 0.5 - min_x * scale
        } else {
            padding - min_x * scale
        };
        // Cap vertical top inset at `padding` so short graphs sit near the top
        // of the canvas and remain visible above the fold on compact 800x600
        // stacked viewports instead of floating below the fold.
        let top_offset = if scaled_h + padding * 2.0 <= height {
            ((height - scaled_h) * 0.5).min(padding)
        } else if scaled_h < height {
            ((height - scaled_h) * 0.5).max(16.0)
        } else {
            padding
        };
        self.pan_y = top_offset - min_y * scale;
    }

    /// Hit test a port socket at world coordinates `(wx, wy)` within `radius` world units.
    #[must_use]
    pub fn hit_test_port(
        &self,
        wx: f32,
        wy: f32,
        radius: f32,
    ) -> Option<(
        rat_nodegraph::model::NodeId,
        rat_nodegraph::model::PortId,
        rat_nodegraph::model::PortDirection,
    )> {
        let r2 = radius * radius;
        for node in self.graph.nodes() {
            for port in node.input_ports.iter().chain(node.output_ports.iter()) {
                if let Some((px, py)) = super::super::geom::port_world_position(node, port.id) {
                    let dx = wx - px;
                    let dy = wy - py;
                    if dx * dx + dy * dy <= r2 {
                        return Some((node.id, port.id, port.direction));
                    }
                }
            }
        }
        None
    }

    /// Hit test a node card rectangle at world coordinates `(wx, wy)`.
    #[must_use]
    pub fn hit_test_node(&self, wx: f32, wy: f32) -> Option<rat_nodegraph::model::NodeId> {
        let mut hit = None;
        for node in self.graph.nodes() {
            let x = node.x as f32;
            let y = node.y as f32;
            let h = super::super::geom::node_card_height(node);
            if wx >= x
                && wx <= x + super::super::defs::limits::NODE_CARD_WIDTH
                && wy >= y
                && wy <= y + h
            {
                hit = Some(node.id);
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fit_to_viewport_keeps_short_graph_visible_above_compact_fold() {
        let ed = super::super::GraphEditorState::new_lattice_template();
        let min_y = ed
            .graph()
            .nodes()
            .map(|n| ed.world_to_screen(n.x as f32, n.y as f32).1)
            .fold(f32::INFINITY, f32::min);
        assert!(
            (0.0..=crate::blueprint::FIT_VIEW_PADDING + 12.0).contains(&min_y),
            "short starter graph must anchor near top of canvas so 800x600 stacked viewports show nodes above fold (min_y={min_y})"
        );
    }
}
