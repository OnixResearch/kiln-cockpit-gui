//! Pure Tactical Command Deck selection, cached summary, work filtering, and live event feed.

/// Maximum work items projected onto the Command Deck work pane to keep frames <2ms.
pub const DECK_WORK_LIMIT: usize = 24;
/// Maximum live panes projected onto the Command Deck pane list.
pub const DECK_PANE_LIMIT: usize = 24;
/// Maximum open claims projected onto the Command Deck claims list.
pub const DECK_CLAIM_LIMIT: usize = 20;
/// Maximum live events rendered in the Command Deck feed.
pub const DECK_EVENT_LIMIT: usize = 12;

/// Currently selected operational entity inspected in the right-hand Action Deck.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum DeckFocus {
    Inbox(String),
    Pane { machine: String, pane_id: String },
    Machine(String),
    Claim(String),
    Work(String),
}

/// Quick status filter for the Command Deck work triage pane.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DeckWorkFilter {
    #[default]
    All,
    Blocked,
    Queued,
    Running,
}

/// Cached O(1) fleet counts recomputed only when a snapshot arrives (zero per-frame work).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DeckSummary {
    pub avail_hosts: usize,
    pub total_hosts: usize,
    pub free_slots: u64,
    pub cap_slots: u64,
    pub inbox_count: usize,
    pub critical_inbox: usize,
    pub blocked_work: usize,
    pub total_work: usize,
    pub active_claims: usize,
    pub live_panes: usize,
    pub active_attempts: usize,
    pub cairn_active: usize,
    pub slurm_active: usize,
    pub slurm_total: usize,
}

/// Semantic tone for one live event feed row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventTone {
    Ok,
    Info,
    Warning,
    Danger,
}

/// Single line in the Command Deck live audit & merge event feed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventFeedRow {
    pub tag: String,
    pub summary: String,
    pub tone: EventTone,
}

/// Recompute cached fleet summary counts once on snapshot arrival.
#[must_use]
pub fn summarize_deck(snapshot: &crate::core::CockpitSnapshot) -> DeckSummary {
    let inbox = crate::core::upgrade::build_inbox_items(snapshot);
    let critical_inbox = inbox
        .iter()
        .filter(|i| matches!(i.urgency, crate::core::upgrade::InboxUrgency::Critical))
        .count();
    let cairn_active = crate::core::summarize_cairn_stages(&snapshot.cairn_changes).total_active;
    let avail_hosts = snapshot
        .machines
        .iter()
        .filter(|m| m.health.eq_ignore_ascii_case("available") && !m.draining)
        .count();
    let free_slots = snapshot
        .machines
        .iter()
        .fold(0u64, |acc, m| acc.saturating_add(m.free_slots));
    let cap_slots = snapshot
        .machines
        .iter()
        .fold(0u64, |acc, m| acc.saturating_add(m.cap_slots));
    let blocked_work = snapshot.work.iter().filter(|w| w.blocked).count();
    let (slurm_active, slurm_total) =
        crate::core::count_slurm_active_jobs(snapshot.slurm_status.as_ref());

    DeckSummary {
        avail_hosts,
        total_hosts: snapshot.machines.len(),
        free_slots,
        cap_slots,
        inbox_count: inbox.len(),
        critical_inbox,
        blocked_work,
        total_work: snapshot.work.len(),
        active_claims: snapshot.claims.len(),
        live_panes: snapshot.panes.len(),
        active_attempts: crate::core::active_attempt_count(&snapshot.attempts),
        cairn_active,
        slurm_active,
        slurm_total,
    }
}

/// Pick the highest-priority real entity to populate the Action Deck automatically on load.
#[must_use]
pub fn resolve_default_focus(snapshot: &crate::core::CockpitSnapshot) -> Option<DeckFocus> {
    let inbox = crate::core::upgrade::build_inbox_items(snapshot);
    if let Some(first) = inbox.first() {
        return Some(DeckFocus::Inbox(first.id.clone()));
    }
    if let Some(pane) = snapshot.panes.first() {
        return Some(DeckFocus::Pane {
            machine: pane.machine.clone(),
            pane_id: pane.pane_id.clone(),
        });
    }
    if let Some(machine) = snapshot.machines.first() {
        return Some(DeckFocus::Machine(machine.name.clone()));
    }
    snapshot
        .claims
        .first()
        .map(|c| DeckFocus::Claim(c.identity.clone()))
}

/// Filter and bound work rows for the Command Deck work control pane.
#[must_use]
pub fn filter_deck_work<'a>(
    snapshot: &'a crate::core::CockpitSnapshot,
    mode: DeckWorkFilter,
    query: &str,
) -> Vec<&'a crate::core::WorkRow> {
    let mut out = Vec::with_capacity(DECK_WORK_LIMIT);
    for row in &snapshot.work {
        if out.len() >= DECK_WORK_LIMIT {
            break;
        }
        let key = crate::core::work_meta_key(&row.repository, &row.title);
        let is_running = !row.blocked
            && snapshot
                .work_meta
                .get(&key)
                .is_some_and(|m| m.attempt_count > 0);
        let is_queued = !row.blocked && !is_running;
        let is_mode_match = match mode {
            DeckWorkFilter::All => true,
            DeckWorkFilter::Blocked => row.blocked,
            DeckWorkFilter::Queued => is_queued,
            DeckWorkFilter::Running => is_running,
        };
        if !is_mode_match {
            continue;
        }
        if !query.trim().is_empty()
            && !crate::core::matches_filter(query, &row.title)
            && !crate::core::matches_filter(query, &row.repository)
        {
            continue;
        }
        out.push(row);
    }
    out
}

/// Merge recent operator audit entries and merge-train events into a bounded live feed.
#[must_use]
pub fn build_event_feed(
    snapshot: &crate::core::CockpitSnapshot,
    audit: &crate::core::upgrade::AuditTimeline,
) -> Vec<EventFeedRow> {
    let mut rows = Vec::with_capacity(DECK_EVENT_LIMIT);
    for entry in audit.filtered("").into_iter().take(DECK_EVENT_LIMIT) {
        let tone = match entry.outcome {
            crate::core::upgrade::AuditOutcome::Succeeded => EventTone::Ok,
            crate::core::upgrade::AuditOutcome::Conflict => EventTone::Warning,
            crate::core::upgrade::AuditOutcome::Failed => EventTone::Danger,
        };
        rows.push(EventFeedRow {
            tag: format!("RV{}", entry.rv_after.unwrap_or(entry.rv_before)),
            summary: format!("{} {} · {}", entry.action, entry.target, entry.detail),
            tone,
        });
    }
    if let Some(train) = &snapshot.merge_train {
        for ev in train.recent_events.iter().rev() {
            if rows.len() >= DECK_EVENT_LIMIT {
                break;
            }
            let tone = if ev.kind.to_ascii_lowercase().contains("fail") {
                EventTone::Danger
            } else {
                EventTone::Info
            };
            let detail = ev.details.as_deref().unwrap_or(&ev.repository);
            rows.push(EventFeedRow {
                tag: "MQ".to_owned(),
                summary: format!("{} · {detail}", ev.kind),
                tone,
            });
        }
    }
    for attempt in snapshot.attempts.iter().take(DECK_EVENT_LIMIT) {
        if rows.len() >= DECK_EVENT_LIMIT {
            break;
        }
        rows.push(EventFeedRow {
            tag: attempt.machine.clone(),
            summary: format!("{} [{}] {}", attempt.agent_name, attempt.phase, attempt.repository),
            tone: EventTone::Info,
        });
    }
    rows
}

/// Strip ANSI escape codes and keep the last `max_lines` non-empty lines for inline pane preview.
#[must_use]
pub fn trim_ansi_tail(raw: &str, max_lines: u16) -> Vec<String> {
    let cleaned = strip_ansi_sequences(raw);
    let lines: Vec<String> = cleaned
        .lines()
        .map(|l| l.trim_end().to_owned())
        .filter(|l| !l.trim().is_empty())
        .collect();
    let keep = usize::from(max_lines);
    let start = lines.len().saturating_sub(keep);
    lines.into_iter().skip(start).collect()
}

fn strip_ansi_sequences(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut is_esc = false;
    let mut is_csi = false;
    let mut is_osc = false;
    for ch in input.chars() {
        if is_osc {
            if ch == '\x07' {
                is_osc = false;
            }
            continue;
        }
        if is_csi {
            if ('@'..='~').contains(&ch) {
                is_csi = false;
            }
            continue;
        }
        if is_esc {
            is_esc = false;
            is_csi = ch == '[';
            is_osc = ch == ']';
            continue;
        }
        if ch == '\x1b' {
            is_esc = true;
        } else if ch != '\r' {
            out.push(ch);
        }
    }
    out
}
