fn rich_herdr_windows_fixture() -> serde_json::Value {
    serde_json::json!({
        "machine": "aspen3",
        "windows": [
            {
                "pane_id": "w1:p1",
                "workspace_id": "ws-kiln",
                "tab_id": "tab-build",
                "agent_status": "working",
                "agent": "codex",
                "name": "kiln-worker-1",
                "pane_label": "Build runner",
                "cwd": "/home/brittonr/git/OnixResearch/kiln",
                "foreground_cwd": "/home/brittonr/git/OnixResearch/kiln/crates/kiln-fleet",
                "focused": true,
                "seen": true,
                "terminal_title_stripped": "cargo test -p kiln-fleet",
                "scroll": { "offset_from_bottom": 18, "max_offset_from_bottom": 400, "viewport_rows": 42 },
                "revision": 77,
                "terminal_id": "term-9"
            },
            {
                "pane_id": "w1:p2",
                "workspace_id": "ws-kiln",
                "tab_id": "tab-build",
                "label": "Reviewer pane",
                "agent_status": "idle",
                "seen": false
            },
            {
                "pane_id": "w2:p1",
                "workspace_id": "ws-legacy",
                "tab_id": "tab-0"
            }
        ]
    })
}

fn terminal_compat_attempts_fixture() -> Vec<crate::core::AttemptRow> {
    crate::core::parse_attempts_json(&serde_json::json!({
        "attempts": [
            {
                "attempt": "att-active",
                "repository": "onixresearch/kiln",
                "phase": "executing",
                "state": "active",
                "fence": 20,
                "session": { "machine": "aspen3", "agent_name": "kiln-live", "kind": "codex", "workspace": { "pane": "t2p" } }
            },
            {
                "attempt": "att-dead-terminal",
                "repository": "onixresearch/kiln",
                "phase": "blocked",
                "state": "terminal",
                "fence": 21,
                "session": { "machine": "aspen3", "agent_name": "kiln-zombie", "kind": "claude" }
            },
            {
                "attempt": "att-dead-upper",
                "repository": "onixresearch/kiln",
                "phase": "failed",
                "state": "TERMINAL",
                "fence": 22,
                "session": { "machine": "aspen3", "agent_name": "kiln-zombie-2", "kind": "omp", "workspace": { "pane": "t2p" } }
            },
            {
                "attempt": "att-legacy-missing-state",
                "repository": "onixresearch/herdr",
                "phase": "running",
                "fence": 23,
                "session": { "machine": "aspen4", "agent_name": "kiln-legacy", "kind": "codex" }
            }
        ]
    }))
}

#[test]
fn parses_rich_herdr_pane_meta_and_subtitle() {
    let parsed = crate::core::parse_windows_meta_json("aspen3", &rich_herdr_windows_fixture());
    assert_eq!(parsed.len(), 3);
    let Some(first) = parsed.first() else {
        assert_eq!(parsed.len(), 3);
        return;
    };
    assert_eq!(first.machine, "aspen3");
    assert_eq!(first.pane_id, "w1:p1");
    assert_eq!(first.workspace_id, "ws-kiln");
    assert_eq!(first.tab_id, "tab-build");
    assert_eq!(first.agent_status.as_deref(), Some("working"));
    assert_eq!(first.agent.as_deref(), Some("codex"));
    assert_eq!(first.name.as_deref(), Some("kiln-worker-1"));
    assert_eq!(first.pane_label.as_deref(), Some("Build runner"));
    assert!(first.focused);
    assert!(first.seen);
    assert_eq!(first.revision, Some(77));
    assert_eq!(first.terminal_id.as_deref(), Some("term-9"));
    assert_eq!(
        first.scroll,
        Some(crate::core::HerdrScrollMetrics {
            offset_from_bottom: 18,
            max_offset_from_bottom: 400,
            viewport_rows: 42,
        })
    );

    let subtitle = crate::core::format_herdr_pane_subtitle(Some(first), "", "");
    assert!(subtitle.contains("cargo test -p kiln-fleet"));
    assert!(subtitle.contains("codex"));
    assert!(subtitle.contains("~/…/crates/kiln-fleet"));
    assert!(!subtitle.contains("FOCUSED"));
    assert!(subtitle.contains("UP:18"));
}

#[test]
fn parses_herdr_label_alias_and_legacy_three_field_fallback() {
    let parsed = crate::core::parse_windows_meta_json("aspen3", &rich_herdr_windows_fixture());
    let Some(second) = parsed.get(1) else {
        assert_eq!(parsed.len(), 3);
        return;
    };
    assert_eq!(second.pane_label.as_deref(), Some("Reviewer pane"));
    assert!(!second.seen);
    assert_eq!(
        crate::core::classify_herdr_pane_badge(second.agent_status.as_deref(), second.seen),
        ("DONE", crate::core::SignalTone::Info)
    );

    let Some(legacy) = parsed.get(2) else {
        assert_eq!(parsed.len(), 3);
        return;
    };
    assert_eq!(legacy.workspace_id, "ws-legacy");
    assert_eq!(legacy.tab_id, "tab-0");
    assert!(legacy.seen);
    assert!(!legacy.focused);
    assert_eq!(legacy.agent_status, None);
    assert_eq!(
        crate::core::classify_herdr_pane_badge(legacy.agent_status.as_deref(), legacy.seen),
        ("SHELL", crate::core::SignalTone::Queued)
    );
    assert_eq!(
        crate::core::format_herdr_pane_subtitle(Some(legacy), "", ""),
        "Observed Herdr pane (click CAPTURE for live output)"
    );
}

#[test]
fn filters_terminal_attempts_from_panes_and_active_counts_with_legacy_compat() {
    let attempts = terminal_compat_attempts_fixture();
    assert_eq!(attempts.len(), 4);
    assert_eq!(crate::core::active_attempt_count(&attempts), 2);
    assert_eq!(
        attempts.first().map(crate::core::is_attempt_active),
        Some(true)
    );
    assert_eq!(
        attempts.get(1).map(crate::core::is_attempt_active),
        Some(false)
    );
    assert_eq!(
        attempts.get(2).map(crate::core::is_attempt_active),
        Some(false)
    );
    assert_eq!(
        attempts.get(3).map(crate::core::is_attempt_active),
        Some(true)
    );

    let panes = vec![crate::core::PaneRow {
        machine: "aspen3".to_owned(),
        pane_id: "t2p".to_owned(),
        title: "kiln".to_owned(),
        command: "codex".to_owned(),
        ..crate::core::PaneRow::default()
    }];
    let empty_meta = std::collections::BTreeMap::new();
    let model = crate::core::build_panes_view_model(&attempts, &panes, &empty_meta, "");
    assert_eq!(model.groups.len(), 1);
    assert_eq!(
        model
            .groups
            .first()
            .and_then(|g| g.items.first())
            .and_then(|i| i.attempt)
            .map(|a| a.attempt_id.as_str()),
        Some("att-active")
    );
    let unlinked_ids: Vec<&str> = model
        .unlinked_attempts
        .iter()
        .map(|a| a.attempt_id.as_str())
        .collect();
    assert_eq!(unlinked_ids, vec!["att-legacy-missing-state"]);
}
