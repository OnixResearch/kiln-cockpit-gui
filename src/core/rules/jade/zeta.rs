//! Typed request builders for Cairn validate, depend, promote, and archive endpoints.

/// Inputs for building a typed `CairnPromoteRequest` wire payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CairnPromoteSpec<'a> {
    pub repository: &'a str,
    pub change_id: &'a str,
    pub priority: u8,
    pub is_interactive: bool,
    pub permitted_paths: &'a [String],
    pub budget_attempts: u32,
}

/// Build validated typed `CairnValidateRequest` for `POST {prefix}/cairn/validate`.
pub fn build_cairn_validate_request(
    repository: &str,
    change_id: &str,
) -> Result<kiln_fleet_core::wire_types::CairnValidateRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    let cid = super::beta::validate_cairn_change_id(change_id)?;
    Ok(kiln_fleet_core::wire_types::CairnValidateRequest {
        repository: repo,
        change_id: cid,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/validate`.
#[cfg(test)]
pub fn build_cairn_validate_payload(
    repository: &str,
    change_id: &str,
) -> Result<serde_json::Value, String> {
    let req = build_cairn_validate_request(repository, change_id)?;
    crate::core::schema::serialize_wire_request(&req)
}

/// Build validated typed `CairnDependRequest` for `POST {prefix}/cairn/depend`.
pub fn build_cairn_depend_request(
    repository: &str,
    change_id: &str,
    dependency: &str,
    action: &str,
) -> Result<kiln_fleet_core::wire_types::CairnDependRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    let cid = super::beta::validate_cairn_change_id(change_id)?;
    let dep = super::beta::validate_cairn_change_id(dependency)?;
    if cid == dep {
        return Err("A Cairn change cannot depend on itself.".to_owned());
    }
    let act = super::beta::parse_cairn_depend_action(action)?;
    Ok(kiln_fleet_core::wire_types::CairnDependRequest {
        repository: repo,
        change_id: cid,
        dependency: dep,
        action: act,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/depend`.
#[cfg(test)]
pub fn build_cairn_depend_payload(
    repository: &str,
    change_id: &str,
    dependency: &str,
    action: &str,
) -> Result<serde_json::Value, String> {
    let req = build_cairn_depend_request(repository, change_id, dependency, action)?;
    crate::core::schema::serialize_wire_request(&req)
}

/// Build validated typed `CairnPromoteRequest` for `POST {prefix}/cairn/promote`.
pub fn build_cairn_promote_request(
    spec: &CairnPromoteSpec<'_>,
) -> Result<kiln_fleet_core::wire_types::CairnPromoteRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(spec.repository)?;
    let cid = super::beta::validate_cairn_change_id(spec.change_id)?;
    let prio = kiln_fleet_core::wire_types::WorkPriority::new(spec.priority)?;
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
    Ok(kiln_fleet_core::wire_types::CairnPromoteRequest {
        repository: repo,
        change_id: cid,
        priority: prio,
        interactive: spec.is_interactive,
        permitted_paths: cleaned_paths,
        budget_attempts: budget,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/promote`.
#[cfg(test)]
pub fn build_cairn_promote_payload(
    spec: &CairnPromoteSpec<'_>,
) -> Result<serde_json::Value, String> {
    let req = build_cairn_promote_request(spec)?;
    crate::core::schema::serialize_wire_request(&req)
}

/// Build validated typed `CairnArchiveRequest` for `POST {prefix}/cairn/archive`.
pub fn build_cairn_archive_request(
    repository: &str,
    change_id: &str,
    reason: Option<&str>,
) -> Result<kiln_fleet_core::wire_types::CairnArchiveRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    let cid = super::beta::validate_cairn_change_id(change_id)?;
    let reason_val = match reason {
        None => None,
        Some(raw) => {
            if raw.chars().any(|ch| ch.is_control() && ch != '\t') {
                return Err("Archive reason contains disallowed control characters.".to_owned());
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else if trimmed.len() > crate::core::MAX_CAIRN_ARCHIVE_REASON_BYTES {
                return Err(format!(
                    "Archive reason exceeds {} bytes.",
                    crate::core::MAX_CAIRN_ARCHIVE_REASON_BYTES
                ));
            } else {
                Some(trimmed.to_owned())
            }
        }
    };
    Ok(kiln_fleet_core::wire_types::CairnArchiveRequest {
        repository: repo,
        change_id: cid,
        reason: reason_val,
    })
}

/// Build validated JSON payload for `POST {prefix}/cairn/archive`.
#[cfg(test)]
pub fn build_cairn_archive_payload(
    repository: &str,
    change_id: &str,
    reason: Option<&str>,
) -> Result<serde_json::Value, String> {
    let req = build_cairn_archive_request(repository, change_id, reason)?;
    crate::core::schema::serialize_wire_request(&req)
}
