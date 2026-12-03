//! Telemetry ring buffers, drift age labels, and slot labels.

fn machine(name: &str, cpu: Option<u64>, drift: Option<&str>) -> crate::core::MachineRow {
    crate::core::MachineRow {
        name: name.to_owned(),
        cpu_pct: cpu,
        mem_pct: cpu.map(|c| c / 2),
        drift_state: drift.map(ToOwned::to_owned),
        ..crate::core::MachineRow::default()
    }
}

#[test]
fn ring_buffer_is_bounded_ordered_and_clamped() {
    let mut history = crate::core::upgrade::TelemetryHistory::default();
    let capacity = crate::core::upgrade::MAX_SPARK_SAMPLES as u64;
    for tick in 0..(capacity + 5) {
        history.record_snapshot(&[machine("aspen3", Some(tick * 10), None)], 1_000 + tick);
    }
    let cpu = history.cpu_series("aspen3");
    assert_eq!(cpu.len(), crate::core::upgrade::MAX_SPARK_SAMPLES);
    assert_eq!(
        cpu.first().copied(),
        Some(50.0),
        "oldest five evicted, then clamped"
    );
    assert!(cpu.iter().all(|v| (0.0..=100.0).contains(v)));
    assert_eq!(
        history.mem_series("aspen3").len(),
        crate::core::upgrade::MAX_SPARK_SAMPLES
    );
    assert!(history.cpu_series("missing").is_empty());
}

#[test]
fn duplicate_or_stale_snapshots_do_not_append_samples() {
    let mut history = crate::core::upgrade::TelemetryHistory::default();
    let rows = [machine("aspen3", Some(40), None)];
    history.record_snapshot(&rows, 2_000);
    history.record_snapshot(&rows, 2_000);
    history.record_snapshot(&rows, 1_500);
    assert_eq!(history.cpu_series("aspen3"), vec![40.0]);
    history.record_snapshot(&[machine("aspen3", None, None)], 3_000);
    assert_eq!(
        history.cpu_series("aspen3"),
        vec![40.0],
        "missing telemetry is skipped"
    );
}

#[test]
fn departed_hosts_are_pruned() {
    let mut history = crate::core::upgrade::TelemetryHistory::default();
    history.record_snapshot(
        &[
            machine("a", Some(1), Some("drifted")),
            machine("b", Some(2), None),
        ],
        1,
    );
    history.record_snapshot(&[machine("b", Some(3), None)], 2);
    assert!(history.cpu_series("a").is_empty());
    assert!(!history.drift_since_ms.contains_key("a"));
    assert_eq!(history.cpu_series("b"), vec![2.0, 3.0]);
}

#[test]
fn drift_age_tracks_first_observation_and_clears_on_sync() {
    let mut history = crate::core::upgrade::TelemetryHistory::default();
    history.record_snapshot(&[machine("h", Some(1), Some("drifted"))], 1_000);
    history.record_snapshot(&[machine("h", Some(1), Some("degraded"))], 60_000);
    assert_eq!(history.drift_since_ms.get("h"), Some(&1_000));
    assert_eq!(history.drift_age_label("h", 30_000).as_deref(), Some("<1m"));
    assert_eq!(
        history.drift_age_label("h", 1_000 + 4 * 60_000).as_deref(),
        Some("4m")
    );
    assert_eq!(
        history
            .drift_age_label("h", 1_000 + 2 * 3_600_000)
            .as_deref(),
        Some("2h")
    );
    assert_eq!(
        history
            .drift_age_label("h", 1_000 + 3 * 86_400_000)
            .as_deref(),
        Some("3d")
    );
    assert_eq!(
        history.drift_age_label("h", 0).as_deref(),
        Some("<1m"),
        "clock skew saturates"
    );
    history.record_snapshot(&[machine("h", Some(1), Some("in_sync"))], 90_000);
    assert_eq!(history.drift_age_label("h", 100_000), None);
    history.record_snapshot(&[machine("h", Some(1), Some("unknown"))], 95_000);
    assert_eq!(history.drift_age_label("h", 100_000), None);
}

#[test]
fn slot_labels_are_unambiguous() {
    let slots = |free: u64, cap: u64| {
        crate::core::upgrade::format_slots_label(&crate::core::MachineRow {
            free_slots: free,
            cap_slots: cap,
            ..crate::core::MachineRow::default()
        })
    };
    assert_eq!(slots(2, 2), "2/2 FREE");
    assert_eq!(slots(1, 2), "1/2 FREE");
    assert_eq!(slots(0, 0), "0/0 NO SLOTS");
    assert_eq!(slots(9, 2), "2/2 FREE", "free clamps to capacity");
}
