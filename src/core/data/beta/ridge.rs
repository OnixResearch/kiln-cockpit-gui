//! Merge-train policy summary, next-batch preview, conflict locations, and lifecycle events.

/// Read-only merge train policy summary parsed from `GET /v1/merge-train/status`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainPolicySummaryView::empty")]
pub struct MergeTrainPolicySummaryView {
    pub grouping_mode: String,
    pub max_batch_size: usize,
    pub batch_wait_ms: u64,
    pub green_window_ms: u64,
    pub max_conflict_iterations: u32,
    pub max_fifo_skips: u32,
    pub allowlist_rules_count: usize,
    pub allowlist_rules: Vec<super::anvil::MergeTrainAllowlistRuleView>,
}

impl MergeTrainPolicySummaryView {
    const fn empty() -> Self {
        Self {
            grouping_mode: String::new(),
            max_batch_size: 0,
            batch_wait_ms: 0,
            green_window_ms: 0,
            max_conflict_iterations: 0,
            max_fifo_skips: 0,
            allowlist_rules_count: 0,
            allowlist_rules: Vec::new(),
        }
    }
}

/// One queued PR skipped during conflict-aware next-batch selection preview.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainSkippedPrPreviewView::empty")]
pub struct MergeTrainSkippedPrPreviewView {
    pub pr_number: u64,
    pub overlapping_paths: Vec<String>,
    pub overlapping_prs: Vec<u64>,
    pub fifo_skips: u32,
    pub is_barrier: bool,
}

impl MergeTrainSkippedPrPreviewView {
    const fn empty() -> Self {
        Self {
            pr_number: 0,
            overlapping_paths: Vec::new(),
            overlapping_prs: Vec::new(),
            fifo_skips: 0,
            is_barrier: false,
        }
    }
}

/// Pure preview of the next speculative batch selected from the queue.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainNextBatchPreviewView::empty")]
pub struct MergeTrainNextBatchPreviewView {
    pub planned_prs: Vec<u64>,
    pub skipped_prs: Vec<MergeTrainSkippedPrPreviewView>,
    pub barrier_pr: Option<u64>,
    pub wait_remaining_ms: u64,
    pub flush_ready: bool,
}

impl MergeTrainNextBatchPreviewView {
    const fn empty() -> Self {
        Self {
            planned_prs: Vec::new(),
            skipped_prs: Vec::new(),
            barrier_pr: None,
            wait_remaining_ms: 0,
            flush_ready: false,
        }
    }
}

/// One conflicted file location reported inside a merge train lifecycle event.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
pub struct MergeTrainConflictLocationView {
    pub path: String,
    #[serde(default = "crate::core::schema::none_option")]
    pub line: Option<u32>,
}

/// One structured merge train lifecycle event for the audit feed.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "MergeTrainEventView::empty")]
pub struct MergeTrainEventView {
    pub schema_version: u16,
    pub kind: String,
    pub repository: String,
    pub target_branch: String,
    pub timestamp_ms: u64,
    pub batch_id: Option<String>,
    pub pr_numbers: Vec<u64>,
    pub landed_sha: Option<String>,
    pub base_sha: Option<String>,
    pub conflicts: Vec<MergeTrainConflictLocationView>,
    pub actor: Option<String>,
    pub details: Option<String>,
}

impl MergeTrainEventView {
    const fn empty() -> Self {
        Self {
            schema_version: 0,
            kind: String::new(),
            repository: String::new(),
            target_branch: String::new(),
            timestamp_ms: 0,
            batch_id: None,
            pr_numbers: Vec::new(),
            landed_sha: None,
            base_sha: None,
            conflicts: Vec::new(),
            actor: None,
            details: None,
        }
    }
}
