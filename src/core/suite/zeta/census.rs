//! Fairness status strip, claim scope enrichment, and mine-only work scoping tests.

#[test]
fn summarizes_fairness_strip_with_and_without_gpu_slots() {
    let raw = serde_json::json!({
        "total_attempt_slots": 8,
        "active_attempts": 5,
        "total_gpu_slots": 2,
        "active_gpu_slots": 1,
        "tenants": [
            {
                "tenant": "alice@example.com",
                "weight": 1,
                "active_attempts": 4,
                "max_active_attempts": 4,
                "active_gpu_slots": 1,
                "max_gpu_slots": 1,
                "queued_work": 3,
                "dominant_share_pct": 88
            },
            {
                "tenant": "bob@example.com",
                "weight": 1,
                "active_attempts": 1,
                "max_active_attempts": 4,
                "active_gpu_slots": 0,
                "max_gpu_slots": 1,
                "queued_work": 1,
                "dominant_share_pct": 25
            }
        ]
    });
    let dto = crate::core::parse_fairness_status_json(&raw).unwrap_or_else(|| unreachable!());
    let strip = crate::core::summarize_fairness_strip(&dto);
    assert_eq!(strip.total_label, "SLOTS 5/8 · GPU 1/2");
    assert_eq!(strip.tenant_pills.len(), 2);
    let first = strip.tenant_pills.first().unwrap_or_else(|| unreachable!());
    assert_eq!(first.tenant, "alice@example.com");
    assert_eq!(first.slots_label, "4/4");
    assert_eq!(first.share_pct, 88);
    assert_eq!(first.tone, crate::core::SignalTone::Danger);
    let second = strip.tenant_pills.get(1).unwrap_or_else(|| unreachable!());
    assert_eq!(second.tenant, "bob@example.com");
    assert_eq!(second.tone, crate::core::SignalTone::Success);
    assert!(second.gpu_label.is_some());

    let mut no_gpu = dto;
    no_gpu.total_gpu_slots = 0;
    no_gpu.active_gpu_slots = 0;
    let no_gpu_strip = crate::core::summarize_fairness_strip(&no_gpu);
    assert_eq!(no_gpu_strip.total_label, "SLOTS 5/8");
    assert!(
        no_gpu_strip
            .tenant_pills
            .iter()
            .all(|p| p.gpu_label.is_none())
    );
}

#[test]
fn parses_claim_scopes_and_rejects_unrelated_fairness_json() {
    let claims_val = serde_json::json!({
        "claims": [
            {
                "identity": "c-web",
                "fence": 1970,
                "scope": { "target": { "repository": "onixresearch/kiln" }, "path": { "path": "crates/kiln-web-service" } },
                "holder": { "tool": "agy", "host": "britton-desktop", "session": "s1" },
                "purpose": "web"
            },
            {
                "identity": "c-cli",
                "fence": 1971,
                "scope": { "target": { "repository": "onixresearch/kiln" }, "path": { "path": "crates/kiln-cli" } },
                "holder": { "tool": "agy", "host": "britton-desktop", "session": "s1" },
                "purpose": "cli"
            },
            {
                "identity": "c-whole",
                "fence": 1969,
                "scope": { "target": { "repository": "onixresearch/kiln-cockpit-gui" }, "path": "whole" },
                "holder": { "tool": "agy", "host": "britton-desktop", "session": "s1" },
                "purpose": "gui"
            }
        ]
    });
    let parsed_claims = crate::core::parse_claims_json(&claims_val);
    assert_eq!(parsed_claims.len(), 3);
    assert_eq!(
        parsed_claims.first().map(|c| c.scope.as_str()),
        Some("onixresearch/kiln crates/kiln-web-service")
    );
    assert_eq!(
        parsed_claims.get(1).map(|c| c.scope.as_str()),
        Some("onixresearch/kiln crates/kiln-cli")
    );
    assert_eq!(
        parsed_claims.get(2).map(|c| c.scope.as_str()),
        Some("onixresearch/kiln-cockpit-gui .")
    );
    assert!(
        crate::core::parse_fairness_status_json(&serde_json::json!({"unrelated": 1})).is_none()
    );
}

#[test]
fn filters_work_scoped_to_mine_only_tenant() {
    let whoami = kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "alice@example.com".to_owned(),
        machine: "laptop-a".to_owned(),
        user_login: Some("alice@example.com".to_owned()),
        token_id: None,
        role: crate::core::TokenRole::RepoWriter,
        allowed_repos: vec!["*".to_owned()],
        can_mutate_work: true,
        can_write_cairn: true,
        can_manage_projects: false,
        can_control_panes: true,
        is_admin: false,
    };
    let rows = vec![
        crate::core::WorkRow {
            repository: "onixresearch/kiln".to_owned(),
            title: "Alice task".to_owned(),
            priority: 80,
            interactive: true,
            blocked: false,
            ..crate::core::WorkRow::default()
        },
        crate::core::WorkRow {
            repository: "onixresearch/kiln".to_owned(),
            title: "Bob task".to_owned(),
            priority: 70,
            interactive: true,
            blocked: false,
            ..crate::core::WorkRow::default()
        },
    ];
    let mut meta = std::collections::BTreeMap::new();
    meta.insert(
        crate::core::work_meta_key("onixresearch/kiln", "Alice task"),
        crate::core::WorkItemMeta {
            tenant: Some("alice@example.com".to_owned()),
            ..crate::core::WorkItemMeta::default()
        },
    );
    meta.insert(
        crate::core::work_meta_key("onixresearch/kiln", "Bob task"),
        crate::core::WorkItemMeta {
            tenant: Some("bob@example.com".to_owned()),
            ..crate::core::WorkItemMeta::default()
        },
    );
    let mine = crate::core::filter_and_sort_work_scoped(
        &rows,
        &meta,
        &crate::core::WorkFilterQuery {
            status_filter: crate::core::WorkStatusFilter::All,
            repo_filter: None,
            text_filter: "",
            sort_mode: crate::core::WorkSortMode::Priority,
            mine_for: Some(&whoami),
        },
    );
    assert_eq!(mine.len(), 1);
    assert_eq!(mine.first().map(|w| w.title.as_str()), Some("Alice task"));
}
