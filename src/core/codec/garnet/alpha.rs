//! Project-record JSON decoder and shared project/Cairn wire enum labels.

pub(crate) const fn project_mode_str(
    mode: kiln_fleet_core::wire_types::ProjectMode,
) -> &'static str {
    match mode {
        kiln_fleet_core::wire_types::ProjectMode::Observed => "observed",
        kiln_fleet_core::wire_types::ProjectMode::Dispatchable => "dispatchable",
    }
}

const fn project_source_str(source: kiln_fleet_core::wire_types::ProjectSource) -> &'static str {
    match source {
        kiln_fleet_core::wire_types::ProjectSource::Static => "static",
        kiln_fleet_core::wire_types::ProjectSource::Dynamic => "dynamic",
    }
}

pub(crate) const fn cairn_stage_str(
    stage: kiln_fleet_core::wire_types::CairnStage,
) -> &'static str {
    match stage {
        kiln_fleet_core::wire_types::CairnStage::Proposal => "proposal",
        kiln_fleet_core::wire_types::CairnStage::Design => "design",
        kiln_fleet_core::wire_types::CairnStage::Tasks => "tasks",
        kiln_fleet_core::wire_types::CairnStage::Ready => "ready",
        kiln_fleet_core::wire_types::CairnStage::Archived => "archived",
    }
}

fn parse_project_from_dto(
    dto: kiln_fleet_core::wire_types::ProjectRecordDto,
) -> Option<crate::core::ProjectRecordView> {
    let repository = crate::core::schema::clean_inline_text(&dto.repository);
    if repository.is_empty() {
        return None;
    }
    let cleaned_project = crate::core::schema::clean_inline_text(&dto.project);
    let project = if cleaned_project.is_empty() {
        repository
            .rsplit('/')
            .next()
            .unwrap_or(&repository)
            .to_owned()
    } else {
        cleaned_project
    };
    Some(crate::core::ProjectRecordView {
        repository,
        project,
        checkout: crate::core::schema::clean_opt_string(dto.checkout),
        mode: project_mode_str(dto.mode).to_owned(),
        source: project_source_str(dto.source).to_owned(),
        enabled: dto.enabled,
        cairn_detected: dto.cairn_detected,
        added_at_ms: dto.added_at_ms,
    })
}

fn parse_project_legacy(item: &serde_json::Value) -> Option<crate::core::ProjectRecordView> {
    let obj = item.as_object()?;
    let repository = obj
        .get("repository")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let project = obj
        .get("project")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            repository
                .rsplit('/')
                .next()
                .unwrap_or(&repository)
                .to_owned()
        });
    let checkout = obj
        .get("checkout")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty());
    let mode = obj
        .get("mode")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "observed".to_owned())
        .to_ascii_lowercase();
    let source = obj
        .get("source")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dynamic".to_owned())
        .to_ascii_lowercase();
    let is_enabled = obj
        .get("enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let is_cairn_detected = obj
        .get("cairn_detected")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let added_at_ms = obj
        .get("added_at_ms")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    Some(crate::core::ProjectRecordView {
        repository,
        project,
        checkout,
        mode,
        source,
        enabled: is_enabled,
        cairn_detected: is_cairn_detected,
        added_at_ms,
    })
}

/// Parse `GET {prefix}/projects` JSON into typed [`crate::core::ProjectRecordView`] rows,
/// preferring `ProjectRecordDto` deserialization with graceful legacy fallback.
/// Returns an empty list on missing/unexpected payloads.
#[must_use]
pub fn parse_projects_json(value: &serde_json::Value) -> Vec<crate::core::ProjectRecordView> {
    let items = value
        .get("projects")
        .and_then(serde_json::Value::as_array)
        .or_else(|| value.as_array());
    let Some(arr) = items else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            if let Ok(dto) =
                serde_json::from_value::<kiln_fleet_core::wire_types::ProjectRecordDto>(item.clone())
            {
                return parse_project_from_dto(dto);
            }
            parse_project_legacy(item)
        })
        .collect()
}
