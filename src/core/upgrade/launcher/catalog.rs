//! Palette row construction: views, hosts with proof-gated pause/drain, and global actions.

const MAX_PALETTE_ENTRIES: usize = 4_096;
const GLOBAL_ACTIONS: [(&str, &str, &str, super::PaletteAction); 7] = [
    (
        "refresh",
        "Refresh now",
        "reload fetch sync",
        super::PaletteAction::RefreshNow,
    ),
    (
        "theme",
        "Toggle dark theme",
        "light dark",
        super::PaletteAction::ToggleTheme,
    ),
    (
        "rail",
        "Toggle navigation rail",
        "sidebar",
        super::PaletteAction::ToggleRail,
    ),
    (
        "debug",
        "Toggle debug overlay",
        "diagnostics",
        super::PaletteAction::ToggleDebug,
    ),
    (
        "help",
        "Show keyboard help",
        "shortcuts keys",
        super::PaletteAction::ToggleHelp,
    ),
    (
        "autoscale",
        "Plan compute autoscale",
        "scale",
        super::PaletteAction::PlanAutoscale,
    ),
    (
        "modules",
        "Configure modules",
        "views",
        super::PaletteAction::OpenModulesDrawer,
    ),
];

/// Bare row with no keywords, action, or refusal.
pub(super) fn entry(
    id: String,
    category: super::PaletteCategory,
    title: String,
    subtitle: String,
) -> super::PaletteEntry {
    super::PaletteEntry {
        id,
        category,
        title,
        subtitle,
        keywords: String::new(),
        action: None,
        blocked_reason: None,
    }
}

/// Attach `proof`'s action, or its refusal as an inline `blocked_reason`.
pub(super) fn gated<E: std::fmt::Display>(
    base: super::PaletteEntry,
    proof: Result<super::PaletteAction, E>,
) -> super::PaletteEntry {
    match proof {
        Ok(action) => super::PaletteEntry {
            action: Some(action),
            ..base
        },
        Err(block) => super::PaletteEntry {
            blocked_reason: Some(block.to_string()),
            ..base
        },
    }
}

fn machine_rows(
    machine: &crate::core::MachineRow,
    auth: &crate::core::CallerAuthContext<'_>,
    unavailable_hosts: &std::collections::BTreeSet<String>,
) -> [super::PaletteEntry; 3] {
    let name = &machine.name;
    let status = format!(
        "{} · {}",
        machine.health,
        crate::core::upgrade::format_slots_label(machine)
    );
    let inspect = super::PaletteEntry {
        keywords: "host machine inspect".to_owned(),
        action: Some(super::PaletteAction::InspectHost(name.clone())),
        ..entry(
            format!("host:{name}"),
            super::PaletteCategory::Host,
            name.clone(),
            status,
        )
    };
    let (verb, proof) = if machine.pause_reason.is_some() {
        let is_degraded = crate::core::machine_is_degraded(machine);
        let proof = crate::core::prove_machine_resume(auth, name, is_degraded)
            .map(|witness| crate::core::PendingMutation::ResumeMachine { witness });
        ("Resume", proof)
    } else {
        let proof =
            crate::core::prove_machine_pause(auth, name, &[], unavailable_hosts).map(|witness| {
                crate::core::PendingMutation::PauseMachine {
                    witness,
                    reason: "kiln-cockpit-gui palette pause".to_owned(),
                }
            });
        ("Pause", proof)
    };
    let base = entry(
        format!("host-pause:{name}"),
        super::PaletteCategory::Host,
        format!("{verb} host {name}"),
        "machine scheduling".to_owned(),
    );
    let pause = gated(base, proof.map(super::PaletteAction::Mutation));
    let verb = if machine.draining { "Undrain" } else { "Drain" };
    let proof = crate::core::prove_machine_drain(auth, name, !machine.draining).map(|witness| {
        super::PaletteAction::Mutation(crate::core::PendingMutation::DrainMachine { witness })
    });
    let base = entry(
        format!("host-drain:{name}"),
        super::PaletteCategory::Host,
        format!("{verb} host {name}"),
        "machine dispatch drain".to_owned(),
    );
    [inspect, pause, gated(base, proof)]
}

/// Build every palette row for the current snapshot; refused mutations carry an
/// inline `blocked_reason` instead of an action.
#[must_use]
pub fn build_palette_entries(
    snapshot: &crate::core::CockpitSnapshot,
    modules: &crate::core::CockpitModuleConfig,
    auth: &crate::core::CallerAuthContext<'_>,
    unavailable_hosts: &std::collections::BTreeSet<String>,
) -> Vec<super::PaletteEntry> {
    let mut out = Vec::with_capacity(64);
    for &tab in modules.enabled_tabs() {
        let spec = crate::core::module_spec(tab);
        out.push(super::PaletteEntry {
            keywords: format!("view tab {} {}", spec.id, spec.short_label),
            action: Some(super::PaletteAction::SelectTab(tab)),
            ..entry(
                format!("view:{}", spec.id),
                super::PaletteCategory::View,
                format!("Go to {}", spec.label),
                spec.kicker.to_owned(),
            )
        });
    }
    for machine in &snapshot.machines {
        out.extend(machine_rows(machine, auth, unavailable_hosts));
    }
    out.extend(super::sweep::fleet_rows(snapshot, auth));
    out.extend(
        GLOBAL_ACTIONS
            .into_iter()
            .map(|(id, title, keywords, action)| super::PaletteEntry {
                keywords: keywords.to_owned(),
                action: Some(action),
                ..entry(
                    format!("action:{id}"),
                    super::PaletteCategory::Action,
                    title.to_owned(),
                    String::new(),
                )
            }),
    );
    out.truncate(MAX_PALETTE_ENTRIES);
    out
}
