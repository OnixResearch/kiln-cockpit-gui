//! Typed request builders for project enroll/remove and Cairn create/artifact endpoints.

/// Build validated typed `ProjectEnrollRequest` for `POST {prefix}/projects/enroll`
/// with optional CAS `expected_rv`.
pub fn build_enroll_project_request_cas(
    repository: &str,
    project: &str,
    checkout: Option<&str>,
    mode: &str,
    expected_rv: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::ProjectEnrollRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    let slug = super::beta::validate_project_slug(project)?;
    let checkout_val = super::beta::validate_project_checkout(checkout)?;
    let mode_val = super::beta::parse_project_mode(mode)?;
    Ok(kiln_fleet_core::wire_types::ProjectEnrollRequest {
        repository: repo,
        project: Some(slug),
        checkout: checkout_val,
        mode: mode_val,
        expected_rv,
    })
}

/// Build validated typed `ProjectEnrollRequest` for `POST {prefix}/projects/enroll`.
#[cfg(test)]
pub fn build_enroll_project_request(
    repository: &str,
    project: &str,
    checkout: Option<&str>,
    mode: &str,
) -> Result<kiln_fleet_core::wire_types::ProjectEnrollRequest, String> {
    build_enroll_project_request_cas(repository, project, checkout, mode, None)
}

/// Build validated JSON payload for `POST {prefix}/projects/enroll`.
#[cfg(test)]
pub fn build_enroll_project_payload(
    repository: &str,
    project: &str,
    checkout: Option<&str>,
    mode: &str,
) -> Result<serde_json::Value, String> {
    let req = build_enroll_project_request(repository, project, checkout, mode)?;
    crate::core::schema::serialize_wire_request(&req)
}

/// Build validated typed `ProjectRemoveRequest` for `POST {prefix}/projects/remove`
/// with optional CAS `expected_rv`.
pub fn build_remove_project_request_cas(
    repository: &str,
    cancel_queued_work: bool,
    expected_rv: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::ProjectRemoveRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    Ok(kiln_fleet_core::wire_types::ProjectRemoveRequest {
        repository: repo,
        cancel_queued_work,
        expected_rv,
    })
}

/// Build validated typed `ProjectRemoveRequest` for `POST {prefix}/projects/remove`.
#[cfg(test)]
pub fn build_remove_project_request(
    repository: &str,
    cancel_queued_work: bool,
) -> Result<kiln_fleet_core::wire_types::ProjectRemoveRequest, String> {
    build_remove_project_request_cas(repository, cancel_queued_work, None)
}

/// Build validated JSON payload for `POST {prefix}/projects/remove`.
#[cfg(test)]
pub fn build_remove_project_payload(
    repository: &str,
    cancel_queued_work: bool,
) -> Result<serde_json::Value, String> {
    let req = build_remove_project_request(repository, cancel_queued_work)?;
    crate::core::schema::serialize_wire_request(&req)
}

/// Build validated typed `CairnCreateRequest` for `POST {prefix}/cairn/create`.
pub fn build_cairn_create_request(
    repository: &str,
    change_id: &str,
    request: &str,
    domain: Option<&str>,
) -> Result<kiln_fleet_core::wire_types::CairnCreateRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    let cid = super::beta::validate_cairn_change_id(change_id)?;
    if request
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))
    {
        return Err("Problem / request contains disallowed control characters.".to_owned());
    }
    let cleaned_request = request.trim().to_owned();
    if cleaned_request.is_empty() {
        return Err("Problem / request must not be empty.".to_owned());
    }
    if cleaned_request.len() > crate::core::MAX_CAIRN_REQUEST_BYTES {
        return Err(format!(
            "Problem / request exceeds {} bytes.",
            crate::core::MAX_CAIRN_REQUEST_BYTES
        ));
    }
    let cleaned_domain = domain
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty());
    Ok(kiln_fleet_core::wire_types::CairnCreateRequest {
        repository: repo,
        change_id: cid,
        request: cleaned_request,
        domain: cleaned_domain,
    })
}

/// Build validated typed `CairnArtifactRequest` for `POST {prefix}/cairn/artifact`
/// with optional CAS `expected_blake3`.
pub fn build_cairn_artifact_request_cas(
    repository: &str,
    change_id: &str,
    artifact: &str,
    content: &str,
    expected_blake3: Option<String>,
) -> Result<kiln_fleet_core::wire_types::CairnArtifactRequest, String> {
    let repo = crate::core::schema::validate_repo_slug(repository)?;
    let cid = super::beta::validate_cairn_change_id(change_id)?;
    let art = super::beta::parse_cairn_artifact_kind(artifact)?;
    if content.contains('\0') {
        return Err("Artifact content must not contain NUL bytes.".to_owned());
    }
    if content.trim().is_empty() {
        return Err("Artifact content must not be empty.".to_owned());
    }
    if content.len() > crate::core::MAX_CAIRN_ARTIFACT_BYTES {
        return Err(format!(
            "Artifact content exceeds {} bytes.",
            crate::core::MAX_CAIRN_ARTIFACT_BYTES
        ));
    }
    let cleaned_blake3 = expected_blake3
        .map(|s| crate::core::schema::clean_inline_text(&s))
        .filter(|s| !s.is_empty());
    Ok(kiln_fleet_core::wire_types::CairnArtifactRequest {
        repository: repo,
        change_id: cid,
        artifact: art,
        content: content.to_owned(),
        expected_blake3: cleaned_blake3,
    })
}

/// Build validated typed `CairnArtifactRequest` for `POST {prefix}/cairn/artifact`.
#[cfg(test)]
pub fn build_cairn_artifact_request(
    repository: &str,
    change_id: &str,
    artifact: &str,
    content: &str,
) -> Result<kiln_fleet_core::wire_types::CairnArtifactRequest, String> {
    build_cairn_artifact_request_cas(repository, change_id, artifact, content, None)
}

/// Build validated JSON payload for `POST {prefix}/cairn/artifact`.
#[cfg(test)]
pub fn build_cairn_artifact_payload(
    repository: &str,
    change_id: &str,
    artifact: &str,
    content: &str,
) -> Result<serde_json::Value, String> {
    let req = build_cairn_artifact_request(repository, change_id, artifact, content)?;
    crate::core::schema::serialize_wire_request(&req)
}
