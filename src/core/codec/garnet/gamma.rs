//! Cairn change-detail JSON decoder (typed DTO and legacy fallback).

fn resolve_artifact_blake3(raw: Option<&serde_json::Value>, body: &str) -> Option<String> {
    crate::core::codec::amber::alpha::non_empty_json_string(raw)
        .or_else(|| (!body.is_empty()).then(|| crate::core::compute_artifact_blake3(body)))
}

fn parse_cairn_detail_from_dto(
    value: &serde_json::Value,
    dto: kiln_fleet_core::wire_types::CairnChangeDetailDto,
) -> Option<crate::core::CairnChangeDetailView> {
    let repository = crate::core::schema::clean_inline_text(&dto.repository);
    let change_id = crate::core::schema::clean_inline_text(&dto.change_id);
    if repository.is_empty() || change_id.is_empty() {
        return None;
    }
    let stage = super::alpha::cairn_stage_str(dto.stage).to_owned();
    let is_archived =
        dto.archived || dto.stage == kiln_fleet_core::wire_types::CairnStage::Archived;
    let task_items = dto
        .task_items
        .into_iter()
        .filter_map(|item| {
            let text = crate::core::schema::clean_inline_text(&item.text);
            if text.is_empty() {
                return None;
            }
            Some(crate::core::CairnTaskItemView {
                index: item.index,
                done: item.done,
                text,
            })
        })
        .collect();
    let depends_on = dto
        .depends_on
        .into_iter()
        .map(|s| crate::core::schema::clean_inline_text(&s))
        .filter(|s| !s.is_empty())
        .collect();
    let specs = dto
        .specs
        .into_iter()
        .map(|s| crate::core::schema::clean_inline_text(&s))
        .filter(|s| !s.is_empty())
        .collect();
    let proposal_blake3 = resolve_artifact_blake3(value.get("proposal_blake3"), &dto.proposal);
    let design_blake3 = resolve_artifact_blake3(value.get("design_blake3"), &dto.design);
    let tasks_blake3 = resolve_artifact_blake3(value.get("tasks_blake3"), &dto.tasks);
    Some(crate::core::CairnChangeDetailView {
        repository,
        change_id,
        stage,
        archived: is_archived,
        proposal: dto.proposal,
        design: dto.design,
        tasks: dto.tasks,
        proposal_blake3,
        design_blake3,
        tasks_blake3,
        task_items,
        depends_on,
        specs,
    })
}

fn parse_legacy_cairn_task_items(
    raw: Option<&serde_json::Value>,
) -> Vec<crate::core::CairnTaskItemView> {
    raw.and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .enumerate()
                .filter_map(|(fallback_idx, item)| {
                    let row = item.as_object()?;
                    let text = row
                        .get("text")
                        .and_then(serde_json::Value::as_str)
                        .map(crate::core::schema::clean_inline_text)
                        .filter(|s| !s.is_empty())?;
                    let is_done = row
                        .get("done")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    let index = row
                        .get("index")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|v| usize::try_from(v).ok())
                        .unwrap_or(fallback_idx);
                    Some(crate::core::CairnTaskItemView {
                        index,
                        done: is_done,
                        text,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn obj_str_or_empty(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> String {
    obj.get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn parse_cairn_detail_legacy(
    value: &serde_json::Value,
) -> Option<crate::core::CairnChangeDetailView> {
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
    let is_raw_archived = obj
        .get("archived")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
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
    let proposal = obj_str_or_empty(obj, "proposal");
    let design = obj_str_or_empty(obj, "design");
    let tasks = obj_str_or_empty(obj, "tasks");
    let proposal_blake3 = resolve_artifact_blake3(obj.get("proposal_blake3"), &proposal);
    let design_blake3 = resolve_artifact_blake3(obj.get("design_blake3"), &design);
    let tasks_blake3 = resolve_artifact_blake3(obj.get("tasks_blake3"), &tasks);
    let is_archived = is_raw_archived || stage == "archived";
    Some(crate::core::CairnChangeDetailView {
        repository,
        change_id,
        stage,
        archived: is_archived,
        proposal,
        design,
        tasks,
        proposal_blake3,
        design_blake3,
        tasks_blake3,
        task_items: parse_legacy_cairn_task_items(obj.get("task_items")),
        depends_on: crate::core::codec::amber::alpha::clean_string_list(
            obj.get("depends_on").and_then(serde_json::Value::as_array),
        ),
        specs: crate::core::codec::amber::alpha::clean_string_list(
            obj.get("specs").and_then(serde_json::Value::as_array),
        ),
    })
}

/// Parse `GET {prefix}/cairn/detail` JSON into a [`crate::core::CairnChangeDetailView`],
/// preferring `CairnChangeDetailDto` deserialization with graceful legacy fallback.
#[must_use]
pub fn parse_cairn_detail_json(
    value: &serde_json::Value,
) -> Option<crate::core::CairnChangeDetailView> {
    if let Ok(dto) =
        serde_json::from_value::<kiln_fleet_core::wire_types::CairnChangeDetailDto>(value.clone())
    {
        return parse_cairn_detail_from_dto(value, dto);
    }
    parse_cairn_detail_legacy(value)
}
