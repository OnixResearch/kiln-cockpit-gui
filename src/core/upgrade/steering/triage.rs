//! Urgency-sorted operator inbox derived from decisions, approvals, finalizers, and attempts.

const MAX_INBOX_ITEMS: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum InboxUrgency {
    Critical,
    ActionNeeded,
    Warning,
}

impl InboxUrgency {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Critical => "CRITICAL",
            Self::ActionNeeded => "ACTION",
            Self::Warning => "WARN",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum InboxItemKind {
    OpenDecision,
    PendingApproval,
    StuckFinalizer,
    BlockedAttempt,
}

/// One operator inbox row derived from the snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InboxItem {
    pub kind: InboxItemKind,
    pub urgency: InboxUrgency,
    pub id: String,
    pub title: String,
    pub detail: String,
    pub machine: Option<String>,
    pub created_ms: Option<u64>,
}

fn item(kind: InboxItemKind, urgency: InboxUrgency, id: &str, title: String) -> InboxItem {
    InboxItem {
        kind,
        urgency,
        id: id.to_owned(),
        title,
        detail: String::new(),
        machine: None,
        created_ms: None,
    }
}

fn is_blocked_state(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "blocked" | "needs_attention" | "stalled" | "awaiting_input"
    )
}

/// Open decisions (agent blocked, Critical) and pending PR approvals (ActionNeeded).
fn operator_items(snapshot: &crate::core::CockpitSnapshot) -> Vec<InboxItem> {
    let mut items = Vec::with_capacity(snapshot.decisions.len());
    for decision in snapshot.decisions.iter().filter(|d| d.is_open()) {
        items.push(InboxItem {
            detail: decision.options.join(" / "),
            machine: decision.machine.clone(),
            created_ms: decision.created_ms,
            ..item(
                InboxItemKind::OpenDecision,
                InboxUrgency::Critical,
                &decision.id,
                decision.question.clone(),
            )
        });
    }
    for approval in &snapshot.approvals {
        if matches!(
            approval.status.trim().to_ascii_lowercase().as_str(),
            "pending" | "open"
        ) {
            let title = format!("{} #{}", approval.repository, approval.pull_request_number);
            items.push(InboxItem {
                detail: format!("by {} · {}", approval.author, approval.revision),
                ..item(
                    InboxItemKind::PendingApproval,
                    InboxUrgency::ActionNeeded,
                    &approval.approval_id,
                    title,
                )
            });
        }
    }
    items
}

/// Stuck finalizers and blocked attempts (Warning).
fn health_items(snapshot: &crate::core::CockpitSnapshot) -> Vec<InboxItem> {
    let mut items =
        Vec::with_capacity(snapshot.finalizers.len().saturating_add(snapshot.attempts.len()));
    for fin in &snapshot.finalizers {
        if fin.stuck_key.is_some() || fin.last_error.is_some() {
            let key = fin.stuck_key.as_deref().unwrap_or("cleanup");
            items.push(InboxItem {
                detail: fin.last_error.clone().unwrap_or_default(),
                ..item(
                    InboxItemKind::StuckFinalizer,
                    InboxUrgency::Warning,
                    &fin.attempt,
                    format!("Finalizer stuck on {key}"),
                )
            });
        }
    }
    for attempt in &snapshot.attempts {
        if is_blocked_state(&attempt.state) || is_blocked_state(&attempt.phase) {
            let title = format!("{} blocked on {}", attempt.agent_name, attempt.repository);
            items.push(InboxItem {
                detail: attempt.phase.clone(),
                machine: Some(attempt.machine.clone()),
                ..item(
                    InboxItemKind::BlockedAttempt,
                    InboxUrgency::Warning,
                    &attempt.attempt_id,
                    title,
                )
            });
        }
    }
    items
}

/// Inbox items sorted by urgency, then kind, then oldest first (undated last), then id.
#[must_use]
pub fn build_inbox_items(snapshot: &crate::core::CockpitSnapshot) -> Vec<InboxItem> {
    let mut items = operator_items(snapshot);
    items.extend(health_items(snapshot));
    items.sort_by(|a, b| {
        let undated = |i: &InboxItem| i.created_ms.is_none();
        (a.urgency, a.kind, undated(a), a.created_ms, &a.id).cmp(&(
            b.urgency,
            b.kind,
            undated(b),
            b.created_ms,
            &b.id,
        ))
    });
    items.truncate(MAX_INBOX_ITEMS);
    items
}
