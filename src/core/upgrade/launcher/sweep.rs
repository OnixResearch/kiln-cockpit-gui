//! Fleet-wide palette rows: Cairn changes, Slurm jobs, claims, panes, and gated
//! dispatch, policy-reload, and Cairn-sync actions.

fn inspection_rows(snapshot: &crate::core::CockpitSnapshot) -> Vec<super::PaletteEntry> {
    let mut out = Vec::with_capacity(snapshot.cairn_changes.len().saturating_add(16));
    for change in &snapshot.cairn_changes {
        out.push(super::PaletteEntry {
            keywords: format!("cairn change {}", change.stage),
            action: Some(super::PaletteAction::InspectCairn {
                repo: change.repository.clone(),
                change_id: change.change_id.clone(),
            }),
            ..super::catalog::entry(
                format!("cairn:{}/{}", change.repository, change.change_id),
                super::PaletteCategory::Cairn,
                change.change_id.clone(),
                format!("{} · {}", change.repository, change.stage),
            )
        });
    }
    let jobs = snapshot.slurm_status.as_ref().map_or(&[][..], |s| &s.jobs);
    for job in jobs {
        out.push(super::PaletteEntry {
            keywords: format!("slurm job {} {}", job.external_ref, job.partition),
            action: Some(super::PaletteAction::InspectSlurmJob(
                job.correlation_id.clone(),
            )),
            ..super::catalog::entry(
                format!("slurm:{}", job.correlation_id),
                super::PaletteCategory::Slurm,
                format!("{} ({})", job.name, job.external_ref),
                format!("{} · {}", job.partition, job.state),
            )
        });
    }
    for claim in &snapshot.claims {
        out.push(super::PaletteEntry {
            keywords: format!("claim fence {}", claim.purpose),
            action: Some(super::PaletteAction::SelectTab(
                crate::core::CockpitTab::Claims,
            )),
            ..super::catalog::entry(
                format!("claim:{}", claim.identity),
                super::PaletteCategory::Claim,
                claim.scope.clone(),
                format!("{} · fence {}", claim.holder, claim.fence),
            )
        });
    }
    for pane in &snapshot.panes {
        out.push(super::PaletteEntry {
            keywords: format!("pane terminal {}", pane.command),
            action: Some(super::PaletteAction::SelectTab(
                crate::core::CockpitTab::Panes,
            )),
            ..super::catalog::entry(
                format!("pane:{}/{}", pane.machine, pane.pane_id),
                super::PaletteCategory::Pane,
                format!("{} · {}", pane.machine, pane.title),
                pane.pane_id.clone(),
            )
        });
    }
    out
}

/// Inspection rows plus proof-gated dispatch toggle, disk reload, and Cairn sync.
pub(super) fn fleet_rows(
    snapshot: &crate::core::CockpitSnapshot,
    auth: &crate::core::CallerAuthContext<'_>,
) -> Vec<super::PaletteEntry> {
    let mut out = inspection_rows(snapshot);
    let is_paused = snapshot
        .dispatch_state
        .trim()
        .eq_ignore_ascii_case("paused");
    let proof = crate::core::prove_dispatch_toggle(auth, &snapshot.dispatch_state, !is_paused).map(
        |witness| {
            super::PaletteAction::Mutation(crate::core::PendingMutation::DispatchPause { witness })
        },
    );
    let title = if is_paused {
        "Resume fleet dispatch"
    } else {
        "Pause fleet dispatch"
    };
    let base = super::catalog::entry(
        "action:dispatch-toggle".to_owned(),
        super::PaletteCategory::Action,
        title.to_owned(),
        format!("dispatch is {}", snapshot.dispatch_state),
    );
    out.push(super::catalog::gated(base, proof));
    let proof =
        crate::core::prove_live_policy_reload(auth, crate::core::LivePolicyReloadMode::ReloadDisk)
            .map(|witness| {
                super::PaletteAction::Mutation(crate::core::PendingMutation::ReloadConfig {
                    witness,
                    machine_slot: None,
                    autonomous_reconcile: None,
                    auto_remediate: None,
                    reload_from_disk: true,
                })
            });
    let base = super::catalog::entry(
        "action:reload-disk".to_owned(),
        super::PaletteCategory::Action,
        "Reload fleet policy from disk".to_owned(),
        "live policy reload".to_owned(),
    );
    out.push(super::catalog::gated(base, proof));
    let proof = crate::core::prove_projects_sync_cairns(auth, snapshot.projects.len(), None)
        .map(|_| super::PaletteAction::SyncAllCairns);
    let base = super::catalog::entry(
        "action:sync-cairns".to_owned(),
        super::PaletteCategory::Action,
        "Sync all Cairn changes".to_owned(),
        format!("{} enrolled projects", snapshot.projects.len()),
    );
    out.push(super::catalog::gated(base, proof));
    out
}
