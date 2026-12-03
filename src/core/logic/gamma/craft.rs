//! Work admission form validation and typed work queue mutation builders.

/// Validate the View 3 `+ ADMIT WORK` form against caller auth and enrolled projects,
/// minting a sealed [`crate::core::PendingMutation::AdmitWork`].
pub fn validate_work_admit_form(
    auth: &kiln_fleet_core::action_witnesses::CallerAuthContext<'_>,
    projects: &[crate::core::ProjectRecordView],
    form: &crate::core::WorkAdmitForm,
) -> Result<crate::core::PendingMutation, String> {
    let title = crate::core::schema::clean_inline_text(&form.title);
    if title.is_empty() {
        return Err("Work title must not be empty.".to_owned());
    }
    let requested_outcome = form
        .requested_outcome
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect::<String>()
        .trim()
        .to_owned();
    if requested_outcome.is_empty() {
        return Err("Requested outcome / prompt must not be empty.".to_owned());
    }
    let priority =
        u16::from(kiln_fleet_core::wire_types::WorkPriority::parse(&form.priority)?.get());
    let budget_attempts =
        kiln_fleet_core::wire_types::AttemptBudget::parse(&form.budget_attempts)?.get();
    let permitted_paths: Vec<String> = form
        .permitted_paths
        .split(',')
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
        .collect();
    if permitted_paths.len() > crate::core::MAX_WORK_PERMITTED_PATHS {
        return Err(format!(
            "At most {} permitted paths are allowed.",
            crate::core::MAX_WORK_PERMITTED_PATHS
        ));
    }
    let is_enrolled_dispatchable = crate::core::project_is_dispatchable(projects, &form.repository);
    let witness = kiln_fleet_core::action_witnesses::prove_work_admit(
        auth,
        &kiln_fleet_core::action_witnesses::WorkAdmitInput {
            repository: &form.repository,
            is_enrolled_dispatchable,
            title: &title,
            priority,
            budget_attempts,
        },
    )
    .map_err(|b| b.reason())?;
    Ok(crate::core::PendingMutation::AdmitWork {
        witness,
        requested_outcome,
        permitted_paths,
        interactive: form.interactive,
    })
}

pub(super) fn validate_work_id(
    raw: &str,
) -> Result<kiln_fleet_core::wire_types::HexIdentity, String> {
    kiln_fleet_core::wire_types::HexIdentity::parse(raw.trim())
}

fn parse_work_priority_u64(
    priority: u64,
) -> Result<kiln_fleet_core::wire_types::WorkPriority, String> {
    let narrow = u16::try_from(priority).map_err(|_| {
        format!(
            "work priority {priority} must be within {}..={}",
            kiln_fleet_core::wire_types::WorkPriority::MIN,
            kiln_fleet_core::wire_types::WorkPriority::MAX
        )
    })?;
    kiln_fleet_core::wire_types::WorkPriority::from_u16(narrow)
}

/// Build the typed [`kiln_fleet_core::wire_types::WorkAdmitRequest`] for `POST /v1/work/admit`.
pub fn build_admit_work_request(
    spec: &crate::core::AdmitWorkSpec<'_>,
) -> Result<kiln_fleet_core::wire_types::WorkAdmitRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(spec.repository)?;
    let title = crate::core::schema::clean_inline_text(spec.title);
    if title.is_empty() {
        return Err("Work title must not be empty.".to_owned());
    }
    let requested_outcome = spec
        .requested_outcome
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect::<String>()
        .trim()
        .to_owned();
    if requested_outcome.is_empty() {
        return Err("Requested outcome / prompt must not be empty.".to_owned());
    }
    let prio = parse_work_priority_u64(spec.priority)?;
    let budget = kiln_fleet_core::wire_types::AttemptBudget::new(spec.budget_attempts)?;
    let cleaned_paths: Vec<String> = spec
        .permitted_paths
        .iter()
        .map(|s| crate::core::schema::clean_inline_text(s))
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned_paths.len() > crate::core::MAX_WORK_PERMITTED_PATHS {
        return Err(format!(
            "At most {} permitted paths are allowed.",
            crate::core::MAX_WORK_PERMITTED_PATHS
        ));
    }
    Ok(kiln_fleet_core::wire_types::WorkAdmitRequest {
        repository: repo,
        title,
        requested_outcome,
        priority: prio,
        permitted_paths: cleaned_paths,
        interactive: spec.is_interactive,
        budget_attempts: budget,
        tenant: None,
    })
}

/// Attach an optional validated [`kiln_fleet_core::wire_types::TenantId`] to a [`kiln_fleet_core::wire_types::WorkAdmitRequest`].
#[cfg(test)]
pub fn attach_tenant_to_work_request(
    mut req: kiln_fleet_core::wire_types::WorkAdmitRequest,
    tenant: Option<&str>,
) -> Result<kiln_fleet_core::wire_types::WorkAdmitRequest, String> {
    req.tenant = match tenant.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(kiln_fleet_core::wire_types::TenantId::parse(raw)?),
        None => None,
    };
    Ok(req)
}

/// Build the JSON payload for `POST /v1/work/admit` from [`kiln_fleet_core::wire_types::WorkAdmitRequest`].
#[cfg(test)]
pub fn build_admit_work_payload(
    spec: &crate::core::AdmitWorkSpec<'_>,
) -> Result<serde_json::Value, String> {
    let req = build_admit_work_request(spec)?;
    crate::core::schema::serialize_wire_request(&req)
}

/// Build `(subpath, WorkPriorityRequest)` for `POST /v1/work/{work_id}/priority`
/// with optional CAS `expected_rv`.
pub fn build_reprioritize_work_typed_cas(
    work_id: &str,
    priority: u64,
    expected_rv: Option<u64>,
) -> Result<(String, kiln_fleet_core::wire_types::WorkPriorityRequest), String> {
    let id = validate_work_id(work_id)?;
    let priority = parse_work_priority_u64(priority)?;
    Ok((
        format!("/work/{id}/priority"),
        kiln_fleet_core::wire_types::WorkPriorityRequest {
            priority,
            expected_rv,
        },
    ))
}

/// Build `(subpath, WorkPriorityRequest)` for `POST /v1/work/{work_id}/priority`.
#[cfg(test)]
pub fn build_reprioritize_work_typed(
    work_id: &str,
    priority: u64,
) -> Result<(String, kiln_fleet_core::wire_types::WorkPriorityRequest), String> {
    build_reprioritize_work_typed_cas(work_id, priority, None)
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/priority`.
#[cfg(test)]
pub fn build_reprioritize_work_request(
    work_id: &str,
    priority: u64,
) -> Result<(String, serde_json::Value), String> {
    let (path, req) = build_reprioritize_work_typed(work_id, priority)?;
    Ok((path, crate::core::schema::serialize_wire_request(&req)?))
}

/// Build `(subpath, WorkResetBudgetRequest)` for `POST /v1/work/{work_id}/reset-budget`.
pub fn build_reset_work_budget_typed(
    work_id: &str,
    add_attempts: u32,
) -> Result<(String, kiln_fleet_core::wire_types::WorkResetBudgetRequest), String> {
    let id = validate_work_id(work_id)?;
    let add_attempts = kiln_fleet_core::wire_types::AttemptBudget::new(add_attempts)?;
    Ok((
        format!("/work/{id}/reset-budget"),
        kiln_fleet_core::wire_types::WorkResetBudgetRequest { add_attempts },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/reset-budget`.
#[cfg(test)]
pub fn build_reset_work_budget_request(
    work_id: &str,
    add_attempts: u32,
) -> Result<(String, serde_json::Value), String> {
    let (path, req) = build_reset_work_budget_typed(work_id, add_attempts)?;
    Ok((path, crate::core::schema::serialize_wire_request(&req)?))
}

/// Build `(subpath, WorkPromoteFleetRequest)` for `POST /v1/work/{work_id}/promote-fleet`.
pub fn build_promote_work_fleet_typed(
    work_id: &str,
    interactive: bool,
) -> Result<(String, kiln_fleet_core::wire_types::WorkPromoteFleetRequest), String> {
    let id = validate_work_id(work_id)?;
    Ok((
        format!("/work/{id}/promote-fleet"),
        kiln_fleet_core::wire_types::WorkPromoteFleetRequest {
            interactive,
            permitted_paths: None,
        },
    ))
}

/// Build `(subpath, payload)` for `POST /v1/work/{work_id}/promote-fleet`.
#[cfg(test)]
pub fn build_promote_work_fleet_request(
    work_id: &str,
    interactive: bool,
) -> Result<(String, serde_json::Value), String> {
    let (path, req) = build_promote_work_fleet_typed(work_id, interactive)?;
    Ok((path, crate::core::schema::serialize_wire_request(&req)?))
}
