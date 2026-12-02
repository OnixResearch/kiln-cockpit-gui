//! Pure row filtering, event ordering, badge classification, and path clipping helpers.

pub(crate) fn clip_middle(raw: &str, max_chars: usize) -> String {
    let count = raw.chars().count();
    if count <= max_chars || max_chars < 6 {
        return raw.to_owned();
    }
    let tail_len = max_chars - 3;
    let tail: String = raw.chars().skip(count - tail_len).collect();
    format!("...{tail}")
}

/// Filter unified merge queue rows by active filter chip, global text query, and 8h green window.
pub(crate) fn filter_merge_queue_rows<'a>(
    rows: &'a [crate::core::MergeQueueUnifiedRow],
    chip: crate::core::MergeQueueFilter,
    text_filter: &str,
    now_ms: u64,
    green_window_ms: u64,
) -> Vec<&'a crate::core::MergeQueueUnifiedRow> {
    rows.iter()
        .filter(|row| {
            let is_chip_ok = match chip {
                crate::core::MergeQueueFilter::All => true,
                crate::core::MergeQueueFilter::InFlight => row.kind.is_in_flight(),
                crate::core::MergeQueueFilter::Queued => !row.kind.is_in_flight(),
                crate::core::MergeQueueFilter::Skipped => {
                    matches!(
                        row.kind,
                        crate::core::MergeQueueRowKind::Skipped
                            | crate::core::MergeQueueRowKind::Barrier
                    ) || row.entry.fifo_skips > 0
                }
                crate::core::MergeQueueFilter::GreenUnder2h => {
                    let f = crate::core::compute_green_freshness(
                        row.entry.last_green_ms,
                        now_ms,
                        green_window_ms,
                    );
                    f.expired || f.remaining_ms < crate::core::MERGE_TRAIN_GREEN_WARN_MS
                }
            };
            is_chip_ok && crate::core::merge_train_entry_matches_filter(&row.entry, text_filter)
        })
        .collect()
}

/// Return recent merge-train events ordered newest-first for the live audit feed.
pub(crate) fn order_recent_events_newest_first(
    events: &[crate::core::MergeTrainEventView],
) -> Vec<&crate::core::MergeTrainEventView> {
    let mut ordered: Vec<(usize, &crate::core::MergeTrainEventView)> =
        events.iter().enumerate().collect();
    ordered.sort_by(|(idx_a, a), (idx_b, b)| {
        b.timestamp_ms
            .cmp(&a.timestamp_ms)
            .then_with(|| idx_b.cmp(idx_a))
    });
    ordered.into_iter().map(|(_, ev)| ev).collect()
}

/// Classify a merge train lifecycle event kind into its badge label & tone.
pub(crate) fn classify_merge_train_event_badge(
    kind: &str,
) -> (&'static str, crate::theme::SignalTone) {
    match kind.trim().to_ascii_lowercase().as_str() {
        "batch_landed" => ("LANDED", crate::theme::SignalTone::Success),
        "batch_planned" => ("PLANNED", crate::theme::SignalTone::Info),
        "enqueued" => ("ENQUEUED", crate::theme::SignalTone::Info),
        "mechanical_regenerated" => ("MECH_REGEN", crate::theme::SignalTone::Info),
        "batch_failed_bisecting" => ("BISECT", crate::theme::SignalTone::Warning),
        "target_moved" => ("DRIFT", crate::theme::SignalTone::Warning),
        "paused" => ("PAUSED", crate::theme::SignalTone::Warning),
        "resumed" => ("RESUMED", crate::theme::SignalTone::Success),
        "culprit_ejected" => ("EJECTED", crate::theme::SignalTone::Danger),
        "logic_conflict_kickback" => ("KICKBACK", crate::theme::SignalTone::Danger),
        "auto_dequeued" => ("SYNC_DEQ", crate::theme::SignalTone::Warning),
        "dequeued" => ("DEQUEUED", crate::theme::SignalTone::Warning),
        _ => ("EVENT", crate::theme::SignalTone::Queued),
    }
}
