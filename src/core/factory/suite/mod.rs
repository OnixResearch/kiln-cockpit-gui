//! Positive and negative unit tests for the pure spatial factory floor core.

fn sample_snapshot() -> crate::core::CockpitSnapshot {
    crate::core::CockpitSnapshot {
        head_rv: 4749,
        dispatch_state: "running".to_owned(),
        machines: vec![
            crate::core::MachineRow {
                name: "aspen1".to_owned(),
                health: "available".to_owned(),
                free_slots: 0,
                cap_slots: 0,
                cpu_pct: Some(12),
                mem_pct: Some(58),
                drift_state: Some("drifted".to_owned()),
                drift_detail: Some("rev none->8755507c gen 0/32".to_owned()),
                ..crate::core::MachineRow::default()
            },
            crate::core::MachineRow {
                name: "britton-desktop".to_owned(),
                health: "available".to_owned(),
                overloaded: true,
                free_slots: 2,
                cap_slots: 2,
                cpu_pct: Some(98),
                mem_pct: Some(89),
                drift_state: Some("in_sync".to_owned()),
                drift_detail: Some("rev 8755507c gen 0/32".to_owned()),
                ..crate::core::MachineRow::default()
            },
        ],
        ..crate::core::CockpitSnapshot::default()
    }
}

#[test]
fn build_scene_projects_four_columns_and_hit_tests_machine_blocks() {
    let snap = sample_snapshot();
    let mut history = crate::core::upgrade::TelemetryHistory::default();
    history.record_snapshot(&snap.machines, 10_000);
    let scene = super::build_scene(&snap, &history, 70_000);

    let desktop = scene
        .entities
        .iter()
        .find(|e| e.id == super::EntityId::Machine("britton-desktop".to_owned()));
    assert!(desktop.is_some());
    if let Some(block) = desktop {
        assert_eq!(block.tone, super::EntityTone::Danger);
        let hit = super::hit_test_entity(
            &scene,
            super::WorldPoint {
                x: block.x + 12.0,
                y: block.y + 12.0,
            },
        );
        assert_eq!(hit, Some(super::EntityId::Machine("britton-desktop".to_owned())));
    }
    let miss = super::hit_test_entity(&scene, super::WorldPoint { x: -500.0, y: -500.0 });
    assert_eq!(miss, None);
    assert!(scene.conduits.len() >= 5);
}

#[test]
fn camera_zoom_preserves_anchor_and_snap_eases_cleanly() {
    let snap = sample_snapshot();
    let history = crate::core::upgrade::TelemetryHistory::default();
    let scene = super::build_scene(&snap, &history, 10_000);
    let mut cam = super::ViewportCamera::default();
    let span = super::CameraSpan {
        width: 1440.0,
        height: 960.0,
    };
    super::fit_bounds(&mut cam, &scene, span);
    assert!(cam.initialized);

    let anchor = super::ScreenPoint { x: 640.0, y: 400.0 };
    let world_before = super::screen_to_world(&cam, anchor);
    super::zoom_camera_at(&mut cam, anchor, 1.35);
    let world_after = super::screen_to_world(&cam, anchor);
    assert!((world_before.x - world_after.x).abs() < 0.05);
    assert!((world_before.y - world_after.y).abs() < 0.05);

    super::snap_camera_to_entity(
        &mut cam,
        &scene,
        &super::EntityId::Machine("aspen1".to_owned()),
        span,
    );
    let mut is_active = true;
    for _ in 0..80 {
        is_active = super::step_camera_ease(&mut cam, 0.016);
        if !is_active {
            break;
        }
    }
    assert!(!is_active);
}

#[test]
fn alert_tiles_prioritize_danger_before_warning_and_packets_stay_bounded() {
    let snap = sample_snapshot();
    let mut history = crate::core::upgrade::TelemetryHistory::default();
    history.record_snapshot(&snap.machines, 1_000);
    let alerts = super::build_alert_tiles(&snap, &history, 61_000);
    assert!(alerts.len() >= 2);
    assert_eq!(alerts.first().map(|a| a.severity), Some(super::AlertSeverity::Danger));

    let scene = super::build_scene(&snap, &history, 61_000);
    for edge in &scene.conduits {
        let packets = super::sample_conduit_packets(edge, 1.25);
        assert!(packets.len() <= 5);
        for p in &packets {
            assert!(p.x.is_finite());
            assert!(p.y.is_finite());
        }
    }
}
