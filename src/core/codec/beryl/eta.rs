//! Merge-queue badge, green-CI freshness math, path overlap, and compact time formatters.

const BASIS_POINTS_MAX_U16: u16 = 10_000;
const BASIS_POINTS_PER_PERCENT: f32 = 100.0_f32;

/// Format the compact sidebar badge for [`crate::core::CockpitTab::MergeQueue`]:
/// `PAUSED`, `BISECT`, or `<in_flight>+<queued>`.
#[must_use]
pub fn format_merge_queue_sidebar_badge(mt: Option<&crate::core::MergeTrainStatusView>) -> String {
    let Some(mt) = mt else {
        return "-".to_owned();
    };
    if mt.paused {
        return "PAUSED".to_owned();
    }
    if mt.bisect.is_some() || mt.bisect_phase.is_some() || mt.active_batch_is_bisect {
        return "BISECT".to_owned();
    }
    let in_flight = super::zeta::merge_train_in_flight_count(mt);
    let queued = mt.queue.len();
    format!("{in_flight}+{queued}")
}

/// Compute 8-hour CI green freshness progress and severity (`Warning < 2h`, `Danger < 30m`).
#[must_use]
pub fn compute_green_freshness(
    last_green_ms: u64,
    now_ms: u64,
    green_window_ms: u64,
) -> crate::core::GreenFreshnessView {
    let window_ms = if green_window_ms == 0 {
        crate::core::DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS
    } else {
        green_window_ms
    };
    if last_green_ms == 0 {
        return crate::core::GreenFreshnessView {
            age_ms: window_ms,
            window_ms,
            remaining_ms: 0,
            used_pct: 100.0,
            bar_pct: 100.0,
            tone: crate::core::SignalTone::Danger,
            expired: true,
        };
    }
    let age_ms = now_ms.saturating_sub(last_green_ms);
    let remaining_ms = window_ms.saturating_sub(age_ms);
    let is_expired = remaining_ms == 0;
    let bps_u128 = u128::from(age_ms.min(window_ms))
        .saturating_mul(u128::from(BASIS_POINTS_MAX_U16))
        .checked_div(u128::from(window_ms))
        .unwrap_or(u128::from(BASIS_POINTS_MAX_U16));
    let bps = match u16::try_from(bps_u128) {
        Ok(val) => val,
        Err(_) => BASIS_POINTS_MAX_U16,
    };
    let used_pct = f32::from(bps) / BASIS_POINTS_PER_PERCENT;
    let (tone, bar_pct) = if is_expired || remaining_ms < crate::core::MERGE_TRAIN_GREEN_DANGER_MS {
        (crate::core::SignalTone::Danger, used_pct.max(92.0))
    } else if remaining_ms < crate::core::MERGE_TRAIN_GREEN_WARN_MS {
        (crate::core::SignalTone::Warning, used_pct.clamp(75.0, 89.0))
    } else {
        (crate::core::SignalTone::Success, used_pct.min(74.0))
    };
    crate::core::GreenFreshnessView {
        age_ms,
        window_ms,
        remaining_ms,
        used_pct,
        bar_pct,
        tone,
        expired: is_expired,
    }
}

/// Classify every touched path on `pr_number` as either allowlisted mechanical
/// (`[AUTOFIX: <regenerator_id>]`) or non-mechanical (with sorted overlapping PR numbers).
#[must_use]
pub fn classify_pr_touched_paths(
    pr_number: u64,
    paths: &[String],
    all_rows: &[crate::core::MergeQueueUnifiedRow],
    allowlist: &[crate::core::MergeTrainAllowlistRuleView],
) -> Vec<crate::core::PathOverlapInfo> {
    paths
        .iter()
        .map(|path| {
            if let Some(rule) = allowlist.iter().find(|r| r.matcher.matches_path(path)) {
                return crate::core::PathOverlapInfo {
                    path: path.clone(),
                    autofix_regenerator: Some(rule.regenerator_id.clone()),
                    overlapping_prs: Vec::new(),
                };
            }
            let mut overlapping_prs: Vec<u64> = all_rows
                .iter()
                .filter(|row| row.entry.pr_number != pr_number)
                .filter(|row| row.entry.touched_paths.iter().any(|other| other == path))
                .map(|row| row.entry.pr_number)
                .collect();
            overlapping_prs.sort_unstable();
            overlapping_prs.dedup();
            crate::core::PathOverlapInfo {
                path: path.clone(),
                autofix_regenerator: None,
                overlapping_prs,
            }
        })
        .collect()
}

/// Format a millisecond duration compactly (e.g. `0s`, `42s`, `11m40s`, `6h42m`).
#[must_use]
pub fn format_compact_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1_000;
    let hours = total_secs / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}h{mins:02}m")
    } else if mins > 0 {
        format!("{mins}m{secs:02}s")
    } else {
        format!("{secs}s")
    }
}

/// Format a Unix epoch millisecond timestamp as `HH:MM:SS` UTC for audit event rows.
#[must_use]
pub fn format_utc_hms_ms(timestamp_ms: u64) -> String {
    let secs_of_day = (timestamp_ms / 1_000) % 86_400;
    let hours = secs_of_day / 3_600;
    let mins = (secs_of_day % 3_600) / 60;
    let secs = secs_of_day % 60;
    format!("{hours:02}:{mins:02}:{secs:02}")
}
