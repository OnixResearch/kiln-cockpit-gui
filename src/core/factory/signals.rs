//! Factorio-style top-right tactical alert tiles and deterministic bus pulse packets.

const MAX_ALERT_TILES: usize = 6;
const MAX_PACKETS_PER_CONDUIT: usize = 5;

/// Visual urgency level for top-right factory alert tiles.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum AlertSeverity {
    Critical,
    Danger,
    Warning,
}

/// Clickable Factorio-style alert badge snapping the viewport camera to an entity.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertTile {
    pub id: String,
    pub severity: AlertSeverity,
    pub badge: String,
    pub detail: String,
    pub target: super::EntityId,
}

/// Animated throughput pulse sampled along a Manhattan conduit edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConduitPacket {
    pub x: f32,
    pub y: f32,
    pub tone: super::EntityTone,
}

/// Derive prioritized, bounded top-right alert tiles from live fleet state.
#[must_use]
pub fn build_alert_tiles(
    snapshot: &crate::core::CockpitSnapshot,
    telemetry: &crate::core::upgrade::TelemetryHistory,
    now_ms: u64,
) -> Vec<AlertTile> {
    let mut alerts = Vec::with_capacity(MAX_ALERT_TILES + 2);
    if let Some(tile) = build_inbox_alert(snapshot) {
        alerts.push(tile);
    }
    for machine in &snapshot.machines {
        if let Some(tile) = build_machine_alert(machine, telemetry, now_ms) {
            alerts.push(tile);
        }
    }
    if snapshot.dispatch_state.eq_ignore_ascii_case("paused") {
        alerts.push(AlertTile {
            id: "dispatch-paused".to_owned(),
            severity: AlertSeverity::Critical,
            badge: "DISPATCH PAUSED".to_owned(),
            detail: "GLOBAL FLEET HALTED".to_owned(),
            target: super::EntityId::ClaimBus,
        });
    }
    alerts.sort_by_key(|a| a.severity);
    alerts.truncate(MAX_ALERT_TILES);
    alerts
}

fn build_inbox_alert(snapshot: &crate::core::CockpitSnapshot) -> Option<AlertTile> {
    let inbox_items = crate::core::upgrade::build_inbox_items(snapshot);
    let critical = inbox_items
        .iter()
        .filter(|i| matches!(i.urgency, crate::core::upgrade::InboxUrgency::Critical))
        .count();
    if critical > 0 {
        return Some(AlertTile {
            id: "inbox-critical".to_owned(),
            severity: AlertSeverity::Critical,
            badge: format!("! {critical} DECISIONS"),
            detail: "OPERATOR ANSWER REQUIRED".to_owned(),
            target: super::EntityId::OperatorInbox,
        });
    }
    if inbox_items.is_empty() {
        return None;
    }
    Some(AlertTile {
        id: "inbox-warn".to_owned(),
        severity: AlertSeverity::Warning,
        badge: format!("! {} INBOX", inbox_items.len()),
        detail: "BLOCKED / PENDING ITEMS".to_owned(),
        target: super::EntityId::OperatorInbox,
    })
}

fn build_machine_alert(
    machine: &crate::core::MachineRow,
    telemetry: &crate::core::upgrade::TelemetryHistory,
    now_ms: u64,
) -> Option<AlertTile> {
    let target = super::EntityId::Machine(machine.name.clone());
    if !machine.health.eq_ignore_ascii_case("available") {
        return Some(AlertTile {
            id: format!("offline-{}", machine.name),
            severity: AlertSeverity::Critical,
            badge: format!("OFFLINE {}", machine.name),
            detail: "HOST UNAVAILABLE".to_owned(),
            target,
        });
    }
    if machine.overloaded {
        let cpu = machine.cpu_pct.unwrap_or(100);
        return Some(AlertTile {
            id: format!("overload-{}", machine.name),
            severity: AlertSeverity::Danger,
            badge: format!("HOT {} {cpu}%", machine.name),
            detail: "RESOURCE PRESSURE".to_owned(),
            target,
        });
    }
    if machine.pause_reason.is_some() || machine.draining {
        let detail = if machine.draining { "DRAINING" } else { "PAUSED" };
        return Some(AlertTile {
            id: format!("paused-{}", machine.name),
            severity: AlertSeverity::Warning,
            badge: format!("HALT {}", machine.name),
            detail: detail.to_owned(),
            target,
        });
    }
    let is_drifted = machine
        .drift_state
        .as_deref()
        .is_some_and(|d| d.eq_ignore_ascii_case("drifted"));
    if !is_drifted {
        return None;
    }
    let age = telemetry
        .drift_age_label(&machine.name, now_ms)
        .unwrap_or_else(|| "now".to_owned());
    Some(AlertTile {
        id: format!("drift-{}", machine.name),
        severity: AlertSeverity::Warning,
        badge: format!("DRIFT {} {age}", machine.name),
        detail: "REVISION DRIFT".to_owned(),
        target,
    })
}

/// Sample moving square throughput pulses along `edge.waypoints` for animation time `phase_secs`.
#[must_use]
pub fn sample_conduit_packets(edge: &super::ConduitEdge, phase_secs: f32) -> Vec<ConduitPacket> {
    if edge.flow_rate <= 0.01 || edge.waypoints.len() < 2 {
        return Vec::new();
    }
    let total_len = polyline_length(&edge.waypoints);
    if total_len < 8.0 {
        return Vec::new();
    }
    let count = packet_count(edge.flow_rate);
    let speed = 0.18 + edge.flow_rate * 0.42;
    let base_phase = (phase_secs * speed).rem_euclid(1.0);
    let count_f = u16::try_from(count).map_or(1.0, f32::from);

    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let idx_f = u16::try_from(idx).map_or(0.0, f32::from);
        let t = (base_phase + idx_f / count_f).rem_euclid(1.0);
        if let Some((x, y)) = point_along_polyline(&edge.waypoints, t * total_len) {
            out.push(ConduitPacket {
                x,
                y,
                tone: edge.tone,
            });
        }
    }
    out
}

fn packet_count(flow_rate: f32) -> usize {
    if flow_rate >= 0.85 {
        return MAX_PACKETS_PER_CONDUIT;
    }
    if flow_rate >= 0.65 {
        return 4;
    }
    if flow_rate >= 0.40 {
        return 3;
    }
    if flow_rate >= 0.20 {
        return 2;
    }
    1
}

fn polyline_length(points: &[(f32, f32)]) -> f32 {
    points
        .windows(2)
        .filter_map(|seg| Some((seg.first()?, seg.get(1)?)))
        .map(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1))
        .sum()
}

fn point_along_polyline(points: &[(f32, f32)], target_dist: f32) -> Option<(f32, f32)> {
    let mut covered = 0.0_f32;
    for seg in points.windows(2) {
        let (a, b) = (seg.first()?, seg.get(1)?);
        let seg_len = (b.0 - a.0).hypot(b.1 - a.1);
        if seg_len <= 0.001 {
            continue;
        }
        if covered + seg_len >= target_dist {
            let local_t = ((target_dist - covered) / seg_len).clamp(0.0, 1.0);
            return Some((a.0 + (b.0 - a.0) * local_t, a.1 + (b.1 - a.1) * local_t));
        }
        covered += seg_len;
    }
    points.last().copied()
}
