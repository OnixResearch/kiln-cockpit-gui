//! Mutation audit timeline bounds, filtering, and export.

fn draft(
    at_ms: u64,
    action: &str,
    outcome: crate::core::upgrade::AuditOutcome,
) -> crate::core::upgrade::AuditDraft {
    crate::core::upgrade::AuditDraft {
        at_ms,
        actor: "alice".to_owned(),
        action: action.to_owned(),
        target: "aspen3".to_owned(),
        fence: Some(7),
        rv_before: 10,
        rv_after: (outcome == crate::core::upgrade::AuditOutcome::Succeeded).then_some(11),
        outcome,
        detail: "ok".to_owned(),
    }
}

#[test]
fn timeline_is_bounded_and_sequenced() {
    let mut timeline = crate::core::upgrade::AuditTimeline::default();
    assert!(timeline.filtered("").is_empty());
    let total = crate::core::upgrade::MAX_AUDIT_ENTRIES as u64 + 25;
    for idx in 0..total {
        let seq = timeline.record(draft(
            idx,
            "pause",
            crate::core::upgrade::AuditOutcome::Succeeded,
        ));
        assert_eq!(seq, idx);
    }
    let newest_first = timeline.filtered("");
    assert_eq!(newest_first.len(), crate::core::upgrade::MAX_AUDIT_ENTRIES);
    assert_eq!(newest_first.first().map(|e| e.seq), Some(total - 1));
    assert_eq!(
        newest_first.last().map(|e| e.seq),
        Some(25),
        "oldest evicted first"
    );
}

#[test]
fn filter_matches_all_terms_case_insensitively() {
    let mut timeline = crate::core::upgrade::AuditTimeline::default();
    let _pause = timeline.record(draft(
        1,
        "pause",
        crate::core::upgrade::AuditOutcome::Succeeded,
    ));
    let _conflict = timeline.record(draft(
        2,
        "drain",
        crate::core::upgrade::AuditOutcome::Conflict,
    ));
    let _failed = timeline.record(draft(
        3,
        "drain",
        crate::core::upgrade::AuditOutcome::Failed,
    ));
    let seqs = |q: &str| {
        timeline
            .filtered(q)
            .iter()
            .map(|e| e.seq)
            .collect::<Vec<_>>()
    };
    assert_eq!(seqs("DRAIN"), vec![2, 1]);
    assert_eq!(seqs("drain conflict"), vec![1]);
    assert_eq!(seqs("alice aspen3 pause"), vec![0]);
    assert!(seqs("bob").is_empty());
}

#[test]
fn export_is_oldest_first_tsv_with_sanitized_fields() {
    let mut timeline = crate::core::upgrade::AuditTimeline::default();
    let mut tricky = draft(5, "re\tlease", crate::core::upgrade::AuditOutcome::Conflict);
    tricky.detail = "line1\nline2".to_owned();
    let _first = timeline.record(draft(
        4,
        "pause",
        crate::core::upgrade::AuditOutcome::Succeeded,
    ));
    let _second = timeline.record(tricky);
    let export = timeline.format_export();
    let rows: Vec<&str> = export.lines().collect();
    assert_eq!(rows.len(), 3);
    assert!(rows.first().is_some_and(|h| h.starts_with("seq\tat_ms")));
    let first = "0\t4\talice\tpause\taspen3\t7\t10\t11\tsucceeded\tok";
    assert_eq!(rows.get(1).copied(), Some(first));
    let second = "1\t5\talice\tre lease\taspen3\t7\t10\t-\tconflict\tline1 line2";
    assert_eq!(rows.get(2).copied(), Some(second));
    assert!(rows.iter().all(|r| r.split('\t').count() == 10));
}
