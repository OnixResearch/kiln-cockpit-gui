//! Unit tests for merge-queue row filtering, event ordering, and bisect canvas hitboxes.

fn sample_entry(
    pr: u16,
    author: &str,
    last_green_ms: u64,
    fifo_skips: u32,
) -> crate::core::MergeTrainEntryView {
    crate::core::MergeTrainEntryView {
        position: usize::from(pr),
        pr_number: u64::from(pr),
        repository: "onixresearch/kiln".to_owned(),
        target_branch: "dev".to_owned(),
        head_sha: format!("deadbeef{pr:04}"),
        change_id: None,
        author: author.to_owned(),
        reviewed: true,
        status: "queued".to_owned(),
        last_green_ms,
        enqueued_at_ms: 1_000,
        touched_paths: vec![format!("src/pr_{pr}.rs")],
        fifo_skips,
    }
}

fn sample_filter_status(now_ms: u64) -> crate::core::MergeTrainStatusView {
    crate::core::MergeTrainStatusView {
        target_branch: "dev".to_owned(),
        active_batch_id: Some("mtb-1".to_owned()),
        active_batch_prs: vec![401],
        active_batch: Some(crate::core::MergeTrainActiveBatchView {
            batch_id: "mtb-1".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            base_sha: "aaaa1111".to_owned(),
            entries: vec![sample_entry(401, "britton", now_ms - 1_000_000, 0)],
            planned_at_ms: 1_000,
            is_bisect_probe: false,
            conflict_iterations: 1,
        }),
        queue: vec![
            sample_entry(406, "bob", now_ms - 1_000_000, 0),
            sample_entry(407, "alice", now_ms - (7 * 3_600_000), 2),
            sample_entry(409, "dave", now_ms - (7 * 3_600_000 + 2_400_000), 3),
        ],
        policy: Some(crate::core::MergeTrainPolicySummaryView {
            grouping_mode: "conflict_aware".to_owned(),
            max_fifo_skips: 3,
            green_window_ms: crate::core::DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
            ..crate::core::MergeTrainPolicySummaryView::default()
        }),
        next_batch_preview: Some(crate::core::MergeTrainNextBatchPreviewView {
            planned_prs: vec![406],
            skipped_prs: vec![crate::core::MergeTrainSkippedPrPreviewView {
                pr_number: 407,
                overlapping_paths: vec!["src/api.rs".to_owned()],
                overlapping_prs: vec![406],
                fifo_skips: 2,
                is_barrier: false,
            }],
            barrier_pr: Some(409),
            wait_remaining_ms: 600_000,
            flush_ready: false,
        }),
        ..crate::core::MergeTrainStatusView::default()
    }
}

fn sample_bisect_status() -> crate::core::MergeTrainStatusView {
    crate::core::MergeTrainStatusView {
        target_branch: "dev".to_owned(),
        active_batch_id: Some("mtb-9".to_owned()),
        active_batch_prs: vec![399],
        active_batch_is_bisect: true,
        bisect: Some(crate::core::MergeTrainBisectView {
            root_batch_id: "mtb-8".to_owned(),
            base_sha: "a1b2c3d4".to_owned(),
            phase: crate::core::MergeTrainBisectPhaseView::PairProbeSecond {
                first: sample_entry(398, "bob", 10_000, 0),
                first_landed_sha: "e4d1c2b3".to_owned(),
                first_completed_at_ms: 11_000,
                first_conflict_iterations: 0,
                second: sample_entry(399, "alice", 10_000, 0),
            },
            deferred: vec![sample_entry(400, "carol", 10_000, 0)],
        }),
        ..crate::core::MergeTrainStatusView::default()
    }
}

#[test]
fn filter_merge_queue_rows_handles_in_flight_queued_skipped_and_green_under_2h() {
    let now_ms = 28_800_000;
    let mt = sample_filter_status(now_ms);
    let unified = crate::core::project_merge_queue_rows(&mt);
    assert_eq!(unified.len(), 4);

    let win = crate::core::DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS;
    let in_flight = super::logic::filter_merge_queue_rows(
        &unified,
        crate::core::MergeQueueFilter::InFlight,
        "",
        now_ms,
        win,
    );
    assert_eq!(in_flight.len(), 1);
    assert_eq!(in_flight.first().map(|r| r.entry.pr_number), Some(401));

    let queued = super::logic::filter_merge_queue_rows(
        &unified,
        crate::core::MergeQueueFilter::Queued,
        "",
        now_ms,
        win,
    );
    assert_eq!(queued.len(), 3);

    let skipped = super::logic::filter_merge_queue_rows(
        &unified,
        crate::core::MergeQueueFilter::Skipped,
        "",
        now_ms,
        win,
    );
    assert_eq!(skipped.len(), 2);

    let green_warn = super::logic::filter_merge_queue_rows(
        &unified,
        crate::core::MergeQueueFilter::GreenUnder2h,
        "",
        now_ms,
        win,
    );
    assert_eq!(green_warn.len(), 2);

    let by_author = super::logic::filter_merge_queue_rows(
        &unified,
        crate::core::MergeQueueFilter::All,
        "alice",
        now_ms,
        win,
    );
    assert_eq!(by_author.len(), 1);
    assert_eq!(by_author.first().map(|r| r.entry.pr_number), Some(407));
}

#[test]
fn recent_events_order_newest_first_and_canvas_hitboxes_include_bisect_lane() {
    let events = vec![
        crate::core::MergeTrainEventView {
            kind: "enqueued".to_owned(),
            timestamp_ms: 1_000,
            ..crate::core::MergeTrainEventView::default()
        },
        crate::core::MergeTrainEventView {
            kind: "batch_landed".to_owned(),
            timestamp_ms: 3_000,
            ..crate::core::MergeTrainEventView::default()
        },
        crate::core::MergeTrainEventView {
            kind: "culprit_ejected".to_owned(),
            timestamp_ms: 2_000,
            ..crate::core::MergeTrainEventView::default()
        },
    ];
    let ordered = super::logic::order_recent_events_newest_first(&events);
    assert_eq!(
        ordered.first().map(|e| e.kind.as_str()),
        Some("batch_landed")
    );
    assert_eq!(
        ordered.get(1).map(|e| e.kind.as_str()),
        Some("culprit_ejected")
    );
    assert_eq!(ordered.get(2).map(|e| e.kind.as_str()), Some("enqueued"));

    let mt = sample_bisect_status();
    let canvas = super::stage::surface::MergeTrainStripCanvas {
        mt: &mt,
        selected_pr: Some(399),
        overlapping_with_selected: std::collections::BTreeSet::new(),
        palette: crate::theme::KilnPalette::dark(),
    };
    let hits = canvas.compute_hitboxes(iced::Size::new(
        960.0,
        super::stage::layout::CANVAS_HEIGHT_BISECT_LANE,
    ));
    assert!(hits.iter().any(|h| h.pr_number == 398));
    assert!(hits.iter().any(|h| h.pr_number == 399));
    assert!(hits.iter().any(|h| h.pr_number == 400));
}

#[test]
fn idle_merge_train_detection_and_lattice_verdict_summary() {
    let idle = crate::core::MergeTrainStatusView {
        target_branch: "main".to_owned(),
        target_base_sha: None,
        ..crate::core::MergeTrainStatusView::default()
    };
    assert!(super::top::banner::is_merge_train_idle(&idle));

    let pending_sha = crate::core::MergeTrainStatusView {
        target_base_sha: Some("pending".to_owned()),
        ..idle.clone()
    };
    assert!(super::top::banner::is_merge_train_idle(&pending_sha));

    let non_idle_sha = crate::core::MergeTrainStatusView {
        target_base_sha: Some("deadbeef".to_owned()),
        ..idle.clone()
    };
    assert!(!super::top::banner::is_merge_train_idle(&non_idle_sha));

    let paused = crate::core::MergeTrainStatusView {
        paused: true,
        ..idle
    };
    assert!(!super::top::banner::is_merge_train_idle(&paused));

    let pulse = crate::core::FleetPulseSnapshot {
        lattice_runs: vec![
            crate::core::LatticeRunSummary {
                workflow: "workflows/kiln-ship-mantle.ncl".to_owned(),
                verdict: "PASS".to_owned(),
                nodes_passed: 9,
                nodes_total: 9,
                ..crate::core::LatticeRunSummary::default()
            },
            crate::core::LatticeRunSummary {
                workflow: "workflows/kiln-coevolution-gate.ncl".to_owned(),
                verdict: "FAILED".to_owned(),
                nodes_passed: 5,
                nodes_total: 6,
                ..crate::core::LatticeRunSummary::default()
            },
        ],
        ..crate::core::FleetPulseSnapshot::default()
    };
    assert_eq!(super::top::banner::summarize_lattice_verdicts(Some(&pulse)), (1, 2));
    assert_eq!(super::top::banner::summarize_lattice_verdicts(None), (0, 0));
}
