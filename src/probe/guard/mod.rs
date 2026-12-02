//! Fail-closed witness and illegal-mutation regression tests across all cockpit views.

pub(super) mod fleet;
pub(super) mod gate;
pub(super) mod lifecycle;
pub(super) mod queue;
pub(super) mod studio;
pub(super) mod terminal;

pub(super) fn make_whoami(
    role: kiln_fleet_core::tokens::TokenRole,
    token_id: Option<&str>,
    allowed_repos: Vec<&str>,
    machine: &str,
) -> kiln_fleet_core::wire_types::CallerWhoamiDto {
    let is_admin = matches!(role, kiln_fleet_core::tokens::TokenRole::Admin);
    kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "tester@onix.dev".to_owned(),
        machine: machine.to_owned(),
        user_login: Some("tester@onix.dev".to_owned()),
        token_id: token_id.map(ToOwned::to_owned),
        role,
        allowed_repos: allowed_repos.into_iter().map(ToOwned::to_owned).collect(),
        can_mutate_work: !matches!(role, kiln_fleet_core::tokens::TokenRole::ReadOnly),
        can_write_cairn: matches!(
            role,
            kiln_fleet_core::tokens::TokenRole::RepoWriter
                | kiln_fleet_core::tokens::TokenRole::Admin
        ),
        can_manage_projects: is_admin,
        can_control_panes: !matches!(role, kiln_fleet_core::tokens::TokenRole::ReadOnly),
        is_admin,
    }
}

#[test]
fn all_views_illegal_mutations_are_unrepresentable() -> Result<(), String> {
    let tags = super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(64);
    studio::verify_role_matrix_and_header(&tags, &mut violations)?;
    fleet::verify_machines_illegal_mutations()?;
    fleet::verify_claims_illegal_mutations()?;
    queue::verify_work_illegal_mutations()?;
    queue::verify_merge_illegal_mutations()?;
    terminal::verify_panes_and_rio_illegal_mutations()?;
    lifecycle::verify_cairn_illegal_mutations()?;
    studio::verify_egglog_illegal_mutations(&tags, &mut violations)?;
    if !violations.is_empty() {
        return Err(super::engine::geom::format_violations_report(&violations));
    }
    Ok(())
}

pub(super) fn promote_input(
    is_dispatchable: bool,
    is_validation_passed: bool,
    task_done: u32,
    task_total: u32,
) -> crate::core::CairnPromoteInput<'static> {
    crate::core::CairnPromoteInput {
        repository: "onixresearch/kiln",
        change_id: "chg-a",
        project_has_checkout: true,
        is_dispatchable,
        archived: false,
        validation_passed: is_validation_passed,
        task_done,
        task_total,
        priority: 80,
        budget_attempts: 3,
    }
}
