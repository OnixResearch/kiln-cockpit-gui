//! Unit tests for pass-5 watch deltas, replay/resync handling, gauge NaN pruning, and freshness.

fn sample_watch_aspen_snapshot(head_rv: u64) -> crate::core::CockpitSnapshot {
    crate::core::CockpitSnapshot {
        machines: vec![crate::core::MachineRow {
            name: "aspen3".to_owned(),
            health: "available".to_owned(),
            cpu_pct: Some(40),
            mem_pct: Some(50),
            gpu_pct: Some(10),
            ..crate::core::MachineRow::default()
        }],
        head_rv,
        observed_at_ms: 10_000,
        ..crate::core::CockpitSnapshot::default()
    }
}

#[test]
fn pass5_watch_cursor_ahead_and_claim_lifecycle() {
    let cursor_ahead_raw = r#"{"error":"cursor rv 999999 exceeds current head rv 1183","code":"fleet_watch_cursor_ahead"}"#;
    let parsed_ahead = crate::core::parse_watch_poll_batch(cursor_ahead_raw);
    assert!(parsed_ahead.as_ref().is_some_and(|b| b.resync_required));

    let mut snap = sample_watch_aspen_snapshot(100);
    let live_claim_add = crate::core::WatchPollBatch {
        head_rv: 101,
        bookmark_rv: 101,
        events: vec![crate::core::WatchEventFrame {
            rv: 101,
            kind: "added".to_owned(),
            resource: "claim".to_owned(),
            key: "a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415".to_owned(),
            payload_json: Some(
                r#"{"identity":"a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415","scope":{"target":{"machine":"aspen3"},"path":"whole"},"holder":{"tool":"onix-deploy","host":"britton-desktop","session":"s1"},"purpose":"deploy","fence":1542,"granted_ms":1000,"expires_ms":9000,"state":"open"}"#
                    .to_owned(),
            ),
        }],
        resync_required: false,
    };
    assert_eq!(
        crate::core::apply_watch_batch(&mut snap, 100, &live_claim_add, 11_000),
        crate::core::DeltaApplyOutcome::Applied {
            cursor_rv: 101,
            deltas_applied: 1,
            bookmark_updated: true,
        }
    );
    assert_eq!(snap.claims.len(), 1);
    assert_eq!(
        snap.claims
            .first()
            .map(|c| crate::core::claim_renew_minutes_for_scope(&c.scope)),
        Some(crate::core::CLAIM_WHOLE_MACHINE_RENEW_MINUTES)
    );

    let claim_released_mod = crate::core::WatchPollBatch {
        head_rv: 102,
        bookmark_rv: 102,
        events: vec![crate::core::WatchEventFrame {
            rv: 102,
            kind: "modified".to_owned(),
            resource: "claim".to_owned(),
            key: "a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415".to_owned(),
            payload_json: Some(
                r#"{"identity":"a86aaa7cbd1a61b0da492469470b0642bdb5498fb2aa2adbb608c1775490a415","state":{"released":{"at_ms":11500,"note":"done"}}}"#
                    .to_owned(),
            ),
        }],
        resync_required: false,
    };
    assert!(matches!(
        crate::core::apply_watch_batch(&mut snap, 101, &claim_released_mod, 12_000),
        crate::core::DeltaApplyOutcome::Applied { cursor_rv: 102, .. }
    ));
    assert!(snap.claims.is_empty());
}

#[test]
fn pass5_watch_machine_drift_replay_and_keepalive() {
    let mut snap = sample_watch_aspen_snapshot(102);
    let live_drift = crate::core::WatchPollBatch {
        head_rv: 103,
        bookmark_rv: 103,
        events: vec![crate::core::WatchEventFrame {
            rv: 103,
            kind: "modified".to_owned(),
            resource: "machine_drift".to_owned(),
            key: "aspen3".to_owned(),
            payload_json: Some(
                r#"{"machine":"aspen3","spec":null,"status":{"machine":"aspen3","observed_rev":"e5b5ed336c3fd91d","observed_generation":0,"conditions":[{"kind":"ready","status":"true","observed_generation":0,"reason":"onix-deploy ready"}]},"drift":{"state":"unknown","reason":"missing machine spec"}}"#
                    .to_owned(),
            ),
        }],
        resync_required: false,
    };
    assert!(matches!(
        crate::core::apply_watch_batch(&mut snap, 102, &live_drift, 13_000),
        crate::core::DeltaApplyOutcome::Applied {
            cursor_rv: 103,
            deltas_applied: 1,
            ..
        }
    ));
    assert_eq!(snap.machines.first().map(|m| m.conditions.len()), Some(1));

    let replayed = crate::core::WatchPollBatch {
        head_rv: 103,
        bookmark_rv: 103,
        events: vec![crate::core::WatchEventFrame {
            rv: 103,
            kind: "deleted".to_owned(),
            resource: "claim".to_owned(),
            key: "abc".to_owned(),
            payload_json: None,
        }],
        resync_required: false,
    };
    assert!(matches!(
        crate::core::apply_watch_batch(&mut snap, 103, &replayed, 14_000),
        crate::core::DeltaApplyOutcome::FullResyncRequired { .. }
    ));

    let keepalive = crate::core::WatchPollBatch {
        head_rv: 103,
        bookmark_rv: 103,
        events: vec![crate::core::WatchEventFrame {
            rv: 103,
            kind: "bookmark".to_owned(),
            resource: "bookmark".to_owned(),
            key: "bookmark".to_owned(),
            payload_json: None,
        }],
        resync_required: false,
    };
    assert_eq!(
        crate::core::apply_watch_batch(&mut snap, 103, &keepalive, 14_500),
        crate::core::DeltaApplyOutcome::Applied {
            cursor_rv: 103,
            deltas_applied: 0,
            bookmark_updated: false,
        }
    );
}

#[test]
fn pass5_watch_resync_resources_and_malformed_payload() {
    let mut snap = sample_watch_aspen_snapshot(103);
    for resource in ["work", "attempt", "approval", "merge_train"] {
        let batch = crate::core::WatchPollBatch {
            head_rv: 104,
            bookmark_rv: 104,
            events: vec![crate::core::WatchEventFrame {
                rv: 104,
                kind: "modified".to_owned(),
                resource: resource.to_owned(),
                key: "k1".to_owned(),
                payload_json: Some("{}".to_owned()),
            }],
            resync_required: false,
        };
        assert!(matches!(
            crate::core::apply_watch_batch(&mut snap, 103, &batch, 15_000),
            crate::core::DeltaApplyOutcome::FullResyncRequired { .. }
        ));
    }
    let malformed = crate::core::WatchPollBatch {
        head_rv: 104,
        bookmark_rv: 104,
        events: vec![crate::core::WatchEventFrame {
            rv: 104,
            kind: "added".to_owned(),
            resource: "claim".to_owned(),
            key: "bad".to_owned(),
            payload_json: Some("{not-json".to_owned()),
        }],
        resync_required: false,
    };
    assert!(matches!(
        crate::core::apply_watch_batch(&mut snap, 103, &malformed, 15_000),
        crate::core::DeltaApplyOutcome::FullResyncRequired { .. }
    ));
    assert_eq!(snap.head_rv, 103);
}

#[test]
fn pass5_gauge_animator_nan_pruning_and_freshness_bounds() {
    let mut snap = sample_watch_aspen_snapshot(103);
    let mut anim = crate::core::GaugeAnimator::default();
    anim.set_targets(&snap.machines);
    assert!(!anim.is_animating());
    if let Some(m) = snap.machines.first_mut() {
        m.cpu_pct = Some(90);
    }
    anim.set_targets(&snap.machines);
    assert!(anim.is_animating());
    anim.step(f32::NAN);
    assert!(anim.display("aspen3", "cpu", 0).is_finite());
    for _ in 0..60 {
        anim.step(crate::core::TARGET_FRAME_SECS);
    }
    assert!(!anim.is_animating());
    if let Some(m) = snap.machines.first_mut() {
        m.cpu_pct = None;
        m.gpu_pct = None;
    }
    anim.set_targets(&snap.machines);
    assert!(!anim.is_animating());
    assert!((anim.display("aspen3", "cpu", 0) - 0.0).abs() < f32::EPSILON);

    assert_eq!(
        crate::core::check_freshness(1_000, 1_000 + crate::core::CONTROL_FRESHNESS_MS),
        Ok(crate::core::CONTROL_FRESHNESS_MS)
    );
    assert!(
        crate::core::check_freshness(1_000, 1_000 + crate::core::CONTROL_FRESHNESS_MS + 1).is_err()
    );
    assert_eq!(crate::core::check_freshness(5_000, 4_000), Ok(0));
}
