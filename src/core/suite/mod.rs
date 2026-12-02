//! Unit test suite for `crate::core`.

mod alpha;
mod beta;
mod eta;
mod gamma;
mod theta;
mod zeta;

pub(crate) fn test_peer_admin_auth() -> crate::core::CallerAuthContext<'static> {
    crate::core::CallerAuthContext {
        connected: true,
        role: crate::core::TokenRole::Admin,
        is_peer_operator: true,
        principal: "britton",
        machine: "britton-desktop",
        allowed_repos: &[],
    }
}

pub(crate) fn test_kiln_project() -> crate::core::ProjectRecordView {
    crate::core::ProjectRecordView {
        repository: "onixresearch/kiln".to_owned(),
        project: "kiln".to_owned(),
        checkout: Some("/home/brittonr/git/OnixResearch/kiln".to_owned()),
        mode: "dispatchable".to_owned(),
        source: "dynamic".to_owned(),
        enabled: true,
        cairn_detected: true,
        added_at_ms: 0,
    }
}
