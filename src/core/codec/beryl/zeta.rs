//! Merge-queue row projection and deduplicated in-flight counter.

const MAX_PROJECTED_QUEUE_ROWS: usize = 4_096;

struct RowCollector {
    rows: Vec<crate::core::MergeQueueUnifiedRow>,
    seen_prs: Vec<u64>,
}

impl RowCollector {
    fn with_capacity(cap: usize) -> Self {
        let bounded = cap.min(MAX_PROJECTED_QUEUE_ROWS);
        Self {
            rows: Vec::with_capacity(bounded),
            seen_prs: Vec::with_capacity(bounded),
        }
    }

    fn push_in_flight(
        &mut self,
        entry: &crate::core::MergeTrainEntryView,
        kind: crate::core::MergeQueueRowKind,
        batch_id: Option<String>,
    ) {
        if self.rows.len() >= MAX_PROJECTED_QUEUE_ROWS || self.seen_prs.contains(&entry.pr_number) {
            return;
        }
        self.seen_prs.push(entry.pr_number);
        self.rows.push(crate::core::MergeQueueUnifiedRow {
            kind,
            position: None,
            entry: entry.clone(),
            overlapping_paths: Vec::new(),
            overlapping_prs: Vec::new(),
            is_barrier: false,
            will_unwind_on_eject: true,
            batch_id,
        });
    }
}

fn append_active_batch_rows(mt: &crate::core::MergeTrainStatusView, collector: &mut RowCollector) {
    if let Some(batch) = &mt.active_batch {
        let kind = if batch.is_bisect_probe {
            crate::core::MergeQueueRowKind::Bisecting
        } else {
            crate::core::MergeQueueRowKind::Testing
        };
        for entry in &batch.entries {
            collector.push_in_flight(entry, kind, Some(batch.batch_id.clone()));
        }
        return;
    }
    if mt.active_batch_prs.is_empty() {
        return;
    }
    let kind = if mt.active_batch_is_bisect {
        crate::core::MergeQueueRowKind::Bisecting
    } else {
        crate::core::MergeQueueRowKind::Testing
    };
    for &pr_number in &mt.active_batch_prs {
        let entry = mt
            .queue
            .iter()
            .find(|q| q.pr_number == pr_number)
            .cloned()
            .unwrap_or_else(|| crate::core::MergeTrainEntryView {
                pr_number,
                repository: mt.repository.clone().unwrap_or_default(),
                target_branch: mt.target_branch.clone(),
                status: if mt.active_batch_is_bisect {
                    "bisecting".to_owned()
                } else {
                    "testing".to_owned()
                },
                ..crate::core::MergeTrainEntryView::default()
            });
        collector.push_in_flight(&entry, kind, mt.active_batch_id.clone());
    }
}

fn append_bisect_rows(mt: &crate::core::MergeTrainStatusView, collector: &mut RowCollector) {
    let Some(bisect) = &mt.bisect else {
        return;
    };
    let bisect_batch_id = if bisect.root_batch_id.is_empty() {
        mt.active_batch_id.clone()
    } else {
        Some(bisect.root_batch_id.clone())
    };
    match &bisect.phase {
        crate::core::MergeTrainBisectPhaseView::ProbingLeft { left, right } => {
            for entry in left {
                collector.push_in_flight(
                    entry,
                    crate::core::MergeQueueRowKind::Bisecting,
                    bisect_batch_id.clone(),
                );
            }
            for entry in right {
                collector.push_in_flight(
                    entry,
                    crate::core::MergeQueueRowKind::Deferred,
                    bisect_batch_id.clone(),
                );
            }
        }
        crate::core::MergeTrainBisectPhaseView::ProbingRight { right } => {
            for entry in right {
                collector.push_in_flight(
                    entry,
                    crate::core::MergeQueueRowKind::Bisecting,
                    bisect_batch_id.clone(),
                );
            }
        }
        crate::core::MergeTrainBisectPhaseView::PairProbeFirst { first, second } => {
            collector.push_in_flight(
                first,
                crate::core::MergeQueueRowKind::Bisecting,
                bisect_batch_id.clone(),
            );
            collector.push_in_flight(
                second,
                crate::core::MergeQueueRowKind::Deferred,
                bisect_batch_id.clone(),
            );
        }
        crate::core::MergeTrainBisectPhaseView::PairProbeSecond { first, second, .. } => {
            collector.push_in_flight(
                first,
                crate::core::MergeQueueRowKind::Bisecting,
                bisect_batch_id.clone(),
            );
            collector.push_in_flight(
                second,
                crate::core::MergeQueueRowKind::Bisecting,
                bisect_batch_id.clone(),
            );
        }
        crate::core::MergeTrainBisectPhaseView::Unknown { .. } => {}
    }
    for entry in &bisect.deferred {
        collector.push_in_flight(
            entry,
            crate::core::MergeQueueRowKind::Deferred,
            bisect_batch_id.clone(),
        );
    }
}

fn append_queued_rows(mt: &crate::core::MergeTrainStatusView, collector: &mut RowCollector) {
    let max_fifo_skips = mt
        .policy
        .as_ref()
        .map(|p| p.max_fifo_skips)
        .filter(|&n| n > 0)
        .unwrap_or(crate::core::DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS);
    let is_conflict_aware = mt
        .policy
        .as_ref()
        .is_none_or(|p| !p.grouping_mode.eq_ignore_ascii_case("strict_fifo"));
    let preview = mt.next_batch_preview.as_ref();
    for (idx, entry) in mt.queue.iter().enumerate() {
        if collector.rows.len() >= MAX_PROJECTED_QUEUE_ROWS
            || collector.seen_prs.contains(&entry.pr_number)
        {
            continue;
        }
        collector.seen_prs.push(entry.pr_number);
        let position = if entry.position > 0 {
            entry.position
        } else {
            idx + 1
        };
        let skip_info = preview.and_then(|p| {
            p.skipped_prs
                .iter()
                .find(|s| s.pr_number == entry.pr_number)
        });
        let is_barrier_from_preview = preview
            .is_some_and(|p| p.barrier_pr == Some(entry.pr_number))
            || skip_info.is_some_and(|s| s.is_barrier);
        let is_barrier_from_skips =
            is_conflict_aware && max_fifo_skips > 0 && entry.fifo_skips >= max_fifo_skips;
        let is_barrier = is_barrier_from_preview || is_barrier_from_skips;
        let kind = if is_barrier {
            crate::core::MergeQueueRowKind::Barrier
        } else if skip_info.is_some() {
            crate::core::MergeQueueRowKind::Skipped
        } else {
            crate::core::MergeQueueRowKind::Queued
        };
        collector.rows.push(crate::core::MergeQueueUnifiedRow {
            kind,
            position: Some(position),
            entry: entry.clone(),
            overlapping_paths: skip_info
                .map(|s| s.overlapping_paths.clone())
                .unwrap_or_default(),
            overlapping_prs: skip_info
                .map(|s| s.overlapping_prs.clone())
                .unwrap_or_default(),
            is_barrier,
            will_unwind_on_eject: false,
            batch_id: None,
        });
    }
}

/// Project `active_batch`, `bisect` / `deferred`, and `queue` into a single deduplicated,
/// ordered list of [`crate::core::MergeQueueUnifiedRow`]s so in-flight PRs never disappear
/// into a false empty state when `queue` is empty.
#[must_use]
pub fn project_merge_queue_rows(
    mt: &crate::core::MergeTrainStatusView,
) -> Vec<crate::core::MergeQueueUnifiedRow> {
    let est_cap = mt
        .queue
        .len()
        .saturating_add(mt.active_batch_prs.len())
        .saturating_add(
            mt.active_batch
                .as_ref()
                .map_or(0, |batch| batch.entries.len()),
        )
        .saturating_add(mt.bisect.as_ref().map_or(0, |b| b.deferred.len() + 4));
    let mut collector = RowCollector::with_capacity(est_cap);
    append_active_batch_rows(mt, &mut collector);
    append_bisect_rows(mt, &mut collector);
    append_queued_rows(mt, &mut collector);
    collector.rows
}

/// Count deduplicated in-flight PRs (`active_batch` + `bisect` + `deferred`).
#[must_use]
pub(crate) fn merge_train_in_flight_count(mt: &crate::core::MergeTrainStatusView) -> usize {
    project_merge_queue_rows(mt)
        .iter()
        .filter(|row| row.kind.is_in_flight())
        .count()
}
