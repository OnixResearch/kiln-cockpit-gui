//! Bulk windows response parser and pane SSE stream subpath builder.

const MAX_BULK_WINDOWS: usize = 8_192;

fn build_pane_row_from_meta(
    meta: &crate::core::HerdrPaneMeta,
    scroll: Option<(u32, u32, u16)>,
) -> crate::core::PaneRow {
    let title = meta
        .terminal_title_stripped
        .clone()
        .or_else(|| meta.name.clone())
        .or_else(|| meta.pane_label.clone())
        .unwrap_or_default();
    let command = meta
        .agent
        .clone()
        .or_else(|| meta.cwd.clone())
        .unwrap_or_default();
    crate::core::PaneRow {
        machine: meta.machine.clone(),
        pane_id: meta.pane_id.clone(),
        title,
        command,
        workspace_id: (!meta.workspace_id.is_empty()).then(|| meta.workspace_id.clone()),
        tab_id: (!meta.tab_id.is_empty()).then(|| meta.tab_id.clone()),
        agent_status: meta.agent_status.clone(),
        agent: meta.agent.clone(),
        pane_label: meta.pane_label.clone(),
        cwd: meta.cwd.clone(),
        focused: meta.focused,
        seen: Some(meta.seen),
        terminal_title_stripped: meta.terminal_title_stripped.clone(),
        scroll_offset_from_bottom: scroll.map(|(off, _, _)| off),
        scroll_max_offset: scroll.map(|(_, max_off, _)| max_off),
        viewport_rows: scroll.map(|(_, _, rows)| rows),
    }
}

fn normalize_bulk_window(
    machine: &str,
    w: kiln_fleet_core::wire_types::WireHerdrPane,
) -> Option<(crate::core::PaneRow, crate::core::HerdrPaneMeta)> {
    let pane_id = crate::core::schema::clean_inline_text(&w.pane_id);
    if pane_id.is_empty() {
        return None;
    }
    let agent_status = crate::core::schema::clean_opt_string(w.agent_status);
    let is_focused = w.focused.unwrap_or(false);
    let is_seen = w.seen.unwrap_or_else(|| {
        !agent_status
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("done"))
    });
    let scroll = w.scroll.map(|s| crate::core::HerdrScrollMetrics {
        offset_from_bottom: u64::from(s.offset_from_bottom),
        max_offset_from_bottom: u64::from(s.max_offset_from_bottom),
        viewport_rows: u64::from(s.viewport_rows),
    });
    let meta = crate::core::HerdrPaneMeta {
        machine: machine.to_owned(),
        pane_id,
        workspace_id: crate::core::schema::clean_inline_text(&w.workspace_id),
        tab_id: crate::core::schema::clean_inline_text(&w.tab_id),
        agent_status,
        agent: crate::core::schema::clean_opt_string(w.agent),
        name: crate::core::schema::clean_opt_string(w.name),
        pane_label: crate::core::schema::clean_opt_string(w.pane_label),
        cwd: crate::core::schema::clean_opt_string(w.cwd),
        foreground_cwd: crate::core::schema::clean_opt_string(w.foreground_cwd),
        focused: is_focused,
        seen: is_seen,
        terminal_title: None,
        terminal_title_stripped: crate::core::schema::clean_opt_string(w.terminal_title_stripped),
        scroll,
        revision: w.revision,
        terminal_id: crate::core::schema::clean_opt_string(w.terminal_id),
        status_kind: crate::core::schema::clean_opt_string(w.status_kind),
        status_msg: crate::core::schema::clean_opt_string(w.status_msg),
        status_progress: w.status_progress.map(|p| p.min(100)),
        status_ms: w.status_ms,
        turn: w.turn,
        unseen_turns: w.unseen_turns,
        foreground_cmd: crate::core::schema::clean_opt_string(w.foreground_cmd),
        parent_pane_id: crate::core::schema::clean_opt_string(w.parent_pane_id),
        osc7501_reported: w.osc7501_reported,
        backend: crate::core::schema::clean_opt_string(w.backend),
        listening_ports: w.listening_ports.unwrap_or_default(),
        resume_program: crate::core::schema::clean_opt_string(w.resume_program),
        status_records_count: w.status_records_count,
    };
    let row = build_pane_row_from_meta(
        &meta,
        w.scroll.map(|s| {
            (
                s.offset_from_bottom,
                s.max_offset_from_bottom,
                s.viewport_rows,
            )
        }),
    );
    Some((row, meta))
}

/// Parse `GET /v1/windows` bulk response (`BulkWindowsResponse`) into normalized
/// [`crate::core::PaneRow`] and [`crate::core::HerdrPaneMeta`] records across all fleet hosts.
#[must_use]
pub fn parse_bulk_windows_json(
    value: &serde_json::Value,
) -> Option<(
    Vec<crate::core::PaneRow>,
    std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
)> {
    value.get("hosts").and_then(serde_json::Value::as_array)?;
    let bulk =
        serde_json::from_value::<kiln_fleet_core::wire_types::BulkWindowsResponse>(value.clone())
            .ok()?;
    let pairs: Vec<(crate::core::PaneRow, crate::core::HerdrPaneMeta)> = bulk
        .hosts
        .into_iter()
        .filter_map(|host| {
            let machine = crate::core::schema::clean_inline_text(&host.machine);
            (!machine.is_empty()).then_some((machine, host.windows))
        })
        .flat_map(|(machine, windows)| {
            windows
                .into_iter()
                .filter_map(move |w| normalize_bulk_window(&machine, w))
        })
        .take(MAX_BULK_WINDOWS)
        .collect();
    let mut panes = Vec::with_capacity(pairs.len());
    let pane_meta: std::collections::BTreeMap<String, crate::core::HerdrPaneMeta> = pairs
        .into_iter()
        .map(|(row, meta)| {
            panes.push(row);
            let key = crate::core::pane_meta_key(&meta.machine, &meta.pane_id);
            (key, meta)
        })
        .collect();
    Some((panes, pane_meta))
}

/// Build validated relative subpath for `GET {prefix}/machines/{machine}/windows/{pane}/stream`.
pub fn build_pane_stream_subpath(
    machine: &str,
    pane_id: &str,
    history: u16,
    observe: bool,
) -> Result<String, String> {
    let m = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    let p = kiln_fleet_core::wire_types::PaneHandle::parse(pane_id.trim())?;
    let clamped_history = history.min(super::alpha::MAX_STREAM_HISTORY_LINES);
    Ok(format!(
        "/machines/{m}/windows/{p}/stream?history={clamped_history}&observe={observe}"
    ))
}
