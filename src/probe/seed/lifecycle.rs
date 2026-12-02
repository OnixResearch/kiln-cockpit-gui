//! Active and archived Cairn change fixtures for snapshot construction.

const ACTIVE_CHANGE_COUNT: usize = 210;
const ARCHIVED_CHANGE_COUNT: usize = 200;
const STAGES: [&str; 4] = ["proposal", "design", "tasks", "ready"];

pub(super) fn build_cairn_changes(now_ms: u64) -> Vec<crate::core::CairnChangeSummaryView> {
    let mut changes = Vec::with_capacity(ACTIVE_CHANGE_COUNT + ARCHIVED_CHANGE_COUNT);
    push_active_changes(now_ms, &mut changes);
    push_archived_changes(now_ms, &mut changes);
    changes
}

fn push_active_changes(now_ms: u64, out: &mut Vec<crate::core::CairnChangeSummaryView>) {
    for i in 0..ACTIVE_CHANGE_COUNT {
        let (repo, slug) = super::repo_at(i);
        let stage = i
            .checked_rem(STAGES.len())
            .and_then(|slot| STAGES.get(slot))
            .copied()
            .unwrap_or("ready");
        let task_done = if stage == "ready" {
            6
        } else {
            u32::try_from(i % 5).expect("remainder fits in u32")
        };
        let i_u64 = u64::try_from(i).expect("idx fits u64");
        if out.len() < ACTIVE_CHANGE_COUNT {
            out.push(crate::core::CairnChangeSummaryView {
                repository: repo.to_owned(),
                change_id: format!("add-{slug}-deterministic-fuzzer-pipeline-{i:03}"),
                stage: stage.to_owned(),
                archived: false,
                has_proposal: true,
                has_design: i % 4 >= 1,
                has_tasks: i % 4 >= 2,
                task_done,
                task_total: 6,
                depends_on: if i > 0 && i % 3 == 0 {
                    vec![
                        format!("dep-base-{:02}", i - 1),
                        format!("dep-shared-schema-{:02}", i % 3),
                    ]
                } else {
                    Vec::new()
                },
                summary: format!(
                    "Implement end-to-end Cairn lifecycle automation & Bombadil layout invariant verification for {slug}"
                ),
                updated_ms: now_ms.saturating_sub(i_u64 * 60_000),
            });
        }
    }
}

fn push_archived_changes(now_ms: u64, out: &mut Vec<crate::core::CairnChangeSummaryView>) {
    let cap = ACTIVE_CHANGE_COUNT + ARCHIVED_CHANGE_COUNT;
    for i in 0..ARCHIVED_CHANGE_COUNT {
        let (repo, slug) = super::repo_at(i);
        let i_u64 = u64::try_from(i).expect("idx fits u64");
        if out.len() < cap {
            out.push(crate::core::CairnChangeSummaryView {
                repository: repo.to_owned(),
                change_id: format!("archived-{slug}-legacy-wave-{i:03}"),
                stage: "archived".to_owned(),
                archived: true,
                has_proposal: true,
                has_design: true,
                has_tasks: true,
                task_done: 6,
                task_total: 6,
                depends_on: Vec::new(),
                summary: format!("Archived historical Cairn lifecycle change #{i:03} for {slug}"),
                updated_ms: now_ms.saturating_sub((i_u64 + 500) * 60_000),
            });
        }
    }
}
