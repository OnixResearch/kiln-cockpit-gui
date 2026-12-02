//! Window, rich Herdr pane metadata, and attempt JSON decoders.

#[must_use]
pub fn parse_windows_json(machine: &str, value: &serde_json::Value) -> Vec<crate::core::PaneRow> {
    kiln_ui_core::fleet_snapshot::parse_windows_json(machine, &value.to_string())
}

fn parse_window_meta_from_dto(
    machine: &str,
    row: &serde_json::Value,
    dto: kiln_fleet_core::wire_types::WireHerdrPane,
) -> Option<crate::core::HerdrPaneMeta> {
    let pane_id = crate::core::schema::clean_inline_text(&dto.pane_id);
    if pane_id.is_empty() {
        return None;
    }
    let cleaned_ws = crate::core::schema::clean_inline_text(&dto.workspace_id);
    let workspace_id = if cleaned_ws.is_empty() {
        crate::core::codec::amber::alpha::non_empty_json_string(row.get("workspace"))
            .unwrap_or_default()
    } else {
        cleaned_ws
    };
    let cleaned_tab = crate::core::schema::clean_inline_text(&dto.tab_id);
    let tab_id = if cleaned_tab.is_empty() {
        crate::core::codec::amber::alpha::non_empty_json_string(row.get("tab")).unwrap_or_default()
    } else {
        cleaned_tab
    };
    let agent_status = crate::core::schema::clean_opt_string(dto.agent_status)
        .or_else(|| crate::core::codec::amber::alpha::non_empty_json_string(row.get("status")));
    let agent = crate::core::schema::clean_opt_string(dto.agent).or_else(|| {
        crate::core::codec::amber::alpha::non_empty_json_string(row.get("display_agent"))
    });
    let is_seen = dto.seen.unwrap_or_else(|| {
        !agent_status
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("done"))
    });
    let scroll = dto.scroll.map(|s| crate::core::HerdrScrollMetrics {
        offset_from_bottom: u64::from(s.offset_from_bottom),
        max_offset_from_bottom: u64::from(s.max_offset_from_bottom),
        viewport_rows: u64::from(s.viewport_rows),
    });
    Some(crate::core::HerdrPaneMeta {
        machine: machine.to_owned(),
        pane_id,
        workspace_id,
        tab_id,
        agent_status,
        agent,
        name: crate::core::schema::clean_opt_string(dto.name),
        pane_label: crate::core::schema::clean_opt_string(dto.pane_label),
        cwd: crate::core::schema::clean_opt_string(dto.cwd),
        foreground_cwd: crate::core::schema::clean_opt_string(dto.foreground_cwd),
        focused: dto.focused.unwrap_or(false),
        seen: is_seen,
        terminal_title: None,
        terminal_title_stripped: crate::core::schema::clean_opt_string(dto.terminal_title_stripped),
        scroll,
        revision: dto.revision,
        terminal_id: crate::core::schema::clean_opt_string(dto.terminal_id),
    })
}

fn parse_legacy_scroll_metrics(row: &serde_json::Value) -> Option<crate::core::HerdrScrollMetrics> {
    let s = row.get("scroll").and_then(serde_json::Value::as_object)?;
    Some(crate::core::HerdrScrollMetrics {
        offset_from_bottom: s
            .get("offset_from_bottom")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        max_offset_from_bottom: s
            .get("max_offset_from_bottom")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        viewport_rows: s
            .get("viewport_rows")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
    })
}

fn parse_window_meta_legacy(machine: &str, row: &serde_json::Value) -> crate::core::HerdrPaneMeta {
    let pane_id = crate::core::codec::amber::alpha::non_empty_json_string(
        row.get("pane_id")
            .or_else(|| row.get("id"))
            .or_else(|| row.get("terminal_id")),
    )
    .unwrap_or_else(|| "pane".to_owned());
    let agent_status = crate::core::codec::amber::alpha::non_empty_json_string(
        row.get("agent_status").or_else(|| row.get("status")),
    );
    let is_focused = row
        .get("focused")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let is_seen = row
        .get("seen")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or_else(|| {
            !agent_status
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("done"))
        });
    crate::core::HerdrPaneMeta {
        machine: machine.to_owned(),
        pane_id,
        workspace_id: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("workspace_id").or_else(|| row.get("workspace")),
        )
        .unwrap_or_default(),
        tab_id: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("tab_id").or_else(|| row.get("tab")),
        )
        .unwrap_or_default(),
        agent_status,
        agent: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("agent").or_else(|| row.get("display_agent")),
        ),
        name: crate::core::codec::amber::alpha::non_empty_json_string(row.get("name")),
        pane_label: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("pane_label").or_else(|| row.get("label")),
        ),
        cwd: crate::core::codec::amber::alpha::non_empty_json_string(row.get("cwd")),
        foreground_cwd: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("foreground_cwd"),
        ),
        focused: is_focused,
        seen: is_seen,
        terminal_title: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("terminal_title").or_else(|| row.get("title")),
        ),
        terminal_title_stripped: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("terminal_title_stripped"),
        ),
        scroll: parse_legacy_scroll_metrics(row),
        revision: row.get("revision").and_then(serde_json::Value::as_u64),
        terminal_id: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("terminal_id"),
        ),
    }
}

/// Parse rich additive [`crate::core::HerdrPaneMeta`] records directly from
/// `GET /v1/machines/{host}/windows` JSON, preferring typed `WireHerdrPane` deserialization
/// while falling back gracefully for legacy servers.
#[must_use]
pub fn parse_windows_meta_json(
    machine: &str,
    value: &serde_json::Value,
) -> Vec<crate::core::HerdrPaneMeta> {
    let Some(rows) = value
        .get("windows")
        .or_else(|| value.get("panes"))
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    rows.iter()
        .filter(|w| w.as_object().is_some())
        .map(|row| {
            if let Ok(dto) =
                serde_json::from_value::<kiln_fleet_core::wire_types::WireHerdrPane>(row.clone())
                && let Some(meta) = parse_window_meta_from_dto(machine, row, dto)
            {
                return meta;
            }
            parse_window_meta_legacy(machine, row)
        })
        .collect()
}

fn parse_attempt_row(a: &serde_json::Value) -> crate::core::AttemptRow {
    crate::core::AttemptRow {
        attempt_id: a
            .get("attempt")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        repository: a
            .get("repository")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("repo")
            .to_owned(),
        phase: a
            .get("phase")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown")
            .to_owned(),
        state: a
            .get("state")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        machine: a
            .pointer("/session/machine")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown")
            .to_owned(),
        agent_name: a
            .pointer("/session/agent_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("agent")
            .to_owned(),
        kind: a
            .pointer("/session/kind")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("agent")
            .to_owned(),
        fence: a
            .get("fence")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        pane_id: crate::core::codec::amber::alpha::non_empty_json_string(
            a.pointer("/session/workspace/pane")
                .or_else(|| a.pointer("/session/pane_id"))
                .or_else(|| a.pointer("/session/pane"))
                .or_else(|| a.get("pane_id"))
                .or_else(|| a.get("pane")),
        ),
        workspace_id: crate::core::codec::amber::alpha::non_empty_json_string(
            a.pointer("/session/workspace/herdr_workspace")
                .or_else(|| a.pointer("/session/workspace_id"))
                .or_else(|| a.get("workspace_id")),
        ),
    }
}

#[must_use]
pub fn parse_attempts_json(value: &serde_json::Value) -> Vec<crate::core::AttemptRow> {
    let Some(rows) = value.get("attempts").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    rows.iter().map(parse_attempt_row).collect()
}
