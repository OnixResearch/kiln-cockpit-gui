//! Unit tests for the pure Tactical Command Deck core.

fn sample_snapshot() -> crate::core::CockpitSnapshot {
    let mut snap = crate::core::CockpitSnapshot::default();
    snap.machines.push(crate::core::MachineRow {
        name: "aspen3".to_owned(),
        health: "available".to_owned(),
        free_slots: 2,
        cap_slots: 4,
        cpu_pct: Some(42),
        mem_pct: Some(61),
        ..crate::core::MachineRow::default()
    });
    snap.work.push(crate::core::WorkRow {
        repository: "OnixResearch/kiln".to_owned(),
        title: "Blocked gate".to_owned(),
        blocked: true,
        priority: 1,
        ..crate::core::WorkRow::default()
    });
    snap.work.push(crate::core::WorkRow {
        repository: "OnixResearch/kiln-cockpit-gui".to_owned(),
        title: "Ready task".to_owned(),
        blocked: false,
        priority: 2,
        ..crate::core::WorkRow::default()
    });
    snap.panes.push(crate::core::PaneRow {
        machine: "aspen3".to_owned(),
        pane_id: "p-1".to_owned(),
        ..crate::core::PaneRow::default()
    });
    snap.decisions.push(crate::core::upgrade::FleetDecisionRow {
        id: "dec-1".to_owned(),
        question: "Approve deploy?".to_owned(),
        status: "open".to_owned(),
        ..crate::core::upgrade::FleetDecisionRow::default()
    });
    snap
}

#[test]
fn summarize_and_default_focus_prioritize_inbox_then_panes() {
    let mut snap = sample_snapshot();
    let summary = super::summarize_deck(&snap);
    assert_eq!(summary.avail_hosts, 1);
    assert_eq!(summary.blocked_work, 1);
    assert_eq!(summary.inbox_count, 1);
    assert_eq!(
        super::resolve_default_focus(&snap),
        Some(super::DeckFocus::Inbox("dec-1".to_owned()))
    );

    snap.decisions.clear();
    assert_eq!(
        super::resolve_default_focus(&snap),
        Some(super::DeckFocus::Pane {
            machine: "aspen3".to_owned(),
            pane_id: "p-1".to_owned(),
        })
    );
}

#[test]
fn work_filter_and_ansi_tail_strip_cleanly() {
    let snap = sample_snapshot();
    let blocked = super::filter_deck_work(&snap, super::DeckWorkFilter::Blocked, "");
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked.first().map(|w| w.title.as_str()), Some("Blocked gate"));

    let ready = super::filter_deck_work(&snap, super::DeckWorkFilter::Queued, "cockpit");
    assert_eq!(ready.len(), 1);

    let tail = super::trim_ansi_tail("\x1b[31mline1\x1b[0m\r\nline2\n\nline3\n", 2);
    assert_eq!(tail, vec!["line2".to_owned(), "line3".to_owned()]);
}
