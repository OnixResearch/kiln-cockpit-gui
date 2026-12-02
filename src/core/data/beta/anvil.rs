//! Merge-train metrics, entries, batches, bisection, and allowlist views.

/// Cumulative counters returned inside `GET /v1/merge-train/status`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainMetricsView::empty")]
pub struct MergeTrainMetricsView {
    pub enqueued_total: u64,
    pub landed_total: u64,
    pub auto_dequeued_sync_total: u64,
    pub mechanical_autofix_total: u64,
    pub logic_kickback_total: u64,
    pub batch_ci_runs_total: u64,
    pub bisect_ejected_total: u64,
    pub interacting_pair_ejected_total: u64,
    pub target_drift_invalidations_total: u64,
    pub total_wait_ms: u64,
    pub conflict_iterations_total: u64,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub conflict_aware_reorders_total: u64,
}

impl MergeTrainMetricsView {
    const fn empty() -> Self {
        Self {
            enqueued_total: 0,
            landed_total: 0,
            auto_dequeued_sync_total: 0,
            mechanical_autofix_total: 0,
            logic_kickback_total: 0,
            batch_ci_runs_total: 0,
            bisect_ejected_total: 0,
            interacting_pair_ejected_total: 0,
            target_drift_invalidations_total: 0,
            total_wait_ms: 0,
            conflict_iterations_total: 0,
            conflict_aware_reorders_total: 0,
        }
    }
}

/// One pull request inside the merge train (`GET /v1/merge-train/status`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainEntryView::empty")]
pub struct MergeTrainEntryView {
    pub position: usize,
    pub pr_number: u64,
    pub repository: String,
    pub target_branch: String,
    pub head_sha: String,
    pub change_id: Option<String>,
    pub author: String,
    pub reviewed: bool,
    pub status: String,
    pub last_green_ms: u64,
    pub enqueued_at_ms: u64,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub touched_paths: Vec<String>,
    #[serde(default = "crate::core::schema::zero_u32")]
    pub fifo_skips: u32,
}

impl MergeTrainEntryView {
    const fn empty() -> Self {
        Self {
            position: 0,
            pr_number: 0,
            repository: String::new(),
            target_branch: String::new(),
            head_sha: String::new(),
            change_id: None,
            author: String::new(),
            reviewed: false,
            status: String::new(),
            last_green_ms: 0,
            enqueued_at_ms: 0,
            touched_paths: Vec::new(),
            fifo_skips: 0,
        }
    }
}

/// Active speculative batch in flight on the merge train.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainActiveBatchView::empty")]
pub struct MergeTrainActiveBatchView {
    pub batch_id: String,
    pub repository: String,
    pub target_branch: String,
    pub base_sha: String,
    pub entries: Vec<MergeTrainEntryView>,
    pub planned_at_ms: u64,
    pub is_bisect_probe: bool,
    pub conflict_iterations: u32,
}

impl MergeTrainActiveBatchView {
    const fn empty() -> Self {
        Self {
            batch_id: String::new(),
            repository: String::new(),
            target_branch: String::new(),
            base_sha: String::new(),
            entries: Vec::new(),
            planned_at_ms: 0,
            is_bisect_probe: false,
            conflict_iterations: 0,
        }
    }
}

/// Structured binary-split / pair-probe bisection phase.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MergeTrainBisectPhaseView {
    ProbingLeft {
        left: Vec<MergeTrainEntryView>,
        right: Vec<MergeTrainEntryView>,
    },
    ProbingRight {
        right: Vec<MergeTrainEntryView>,
    },
    PairProbeFirst {
        first: MergeTrainEntryView,
        second: MergeTrainEntryView,
    },
    PairProbeSecond {
        first: MergeTrainEntryView,
        first_landed_sha: String,
        first_completed_at_ms: u64,
        first_conflict_iterations: u32,
        second: MergeTrainEntryView,
    },
    Unknown {
        label: String,
    },
}

/// Active binary-split bisection state parsed from `GET /v1/merge-train/status`.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MergeTrainBisectView {
    pub root_batch_id: String,
    pub base_sha: String,
    pub phase: MergeTrainBisectPhaseView,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub deferred: Vec<MergeTrainEntryView>,
}

/// Path matcher for deterministic allowlisting of mechanically regenerable files.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "pattern", rename_all = "snake_case")]
pub enum MergeTrainPathMatchRuleView {
    Exact(String),
    GlobSuffix(String),
    Prefix(String),
}

impl MergeTrainPathMatchRuleView {
    /// Evaluate whether `path` matches this allowlist rule (mirrors `kiln-review-core`).
    #[must_use]
    pub fn matches_path(&self, path: &str) -> bool {
        match self {
            Self::Exact(exact) => path == exact,
            Self::GlobSuffix(pattern) => {
                let suffix = pattern.strip_prefix('*').unwrap_or(pattern);
                !suffix.is_empty() && path.ends_with(suffix)
            }
            Self::Prefix(prefix) => {
                if prefix.ends_with('/') {
                    path.starts_with(prefix)
                } else {
                    path == prefix
                        || (path.starts_with(prefix)
                            && path.as_bytes().get(prefix.len()) == Some(&b'/'))
                }
            }
        }
    }
}

/// One allowlisted mechanical regenerator rule.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
pub struct MergeTrainAllowlistRuleView {
    pub matcher: MergeTrainPathMatchRuleView,
    pub regenerator_id: String,
}
