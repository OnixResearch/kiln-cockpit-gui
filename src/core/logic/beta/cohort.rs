//! View 2 pane-to-attempt linking, grouping, and attention-priority sorting.

fn claim_pane_link(linked: &mut [Option<usize>], claimed: &mut [bool], p_idx: usize, a_idx: usize) {
    if let Some(slot) = linked.get_mut(p_idx) {
        *slot = Some(a_idx);
    }
    if let Some(flag) = claimed.get_mut(a_idx) {
        *flag = true;
    }
}

fn link_attempts_to_panes(
    attempts: &[crate::core::AttemptRow],
    panes: &[crate::core::PaneRow],
    pane_meta: &std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
) -> (Vec<Option<usize>>, Vec<bool>) {
    let mut linked: Vec<Option<usize>> = vec![None; panes.len()];
    let mut claimed: Vec<bool> = attempts
        .iter()
        .map(|a| !crate::core::is_attempt_active(a))
        .collect();

    for (p_idx, pane) in panes.iter().enumerate() {
        if let Some((a_idx, _)) = attempts.iter().enumerate().find(|(a_idx, a)| {
            !claimed.get(*a_idx).copied().unwrap_or(true)
                && a.machine == pane.machine
                && a.pane_id.as_deref() == Some(pane.pane_id.as_str())
        }) {
            claim_pane_link(&mut linked, &mut claimed, p_idx, a_idx);
        }
    }

    for (p_idx, pane) in panes.iter().enumerate() {
        if linked.get(p_idx).copied().flatten().is_some() {
            continue;
        }
        let meta = pane_meta.get(&crate::core::pane_meta_key(&pane.machine, &pane.pane_id));
        let Some(ws_id) = meta
            .map(|m| m.workspace_id.as_str())
            .filter(|w| !w.is_empty())
        else {
            continue;
        };
        if let Some((a_idx, _)) = attempts.iter().enumerate().find(|(a_idx, a)| {
            !claimed.get(*a_idx).copied().unwrap_or(true)
                && a.machine == pane.machine
                && a.workspace_id.as_deref() == Some(ws_id)
        }) {
            claim_pane_link(&mut linked, &mut claimed, p_idx, a_idx);
        }
    }

    for (p_idx, pane) in panes.iter().enumerate() {
        if linked.get(p_idx).copied().flatten().is_some() {
            continue;
        }
        let meta = pane_meta.get(&crate::core::pane_meta_key(&pane.machine, &pane.pane_id));
        if let Some((a_idx, _)) = attempts.iter().enumerate().find(|(a_idx, a)| {
            !claimed.get(*a_idx).copied().unwrap_or(true)
                && a.machine == pane.machine
                && super::triage::pane_matches_attempt_agent_name(a, pane, meta)
        }) {
            claim_pane_link(&mut linked, &mut claimed, p_idx, a_idx);
        }
    }

    (linked, claimed)
}

fn pane_item_attention_rank(item: &crate::core::LinkedPaneItem<'_>) -> u8 {
    crate::core::herdr_attention_rank(
        item.meta.and_then(|m| m.agent_status.as_deref()),
        item.meta.is_none_or(|m| m.seen),
    )
}

fn compare_linked_pane_items(
    a: &crate::core::LinkedPaneItem<'_>,
    b: &crate::core::LinkedPaneItem<'_>,
) -> std::cmp::Ordering {
    pane_item_attention_rank(a)
        .cmp(&pane_item_attention_rank(b))
        .then_with(|| a.attempt.is_none().cmp(&b.attempt.is_none()))
        .then_with(|| {
            let is_a_focused = a.meta.is_some_and(|m| m.focused);
            let is_b_focused = b.meta.is_some_and(|m| m.focused);
            is_b_focused.cmp(&is_a_focused)
        })
        .then_with(|| a.pane.pane_id.cmp(&b.pane.pane_id))
}

fn build_sorted_groups<'a>(
    grouped: std::collections::BTreeMap<
        (String, String, String),
        Vec<crate::core::LinkedPaneItem<'a>>,
    >,
) -> Vec<crate::core::HerdrPaneGroup<'a>> {
    let mut groups: Vec<crate::core::HerdrPaneGroup<'a>> = grouped
        .into_iter()
        .map(|((machine, workspace_id, tab_id), mut items)| {
            items.sort_by(compare_linked_pane_items);
            crate::core::HerdrPaneGroup {
                machine,
                workspace_id,
                tab_id,
                items,
            }
        })
        .collect();

    groups.sort_by(|a, b| {
        let best_a = a
            .items
            .iter()
            .map(pane_item_attention_rank)
            .min()
            .unwrap_or(4);
        let best_b = b
            .items
            .iter()
            .map(pane_item_attention_rank)
            .min()
            .unwrap_or(4);
        best_a
            .cmp(&best_b)
            .then_with(|| a.machine.cmp(&b.machine))
            .then_with(|| a.workspace_id.cmp(&b.workspace_id))
            .then_with(|| a.tab_id.cmp(&b.tab_id))
    });
    groups
}

/// Purely link active [`crate::core::AttemptRow`]s to Herdr panes by `(machine, pane_id)`,
/// `(machine, workspace_id)`, or unique `agent_name`, then filter and group panes
/// cleanly by `(machine, workspace_id, tab_id)` ordered by Herdr attention priority.
#[must_use]
pub fn build_panes_view_model<'a>(
    attempts: &'a [crate::core::AttemptRow],
    panes: &'a [crate::core::PaneRow],
    pane_meta: &'a std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
    filter: &str,
) -> crate::core::PanesViewModel<'a> {
    let (linked, claimed) = link_attempts_to_panes(attempts, panes, pane_meta);
    let mut grouped: std::collections::BTreeMap<
        (String, String, String),
        Vec<crate::core::LinkedPaneItem<'a>>,
    > = std::collections::BTreeMap::new();

    for (p_idx, pane) in panes.iter().enumerate() {
        let meta = pane_meta.get(&crate::core::pane_meta_key(&pane.machine, &pane.pane_id));
        let attempt = linked
            .get(p_idx)
            .copied()
            .flatten()
            .and_then(|a_idx| attempts.get(a_idx));
        if !super::triage::pane_item_matches_filter(filter, pane, meta, attempt) {
            continue;
        }
        let workspace_id = meta.map(|m| m.workspace_id.clone()).unwrap_or_default();
        let tab_id = meta.map(|m| m.tab_id.clone()).unwrap_or_default();
        grouped
            .entry((pane.machine.clone(), workspace_id, tab_id))
            .or_default()
            .push(crate::core::LinkedPaneItem {
                pane,
                meta,
                attempt,
            });
    }

    let groups = build_sorted_groups(grouped);
    let unlinked_attempts = attempts
        .iter()
        .enumerate()
        .filter(|(idx, a)| {
            !claimed.get(*idx).copied().unwrap_or(false)
                && super::triage::attempt_matches_filter(filter, a)
        })
        .map(|(_, a)| a)
        .collect();

    crate::core::PanesViewModel {
        groups,
        unlinked_attempts,
    }
}
