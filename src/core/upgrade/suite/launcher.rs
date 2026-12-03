//! Command palette construction, proof gating, and fuzzy ranking.

fn auth(role: crate::core::TokenRole, is_peer: bool) -> crate::core::CallerAuthContext<'static> {
    crate::core::CallerAuthContext {
        connected: true,
        role,
        is_peer_operator: is_peer,
        principal: "operator@britton-desktop",
        machine: "britton-desktop",
        allowed_repos: &[],
    }
}

fn machine(name: &str, pause_reason: Option<&str>) -> crate::core::MachineRow {
    crate::core::MachineRow {
        name: name.to_owned(),
        health: "available".to_owned(),
        cap_slots: 2,
        free_slots: 1,
        pause_reason: pause_reason.map(ToOwned::to_owned),
        ..crate::core::MachineRow::default()
    }
}

fn snapshot() -> crate::core::CockpitSnapshot {
    crate::core::CockpitSnapshot {
        machines: vec![
            machine("aspen3", None),
            machine("aspen4", Some("maintenance")),
        ],
        dispatch_state: "running".to_owned(),
        cairn_changes: vec![crate::core::CairnChangeSummaryView {
            repository: "OnixResearch/kiln".to_owned(),
            change_id: "add-operator-inbox".to_owned(),
            stage: "design".to_owned(),
            ..Default::default()
        }],
        ..crate::core::CockpitSnapshot::default()
    }
}

fn rows_for(
    role: crate::core::TokenRole,
    is_peer: bool,
) -> Vec<crate::core::upgrade::PaletteEntry> {
    crate::core::upgrade::build_palette_entries(
        &snapshot(),
        &crate::core::CockpitModuleConfig::default(),
        &auth(role, is_peer),
        &std::collections::BTreeSet::new(),
    )
}

fn find<'a>(
    rows: &'a [crate::core::upgrade::PaletteEntry],
    id: &str,
) -> Result<&'a crate::core::upgrade::PaletteEntry, String> {
    rows.iter()
        .find(|e| e.id == id)
        .ok_or(format!("missing {id}"))
}

#[test]
fn peer_operator_gets_proof_backed_host_and_fleet_mutations() -> Result<(), String> {
    let rows = rows_for(crate::core::TokenRole::Admin, true);
    let view = find(&rows, "view:inbox")?;
    let select_inbox =
        crate::core::upgrade::PaletteAction::SelectTab(crate::core::CockpitTab::Inbox);
    assert_eq!(view.action, Some(select_inbox));
    assert!(
        rows.iter().all(|e| e.id != "view:egglog"),
        "disabled module hidden"
    );
    let pause = find(&rows, "host-pause:aspen3")?;
    assert_eq!(pause.title, "Pause host aspen3");
    assert!(matches!(
        pause.action,
        Some(crate::core::upgrade::PaletteAction::Mutation(
            crate::core::PendingMutation::PauseMachine { .. }
        ))
    ));
    assert!(matches!(
        find(&rows, "host-pause:aspen4")?.action,
        Some(crate::core::upgrade::PaletteAction::Mutation(
            crate::core::PendingMutation::ResumeMachine { .. }
        ))
    ));
    assert!(find(&rows, "host-drain:aspen3")?.action.is_some());
    assert!(find(&rows, "action:dispatch-toggle")?.action.is_some());
    let cairn = find(&rows, "cairn:OnixResearch/kiln/add-operator-inbox")?;
    assert_eq!(cairn.category, crate::core::upgrade::PaletteCategory::Cairn);
    let sync = find(&rows, "action:sync-cairns")?;
    assert!(sync.action.is_none(), "no enrolled projects");
    assert!(sync.blocked_reason.is_some());
    for row in &rows {
        assert_ne!(
            row.action.is_some(),
            row.blocked_reason.is_some(),
            "{} exclusive",
            row.id
        );
    }
    Ok(())
}

#[test]
fn read_only_caller_sees_inline_blocked_reasons() -> Result<(), String> {
    let rows = rows_for(crate::core::TokenRole::ReadOnly, false);
    let gated = [
        "host-pause:aspen3",
        "host-drain:aspen3",
        "action:dispatch-toggle",
        "action:reload-disk",
    ];
    for id in gated {
        let row = find(&rows, id)?;
        assert!(row.action.is_none(), "{id} must be refused");
        assert!(
            row.blocked_reason.as_deref().is_some_and(|r| !r.is_empty()),
            "{id}"
        );
    }
    assert!(
        find(&rows, "host:aspen3")?.action.is_some(),
        "inspection stays available"
    );
    Ok(())
}

fn named(id: &str, title: &str, refusal: Option<&str>) -> crate::core::upgrade::PaletteEntry {
    crate::core::upgrade::PaletteEntry {
        id: id.to_owned(),
        category: crate::core::upgrade::PaletteCategory::Action,
        title: title.to_owned(),
        subtitle: String::new(),
        keywords: String::new(),
        action: refusal
            .is_none()
            .then_some(crate::core::upgrade::PaletteAction::RefreshNow),
        blocked_reason: refusal.map(ToOwned::to_owned),
    }
}

#[test]
fn fuzzy_filter_ranks_prefix_then_word_then_subsequence() {
    let rows = vec![
        named("a", "Toggle machine rail", None),
        named("b", "Machines overview", None),
        named("c", "Pause host aspen3", None),
        named("d", "Merge queue", None),
    ];
    let ids = |q: &str, limit: u32| -> Vec<String> {
        crate::core::upgrade::filter_palette_entries(&rows, q, limit)
            .into_iter()
            .map(|e| e.id)
            .collect()
    };
    assert_eq!(ids("mach", 10), vec!["b", "a"]);
    assert_eq!(ids("psh", 10), vec!["c"]);
    assert_eq!(ids("pause aspen", 10), vec!["c"]);
    assert!(ids("zzz", 10).is_empty());
    assert_eq!(ids("", 10).len(), 4);
    assert_eq!(ids("", 2).len(), 2);
}

#[test]
fn fuzzy_filter_is_deterministic_and_prefers_actionable_ties() {
    let rows = vec![
        named("blocked", "Drain host", Some("refused")),
        named("ok", "Drain host", None),
    ];
    let first = crate::core::upgrade::filter_palette_entries(&rows, "drain", 5);
    assert_eq!(
        first,
        crate::core::upgrade::filter_palette_entries(&rows, "drain", 5)
    );
    assert_eq!(first.first().map(|e| e.id.as_str()), Some("ok"));
}
