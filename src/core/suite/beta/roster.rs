fn linked_panes_fixture() -> (
    Vec<crate::core::AttemptRow>,
    Vec<crate::core::PaneRow>,
    std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
) {
    let attempts = crate::core::parse_attempts_json(&serde_json::json!({
        "attempts": [
            {
                "attempt": "att-pane-direct",
                "repository": "onixresearch/kiln",
                "phase": "running",
                "fence": 11,
                "session": {
                    "machine": "aspen3", "agent_name": "kiln-alpha", "kind": "codex",
                    "workspace": { "herdr_workspace": "ws-kiln", "pane": "w1:p2" }
                }
            },
            {
                "attempt": "att-name-link",
                "repository": "onixresearch/herdr",
                "phase": "blocked",
                "fence": 12,
                "session": { "machine": "aspen3", "agent_name": "kiln-beta", "kind": "claude" }
            },
            {
                "attempt": "att-unlinked",
                "repository": "onixresearch/lattice",
                "phase": "starting",
                "fence": 13,
                "session": { "machine": "aspen4", "agent_name": "kiln-gamma", "kind": "codex" }
            }
        ]
    }));
    let windows_json = serde_json::json!({
        "windows": [
            {
                "pane_id": "w1:p1", "workspace_id": "ws-kiln", "tab_id": "tab-main",
                "agent_status": "idle", "seen": true,
                "cwd": "/home/brittonr/git/OnixResearch/kiln", "terminal_title_stripped": "zsh shell"
            },
            {
                "pane_id": "w1:p2", "workspace_id": "ws-kiln", "tab_id": "tab-main",
                "agent_status": "working", "agent": "codex", "seen": true,
                "cwd": "/home/brittonr/git/OnixResearch/kiln", "terminal_title_stripped": "cargo clippy"
            },
            {
                "pane_id": "w2:p1", "workspace_id": "ws-herdr", "tab_id": "tab-ui",
                "agent_status": "blocked", "agent": "claude", "name": "kiln-beta", "seen": false,
                "cwd": "/home/brittonr/git/herdr", "terminal_title_stripped": "approval needed"
            }
        ]
    });
    let panes = crate::core::parse_windows_json("aspen3", &windows_json);
    let pane_meta: std::collections::BTreeMap<String, crate::core::HerdrPaneMeta> =
        crate::core::parse_windows_meta_json("aspen3", &windows_json)
            .into_iter()
            .map(|m| (crate::core::pane_meta_key(&m.machine, &m.pane_id), m))
            .collect();
    (attempts, panes, pane_meta)
}

#[test]
fn links_attempts_to_panes_groups_by_hierarchy_and_orders_by_attention() {
    let (attempts, panes, pane_meta) = linked_panes_fixture();
    let model = crate::core::build_panes_view_model(&attempts, &panes, &pane_meta, "");
    assert_eq!(model.groups.len(), 2);
    assert_eq!(model.unlinked_attempts.len(), 1);
    assert_eq!(
        model
            .unlinked_attempts
            .first()
            .map(|a| a.attempt_id.as_str()),
        Some("att-unlinked")
    );

    let Some(first_group) = model.groups.first() else {
        assert_eq!(model.groups.len(), 2);
        return;
    };
    assert_eq!(first_group.machine, "aspen3");
    assert_eq!(first_group.workspace_id, "ws-herdr");
    assert_eq!(first_group.tab_id, "tab-ui");
    assert_eq!(
        first_group
            .items
            .first()
            .and_then(|i| i.attempt)
            .map(|a| a.attempt_id.as_str()),
        Some("att-name-link")
    );

    let Some(second_group) = model.groups.get(1) else {
        assert_eq!(model.groups.len(), 2);
        return;
    };
    assert_eq!(second_group.workspace_id, "ws-kiln");
    assert_eq!(second_group.items.len(), 2);
    assert_eq!(
        second_group.items.first().map(|i| i.pane.pane_id.as_str()),
        Some("w1:p2")
    );
    assert_eq!(
        second_group
            .items
            .first()
            .and_then(|i| i.attempt)
            .map(|a| a.attempt_id.as_str()),
        Some("att-pane-direct")
    );
    assert_eq!(
        second_group.items.get(1).map(|i| i.pane.pane_id.as_str()),
        Some("w1:p1")
    );
    assert!(second_group.items.get(1).and_then(|i| i.attempt).is_none());
}

#[test]
fn filters_linked_panes_by_workspace_agent_status_and_title() {
    let (attempts, panes, pane_meta) = linked_panes_fixture();
    for (query, expected_pane) in [
        ("ws-herdr", "w2:p1"),
        ("tab-ui", "w2:p1"),
        ("claude", "w2:p1"),
        ("blocked", "w2:p1"),
        ("approval needed", "w2:p1"),
        ("cargo clippy", "w1:p2"),
        ("git/herdr", "w2:p1"),
        ("idle", "w1:p1"),
    ] {
        let filtered = crate::core::build_panes_view_model(&attempts, &panes, &pane_meta, query);
        let matched: Vec<&str> = filtered
            .groups
            .iter()
            .flat_map(|g| g.items.iter().map(|i| i.pane.pane_id.as_str()))
            .collect();
        assert_eq!(matched, vec![expected_pane], "filter query={query}");
    }
}
