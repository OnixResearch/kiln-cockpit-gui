//! Bounded mutation audit timeline with query filtering and TSV export.

/// Entries retained before the oldest is evicted.
pub const MAX_AUDIT_ENTRIES: usize = 200;
const EXPORT_HEADER: &str =
    "seq\tat_ms\tactor\taction\ttarget\tfence\trv_before\trv_after\toutcome\tdetail";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditOutcome {
    Succeeded,
    Conflict,
    Failed,
}

impl AuditOutcome {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Conflict => "conflict",
            Self::Failed => "failed",
        }
    }
}

/// One recorded mutation attempt; `seq` is assigned by [`AuditTimeline::record`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditEntry {
    pub seq: u64,
    pub at_ms: u64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub fence: Option<u64>,
    pub rv_before: u64,
    pub rv_after: Option<u64>,
    pub outcome: AuditOutcome,
    pub detail: String,
}

/// Unsequenced audit record handed to [`AuditTimeline::record`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditDraft {
    pub at_ms: u64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub fence: Option<u64>,
    pub rv_before: u64,
    pub rv_after: Option<u64>,
    pub outcome: AuditOutcome,
    pub detail: String,
}

/// Ring buffer of the most recent [`MAX_AUDIT_ENTRIES`] mutation outcomes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AuditTimeline {
    entries: std::collections::VecDeque<AuditEntry>,
    next_seq: u64,
}

fn tsv_field(raw: &str) -> String {
    raw.chars()
        .map(|c| if c == '\t' || c.is_control() { ' ' } else { c })
        .collect()
}

fn opt_u64(raw: Option<u64>) -> String {
    raw.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

impl AuditTimeline {
    /// Append `draft`, evicting the oldest entry at capacity. Returns the assigned sequence.
    pub fn record(&mut self, draft: AuditDraft) -> u64 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        if self.entries.len() >= MAX_AUDIT_ENTRIES {
            let _evicted = self.entries.pop_front();
        }
        self.entries.push_back(AuditEntry {
            seq,
            at_ms: draft.at_ms,
            actor: draft.actor,
            action: draft.action,
            target: draft.target,
            fence: draft.fence,
            rv_before: draft.rv_before,
            rv_after: draft.rv_after,
            outcome: draft.outcome,
            detail: draft.detail,
        });
        seq
    }

    /// Newest-first entries whose actor, action, target, outcome, or detail contains
    /// every whitespace term of `query` (case-insensitive). Empty query returns all.
    #[must_use]
    pub fn filtered(&self, query: &str) -> Vec<&AuditEntry> {
        let lowered = query.trim().to_lowercase();
        let terms: Vec<&str> = lowered.split_whitespace().collect();
        self.entries
            .iter()
            .rev()
            .filter(|entry| {
                let hay = format!(
                    "{} {} {} {} {}",
                    entry.actor,
                    entry.action,
                    entry.target,
                    entry.outcome.label(),
                    entry.detail
                )
                .to_lowercase();
                terms.iter().all(|term| hay.contains(term))
            })
            .collect()
    }

    /// Oldest-first TSV export with a header row; tabs and control characters in
    /// free-text fields are replaced by spaces.
    #[must_use]
    pub fn format_export(&self) -> String {
        let mut out = String::from(EXPORT_HEADER);
        for entry in &self.entries {
            out.push('\n');
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                entry.seq,
                entry.at_ms,
                tsv_field(&entry.actor),
                tsv_field(&entry.action),
                tsv_field(&entry.target),
                opt_u64(entry.fence),
                entry.rv_before,
                opt_u64(entry.rv_after),
                entry.outcome.label(),
                tsv_field(&entry.detail),
            ));
        }
        out
    }
}
