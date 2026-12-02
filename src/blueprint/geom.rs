//! Pure card geometry, incident-edge inspection, path resolution, and text helpers.

/// Compute the world-space height of a node card from its input/output port counts.
#[must_use]
pub fn node_card_height(node: &rat_nodegraph::model::Node) -> f32 {
    let rows = node.input_ports.len().max(node.output_ports.len());
    let computed = crate::blueprint::NODE_HEADER_HEIGHT
        + (rows as f32) * crate::blueprint::NODE_PORT_ROW_HEIGHT
        + crate::blueprint::NODE_FOOTER_HEIGHT;
    computed.max(crate::blueprint::NODE_MIN_HEIGHT)
}

/// Compute the world-space `(x, y)` socket center for `port_id` on `node`.
#[must_use]
pub fn port_world_position(
    node: &rat_nodegraph::model::Node,
    port_id: rat_nodegraph::model::PortId,
) -> Option<(f32, f32)> {
    let base_x = node.x as f32;
    let base_y = node.y as f32
        + crate::blueprint::NODE_HEADER_HEIGHT
        + crate::blueprint::NODE_PORT_ROW_HEIGHT * 0.5;
    if let Some(idx) = node.input_ports.iter().position(|p| p.id == port_id) {
        return Some((
            base_x,
            base_y + (idx as f32) * crate::blueprint::NODE_PORT_ROW_HEIGHT,
        ));
    }
    if let Some(idx) = node.output_ports.iter().position(|p| p.id == port_id) {
        return Some((
            base_x + crate::blueprint::NODE_CARD_WIDTH,
            base_y + (idx as f32) * crate::blueprint::NODE_PORT_ROW_HEIGHT,
        ));
    }
    None
}

/// Return all edges incident on `node_id` as `(is_outgoing, EdgeId, peer_label, port_label)`.
#[must_use]
pub fn describe_incident_edges(
    graph: &rat_nodegraph::model::Graph,
    node_id: rat_nodegraph::model::NodeId,
) -> Vec<(bool, super::defs::limits::EdgeId, String, String)> {
    let mut out = Vec::with_capacity(graph.edge_count());
    for edge in graph.edges() {
        let src_owner = graph.port_owner(edge.source);
        let tgt_owner = graph.port_owner(edge.target);
        if src_owner == Some(node_id)
            && let Some(peer_id) = tgt_owner
        {
            out.push(format_incident_edge(graph, true, edge, peer_id));
        } else if tgt_owner == Some(node_id)
            && let Some(peer_id) = src_owner
        {
            out.push(format_incident_edge(graph, false, edge, peer_id));
        }
    }
    out
}

fn format_incident_edge(
    graph: &rat_nodegraph::model::Graph,
    is_outgoing: bool,
    edge: &rat_nodegraph::model::Edge,
    peer_id: rat_nodegraph::model::NodeId,
) -> (bool, super::defs::limits::EdgeId, String, String) {
    let peer_label = graph
        .node(peer_id)
        .map_or_else(|| peer_id.to_string(), |n| n.label.clone());
    let src_label = graph.port(edge.source).map_or("out", |p| p.label.as_str());
    let tgt_label = graph.port(edge.target).map_or("in", |p| p.label.as_str());
    (
        is_outgoing,
        super::defs::limits::EdgeId {
            source: edge.source,
            target: edge.target,
        },
        peer_label,
        format!("{src_label} -> {tgt_label}"),
    )
}

/// Resolve an export directory path inside `$XDG_STATE_HOME` or `$HOME/.local/state`.
#[must_use]
pub fn resolve_export_file_path(
    xdg_state_home: Option<&str>,
    home: Option<&str>,
    workflow_name: &str,
    format: super::defs::modes::ExportFormat,
) -> Option<std::path::PathBuf> {
    let base = xdg_state_home
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            home.map(str::trim)
                .filter(|v| !v.is_empty())
                .map(|h| std::path::PathBuf::from(h).join(".local").join("state"))
        })?;
    let safe_name = slugify(workflow_name);
    Some(
        base.join("kiln-cockpit")
            .join("exports")
            .join(format!("{safe_name}.{}", format.extension())),
    )
}

pub(super) fn reachable_from(
    start: rat_nodegraph::model::NodeId,
    adj: &std::collections::BTreeMap<
        rat_nodegraph::model::NodeId,
        Vec<rat_nodegraph::model::NodeId>,
    >,
) -> std::collections::BTreeSet<rat_nodegraph::model::NodeId> {
    let mut visited = std::collections::BTreeSet::new();
    let cap = adj
        .len()
        .saturating_mul(2)
        .clamp(1, super::defs::limits::MAX_TRAVERSAL_STACK);
    let mut stack = Vec::with_capacity(cap);
    if let Some(neighbors) = adj.get(&start) {
        for &neighbor in neighbors {
            if stack.len() < cap {
                stack.push(neighbor);
            }
        }
    }
    let max_steps = super::defs::limits::MAX_TRAVERSAL_STACK;
    for _ in 0..max_steps {
        let Some(curr) = stack.pop() else {
            break;
        };
        if !visited.insert(curr) {
            continue;
        }
        let Some(nexts) = adj.get(&curr) else {
            continue;
        };
        for &next in nexts {
            if !visited.contains(&next) && stack.len() < cap {
                stack.push(next);
            }
        }
    }
    visited
}

pub(super) fn slugify(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut was_prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            was_prev_dash = false;
        } else if !was_prev_dash && !out.is_empty() {
            out.push('-');
            was_prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "node".to_owned()
    } else {
        trimmed
    }
}

pub(super) fn is_valid_node_slug(trimmed: &str) -> bool {
    !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub(super) fn single_line_markdown(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn escape_nickel_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    for (idx, ch) in raw.char_indices() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' if bytes.get(idx.saturating_add(1)) == Some(&b'{') => {
                out.push_str("\\%");
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

pub(super) fn first_meaningful_line<'a>(body: &'a str, fallback: &'a str) -> &'a str {
    body.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .unwrap_or(fallback)
}

pub(super) fn truncate_label(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
