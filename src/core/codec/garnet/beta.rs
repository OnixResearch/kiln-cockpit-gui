//! Cairn change-summary and validation-result JSON decoders.

fn obj_bool(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    obj.get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn obj_u32(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> u32 {
    obj.get(key)
        .and_then(serde_json::Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0)
}

fn parse_cairn_change_from_dto(
    dto: kiln_fleet_core::wire_types::CairnChangeSummaryDto,
) -> Option<crate::core::CairnChangeSummaryView> {
    let repository = crate::core::schema::clean_inline_text(&dto.repository);
    let change_id = crate::core::schema::clean_inline_text(&dto.change_id);
    if repository.is_empty() || change_id.is_empty() {
        return None;
    }
    let stage = super::alpha::cairn_stage_str(dto.stage).to_owned();
    let is_archived =
        dto.archived || dto.stage == kiln_fleet_core::wire_types::CairnStage::Archived;
    let depends_on = dto
        .depends_on
        .into_iter()
        .map(|s| crate::core::schema::clean_inline_text(&s))
        .filter(|s| !s.is_empty())
        .collect();
    Some(crate::core::CairnChangeSummaryView {
        repository,
        change_id,
        stage,
        archived: is_archived,
        has_proposal: dto.has_proposal,
        has_design: dto.has_design,
        has_tasks: dto.has_tasks,
        task_done: dto.task_done,
        task_total: dto.task_total,
        depends_on,
        summary: crate::core::schema::clean_inline_text(&dto.summary),
        updated_ms: dto.updated_ms,
    })
}

fn parse_cairn_change_legacy(
    item: &serde_json::Value,
) -> Option<crate::core::CairnChangeSummaryView> {
    let obj = item.as_object()?;
    let repository = obj
        .get("repository")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let change_id = obj
        .get("change_id")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let is_raw_archived = obj_bool(obj, "archived");
    let stage = obj
        .get("stage")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| {
            if is_raw_archived {
                "archived".to_owned()
            } else {
                "proposal".to_owned()
            }
        });
    let is_archived = is_raw_archived || stage == "archived";
    Some(crate::core::CairnChangeSummaryView {
        repository,
        change_id,
        stage,
        archived: is_archived,
        has_proposal: obj_bool(obj, "has_proposal"),
        has_design: obj_bool(obj, "has_design"),
        has_tasks: obj_bool(obj, "has_tasks"),
        task_done: obj_u32(obj, "task_done"),
        task_total: obj_u32(obj, "task_total"),
        depends_on: crate::core::codec::amber::alpha::clean_string_list(
            obj.get("depends_on").and_then(serde_json::Value::as_array),
        ),
        summary: obj
            .get("summary")
            .and_then(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .unwrap_or_default(),
        updated_ms: obj
            .get("updated_ms")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
    })
}

/// Parse `GET {prefix}/cairn/changes` JSON into typed [`crate::core::CairnChangeSummaryView`] rows,
/// preferring `CairnChangeSummaryDto` deserialization with graceful legacy fallback.
/// Returns an empty list on missing/unexpected payloads.
#[must_use]
pub fn parse_cairn_changes_json(
    value: &serde_json::Value,
) -> Vec<crate::core::CairnChangeSummaryView> {
    let items = value
        .get("changes")
        .and_then(serde_json::Value::as_array)
        .or_else(|| value.as_array());
    let Some(arr) = items else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            if let Ok(dto) = serde_json::from_value::<
                kiln_fleet_core::wire_types::CairnChangeSummaryDto,
            >(item.clone())
            {
                return parse_cairn_change_from_dto(dto);
            }
            parse_cairn_change_legacy(item)
        })
        .collect()
}

fn parse_cairn_validation_from_dto(
    dto: kiln_fleet_core::wire_types::CairnValidationResultDto,
) -> Option<crate::core::CairnValidationResultView> {
    let repository = crate::core::schema::clean_inline_text(&dto.repository);
    let change_id = crate::core::schema::clean_inline_text(&dto.change_id);
    if repository.is_empty() || change_id.is_empty() {
        return None;
    }
    let errors = dto
        .errors
        .into_iter()
        .map(|s| crate::core::schema::clean_inline_text(&s))
        .filter(|s| !s.is_empty())
        .collect();
    let warnings = dto
        .warnings
        .into_iter()
        .map(|s| crate::core::schema::clean_inline_text(&s))
        .filter(|s| !s.is_empty())
        .collect();
    Some(crate::core::CairnValidationResultView {
        repository,
        change_id,
        passed: dto.passed,
        stage: super::alpha::cairn_stage_str(dto.stage).to_owned(),
        errors,
        warnings,
        task_done: dto.task_done,
        task_total: dto.task_total,
    })
}

/// Parse `POST {prefix}/cairn/validate` JSON into a [`crate::core::CairnValidationResultView`],
/// preferring `CairnValidationResultDto` deserialization with graceful legacy fallback.
#[must_use]
pub fn parse_cairn_validation_json(
    value: &serde_json::Value,
) -> Option<crate::core::CairnValidationResultView> {
    if let Ok(dto) = serde_json::from_value::<kiln_fleet_core::wire_types::CairnValidationResultDto>(
        value.clone(),
    ) {
        return parse_cairn_validation_from_dto(dto);
    }
    let obj = value.as_object()?;
    let repository = obj
        .get("repository")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let change_id = obj
        .get("change_id")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())?;
    let has_passed = obj.get("passed").and_then(serde_json::Value::as_bool)?;
    let stage = obj
        .get("stage")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "proposal".to_owned());
    Some(crate::core::CairnValidationResultView {
        repository,
        change_id,
        passed: has_passed,
        stage,
        errors: crate::core::codec::amber::alpha::clean_string_list(
            obj.get("errors").and_then(serde_json::Value::as_array),
        ),
        warnings: crate::core::codec::amber::alpha::clean_string_list(
            obj.get("warnings").and_then(serde_json::Value::as_array),
        ),
        task_done: obj_u32(obj, "task_done"),
        task_total: obj_u32(obj, "task_total"),
    })
}
