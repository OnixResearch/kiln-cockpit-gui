//! Pure spatial topology, viewport camera, alert tiles, and conduit pulse math
//! for the NASA-1975 Factorio/Mindustry-style Kiln Factory Floor.

mod board;
mod lens;
mod nodes;
mod signals;
#[cfg(test)]
mod suite;

pub use board::{ConduitEdge, EntityBlock, EntityId, EntityTone, FloorScene, build_scene};
pub use lens::{
    CameraSpan, ScreenPoint, ViewportCamera, WorldPoint, fit_bounds, hit_test_entity, pan_camera,
    screen_to_world, snap_camera_to_entity, step_camera_ease, world_to_screen, zoom_camera_at,
};
pub use signals::{
    AlertSeverity, AlertTile, ConduitPacket, build_alert_tiles, sample_conduit_packets,
};
