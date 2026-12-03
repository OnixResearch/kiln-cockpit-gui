//! Pure viewport camera math: pan, cursor-centered zoom, spring snap, and hit-testing.

const MIN_ZOOM: f32 = 0.45;
const MAX_ZOOM: f32 = 2.25;
const EASE_RATE: f32 = 14.0;
const SETTLE_EPSILON: f32 = 0.25;
const ZOOM_EPSILON: f32 = 0.002;

/// 2D point in schematic world coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldPoint {
    pub x: f32,
    pub y: f32,
}

/// 2D point in canvas screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenPoint {
    pub x: f32,
    pub y: f32,
}

/// Viewport dimensions in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraSpan {
    pub width: f32,
    pub height: f32,
}

/// Pan/zoom camera with smooth exponential target easing for alert-to-entity snaps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportCamera {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub target_pan_x: f32,
    pub target_pan_y: f32,
    pub target_zoom: f32,
    pub initialized: bool,
}

impl Default for ViewportCamera {
    fn default() -> Self {
        Self {
            pan_x: 32.0,
            pan_y: 48.0,
            zoom: 1.0,
            target_pan_x: 32.0,
            target_pan_y: 48.0,
            target_zoom: 1.0,
            initialized: false,
        }
    }
}

/// Project a schematic world point into screen pixels.
#[must_use]
pub fn world_to_screen(cam: &ViewportCamera, pt: WorldPoint) -> ScreenPoint {
    ScreenPoint {
        x: pt.x * cam.zoom + cam.pan_x,
        y: pt.y * cam.zoom + cam.pan_y,
    }
}

/// Project screen pixels back into schematic world coordinates.
#[must_use]
pub fn screen_to_world(cam: &ViewportCamera, pt: ScreenPoint) -> WorldPoint {
    let z = cam.zoom.max(MIN_ZOOM);
    WorldPoint {
        x: (pt.x - cam.pan_x) / z,
        y: (pt.y - cam.pan_y) / z,
    }
}

/// Translate the camera immediately by `(dx, dy)` screen pixels.
pub fn pan_camera(cam: &mut ViewportCamera, dx: f32, dy: f32) {
    if !dx.is_finite() || !dy.is_finite() {
        return;
    }
    cam.pan_x += dx;
    cam.pan_y += dy;
    cam.target_pan_x = cam.pan_x;
    cam.target_pan_y = cam.pan_y;
    cam.initialized = true;
}

/// Zoom smoothly around `anchor` screen pixels while clamping zoom to `[MIN_ZOOM, MAX_ZOOM]`.
pub fn zoom_camera_at(cam: &mut ViewportCamera, anchor: ScreenPoint, factor: f32) {
    if !factor.is_finite() || factor <= 0.0 {
        return;
    }
    let world_before = screen_to_world(cam, anchor);
    let next_zoom = (cam.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    cam.zoom = next_zoom;
    cam.pan_x = anchor.x - world_before.x * next_zoom;
    cam.pan_y = anchor.y - world_before.y * next_zoom;
    cam.target_zoom = cam.zoom;
    cam.target_pan_x = cam.pan_x;
    cam.target_pan_y = cam.pan_y;
    cam.initialized = true;
}

/// Compute a clean fit-all target framing `scene` inside `span` with HUD clearance.
pub fn fit_bounds(cam: &mut ViewportCamera, scene: &super::FloorScene, span: CameraSpan) {
    let usable_w = (span.width - 48.0).max(200.0);
    let usable_h = (span.height - 48.0).max(180.0);
    let scene_w = (scene.max_x - scene.min_x).max(200.0);
    let scene_h = (scene.max_y - scene.min_y).max(180.0);
    let next_zoom = (usable_w / scene_w)
        .min(usable_h / scene_h)
        .clamp(MIN_ZOOM, 1.24);
    let center_x = (scene.min_x + scene.max_x) * 0.5;
    let center_y = (scene.min_y + scene.max_y) * 0.5;
    let target_x = span.width * 0.5 - center_x * next_zoom;
    let target_y = span.height * 0.5 - center_y * next_zoom;
    if !cam.initialized {
        cam.zoom = next_zoom;
        cam.pan_x = target_x;
        cam.pan_y = target_y;
        cam.initialized = true;
    }
    cam.target_zoom = next_zoom;
    cam.target_pan_x = target_x;
    cam.target_pan_y = target_y;
}

/// Set camera easing target centered on `entity_id` (accounting for right inspector width).
pub fn snap_camera_to_entity(
    cam: &mut ViewportCamera,
    scene: &super::FloorScene,
    entity_id: &super::EntityId,
    span: CameraSpan,
) {
    let Some(block) = scene.entities.iter().find(|e| &e.id == entity_id) else {
        return;
    };
    let next_zoom = cam.zoom.clamp(0.95, 1.25);
    let cx = block.x + block.w * 0.5;
    let cy = block.y + block.h * 0.5;
    let focal_x = (span.width - 300.0).max(span.width * 0.45) * 0.5;
    let focal_y = span.height * 0.48;
    cam.target_zoom = next_zoom;
    cam.target_pan_x = focal_x - cx * next_zoom;
    cam.target_pan_y = focal_y - cy * next_zoom;
    cam.initialized = true;
}

/// Advance camera toward its easing target; returns `true` if still animating.
pub fn step_camera_ease(cam: &mut ViewportCamera, dt_secs: f32) -> bool {
    let dt = dt_secs.clamp(0.0, 0.1);
    let alpha = 1.0 - (-EASE_RATE * dt).exp();
    cam.pan_x += (cam.target_pan_x - cam.pan_x) * alpha;
    cam.pan_y += (cam.target_pan_y - cam.pan_y) * alpha;
    cam.zoom += (cam.target_zoom - cam.zoom) * alpha;

    let is_settled = (cam.target_pan_x - cam.pan_x).abs() < SETTLE_EPSILON
        && (cam.target_pan_y - cam.pan_y).abs() < SETTLE_EPSILON
        && (cam.target_zoom - cam.zoom).abs() < ZOOM_EPSILON;
    if is_settled {
        cam.pan_x = cam.target_pan_x;
        cam.pan_y = cam.target_pan_y;
        cam.zoom = cam.target_zoom;
    }
    !is_settled
}

/// Return the topmost entity containing `world` coordinates, if any.
#[must_use]
pub fn hit_test_entity(scene: &super::FloorScene, world: WorldPoint) -> Option<super::EntityId> {
    scene
        .entities
        .iter()
        .rev()
        .find(|e| {
            world.x >= e.x && world.x <= e.x + e.w && world.y >= e.y && world.y <= e.y + e.h
        })
        .map(|e| e.id.clone())
}
