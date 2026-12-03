//! Exhaustive viewport sweeps, randomized Bombadil exploration, and edge-state suites.

pub(super) mod chaos;
pub(super) mod corner;
pub(super) mod deltas;
pub(super) mod full;
pub(super) mod moves;
pub(super) mod quota;

pub(super) const MAX_COLLECTED_VIOLATIONS: usize = 8_192;

pub(super) const ALL_TABS: [crate::core::CockpitTab; 9] = [
    crate::core::CockpitTab::Machines,
    crate::core::CockpitTab::Inbox,
    crate::core::CockpitTab::Claims,
    crate::core::CockpitTab::Work,
    crate::core::CockpitTab::MergeQueue,
    crate::core::CockpitTab::Panes,
    crate::core::CockpitTab::Cairn,
    crate::core::CockpitTab::Editor,
    crate::core::CockpitTab::Egglog,
];

pub(super) fn push_violations(
    dst: &mut Vec<super::engine::model::Violation>,
    found: Vec<super::engine::model::Violation>,
) {
    for v in found {
        if dst.len() < MAX_COLLECTED_VIOLATIONS {
            dst.push(v);
        }
    }
}

pub(super) fn push_one_violation(
    dst: &mut Vec<super::engine::model::Violation>,
    kind: super::engine::model::ViolationKind,
    context: String,
    detail: String,
) {
    if dst.len() < MAX_COLLECTED_VIOLATIONS {
        dst.push(super::engine::model::Violation {
            kind,
            context,
            detail,
        });
    }
}

pub(super) fn peer_admin_auth() -> crate::core::CallerAuthContext<'static> {
    crate::core::CallerAuthContext {
        connected: true,
        role: kiln_fleet_core::tokens::TokenRole::Admin,
        is_peer_operator: true,
        principal: "britton@onix.dev",
        machine: "britton-desktop-primary-workstation",
        allowed_repos: &[],
    }
}
