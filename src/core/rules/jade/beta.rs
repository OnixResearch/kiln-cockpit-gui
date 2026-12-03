//! Project/Cairn field validators and View 6 form witness validators.

const MAX_CAIRN_TITLE_LINE_CHARS: usize = 200;

/// Inputs for validating a View 6 Cairn promote-to-work-queue mutation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CairnPromoteValidationSpec<'a> {
    pub repository: &'a str,
    pub change_id: &'a str,
    pub is_archived: bool,
    pub has_validation_passed: bool,
    pub task_done: u32,
    pub task_total: u32,
    pub priority_raw: &'a str,
    pub is_interactive: bool,
    pub permitted_paths_raw: &'a str,
    pub budget_attempts_raw: &'a str,
}

pub(crate) fn validate_project_slug(raw: &str) -> Result<String, String> {
    let cleaned = crate::core::schema::clean_inline_text(raw);
    if cleaned.is_empty()
        || cleaned.len() > crate::core::MAX_PROJECT_SLUG_CHARS
        || cleaned.contains("..")
        || !cleaned
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(format!(
            "Project slug must be 1..={} safe slug characters.",
            crate::core::MAX_PROJECT_SLUG_CHARS
        ));
    }
    Ok(cleaned)
}

pub(crate) fn validate_project_checkout(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw_str) = raw else {
        return Ok(None);
    };
    if raw_str.chars().any(char::is_control) {
        return Err("Checkout path contains disallowed control characters.".to_owned());
    }
    let cleaned = raw_str.trim();
    if cleaned.is_empty() {
        return Ok(None);
    }
    if cleaned.len() > crate::core::MAX_PROJECT_CHECKOUT_BYTES {
        return Err(format!(
            "Checkout path exceeds {} bytes.",
            crate::core::MAX_PROJECT_CHECKOUT_BYTES
        ));
    }
    if !cleaned.starts_with('/') || cleaned.split('/').any(|seg| seg == "..") {
        return Err("Checkout path must be an absolute path without '..' segments.".to_owned());
    }
    Ok(Some(cleaned.to_owned()))
}

pub(crate) fn validate_cairn_change_id(
    raw: &str,
) -> Result<kiln_fleet_core::wire_types::CairnChangeId, String> {
    kiln_fleet_core::wire_types::CairnChangeId::parse(raw.trim())
}

pub(crate) fn parse_project_mode(
    raw: &str,
) -> Result<kiln_fleet_core::wire_types::ProjectMode, String> {
    match crate::core::schema::clean_inline_text(raw)
        .to_ascii_lowercase()
        .as_str()
    {
        "observed" => Ok(kiln_fleet_core::wire_types::ProjectMode::Observed),
        "dispatchable" => Ok(kiln_fleet_core::wire_types::ProjectMode::Dispatchable),
        _ => Err("Project mode must be 'observed' or 'dispatchable'.".to_owned()),
    }
}

pub(crate) fn parse_cairn_artifact_kind(
    raw: &str,
) -> Result<kiln_fleet_core::wire_types::CairnArtifactKind, String> {
    match crate::core::schema::clean_inline_text(raw)
        .to_ascii_lowercase()
        .as_str()
    {
        "proposal" => Ok(kiln_fleet_core::wire_types::CairnArtifactKind::Proposal),
        "design" => Ok(kiln_fleet_core::wire_types::CairnArtifactKind::Design),
        "tasks" => Ok(kiln_fleet_core::wire_types::CairnArtifactKind::Tasks),
        _ => Err("Artifact must be 'proposal', 'design', or 'tasks'.".to_owned()),
    }
}

pub(crate) fn parse_cairn_depend_action(
    raw: &str,
) -> Result<kiln_fleet_core::wire_types::CairnDependAction, String> {
    match crate::core::schema::clean_inline_text(raw)
        .to_ascii_lowercase()
        .as_str()
    {
        "add" => Ok(kiln_fleet_core::wire_types::CairnDependAction::Add),
        "remove" => Ok(kiln_fleet_core::wire_types::CairnDependAction::Remove),
        _ => Err("Dependency action must be 'add' or 'remove'.".to_owned()),
    }
}

/// Build the relative API subpath for `GET {prefix}/cairn/detail`.
pub fn build_cairn_detail_subpath(
    repository: &str,
    change_id: &str,
    archived: bool,
) -> Result<String, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    let cid = validate_cairn_change_id(change_id)?;
    Ok(format!(
        "/cairn/detail?repository={}&change={}&archived={archived}",
        crate::core::schema::percent_encode_query_component(repo.as_str()),
        crate::core::schema::percent_encode_query_component(cid.as_str()),
    ))
}

/// Validate the View 6 `+ ENROLL PROJECT` form and mint a sealed
/// [`crate::core::PendingMutation::EnrollProject`].
pub fn validate_project_enroll_form(
    auth: &crate::core::CallerAuthContext<'_>,
    form: &crate::core::ProjectEnrollForm,
    expected_rv: Option<u64>,
) -> Result<crate::core::PendingMutation, String> {
    let project = validate_project_slug(&form.project)?;
    let checkout = validate_project_checkout(Some(&form.checkout))?;
    let witness =
        crate::core::prove_project_enroll(auth, &form.repository, &project, checkout.as_deref())
            .map_err(|b| b.reason())?;
    let mode = if form.dispatchable {
        crate::core::codec::garnet::alpha::project_mode_str(
            kiln_fleet_core::wire_types::ProjectMode::Dispatchable,
        )
        .to_owned()
    } else {
        crate::core::codec::garnet::alpha::project_mode_str(
            kiln_fleet_core::wire_types::ProjectMode::Observed,
        )
        .to_owned()
    };
    Ok(crate::core::PendingMutation::EnrollProject {
        witness,
        mode,
        expected_rv,
    })
}

/// Validate the View 6 `+ NEW CAIRN CHANGE` form and mint a sealed
/// [`crate::core::PendingMutation::CairnCreate`].
pub fn validate_cairn_create_form(
    auth: &crate::core::CallerAuthContext<'_>,
    projects: &[crate::core::ProjectRecordView],
    existing_changes: &[crate::core::CairnChangeSummaryView],
    form: &crate::core::CairnCreateForm,
) -> Result<crate::core::PendingMutation, String> {
    if form
        .request
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))
    {
        return Err("Problem / request contains disallowed control characters.".to_owned());
    }
    let request = form.request.trim().to_owned();
    if request.is_empty() {
        return Err("Problem / request must not be empty.".to_owned());
    }
    if request.len() > crate::core::MAX_CAIRN_REQUEST_BYTES {
        return Err(format!(
            "Problem / request exceeds {} bytes.",
            crate::core::MAX_CAIRN_REQUEST_BYTES
        ));
    }
    let has_checkout = crate::core::project_has_checkout(projects, &form.repository);
    let has_existing_change = existing_changes.iter().any(|c| {
        !c.archived
            && !c.stage.eq_ignore_ascii_case("archived")
            && c.repository
                .trim()
                .eq_ignore_ascii_case(form.repository.trim())
            && c.change_id == form.change_id.trim()
    });
    let title_line: String = request
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(&request)
        .trim()
        .chars()
        .take(MAX_CAIRN_TITLE_LINE_CHARS)
        .collect();
    let witness = crate::core::prove_cairn_create(
        auth,
        &kiln_fleet_core::action_witnesses::CairnCreateInput {
            repository: &form.repository,
            change_id: &form.change_id,
            project_has_checkout: has_checkout,
            already_exists: has_existing_change,
            title: &title_line,
        },
    )
    .map_err(|b| b.reason())?;
    let domain = crate::core::schema::clean_inline_text(&form.domain);
    let domain_opt = if domain.is_empty() {
        None
    } else {
        Some(domain)
    };
    Ok(crate::core::PendingMutation::CairnCreate {
        witness,
        request,
        domain: domain_opt,
    })
}

/// Validate View 6 Cairn promote-to-work-queue inputs and mint a sealed
/// [`crate::core::PendingMutation::CairnPromote`].
pub fn validate_cairn_promote_inputs(
    auth: &crate::core::CallerAuthContext<'_>,
    projects: &[crate::core::ProjectRecordView],
    spec: &CairnPromoteValidationSpec<'_>,
) -> Result<crate::core::PendingMutation, String> {
    let priority =
        u16::from(kiln_fleet_core::wire_types::WorkPriority::parse(spec.priority_raw)?.get());
    let budget_attempts =
        kiln_fleet_core::wire_types::AttemptBudget::parse(spec.budget_attempts_raw)?.get();
    let permitted_paths: Vec<String> = spec
        .permitted_paths_raw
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
    let witness = crate::core::prove_cairn_promote(
        auth,
        &crate::core::CairnPromoteInput {
            repository: spec.repository,
            change_id: spec.change_id,
            project_has_checkout: crate::core::project_has_checkout(projects, spec.repository),
            is_dispatchable: crate::core::project_is_dispatchable(projects, spec.repository),
            archived: spec.is_archived,
            validation_passed: spec.has_validation_passed,
            task_done: spec.task_done,
            task_total: spec.task_total,
            priority,
            budget_attempts,
        },
    )
    .map_err(|b| b.reason())?;
    Ok(crate::core::PendingMutation::CairnPromote {
        witness,
        interactive: spec.is_interactive,
        permitted_paths,
    })
}
