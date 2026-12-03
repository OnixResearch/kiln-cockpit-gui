//! Compute column (enrolled hosts + Slurm partitions) and output column (Merge Train + Trunk).

const COL_ROUTER_X: f32 = 310.0;
const SIDE_BLOCK_W: f32 = 220.0;
const COL_COMPUTE_X: f32 = 600.0;
const MACHINE_BLOCK_W: f32 = 300.0;
const MACHINE_BLOCK_H: f32 = 104.0;
const MACHINE_ROW_STRIDE: f32 = 124.0;
const SLURM_BLOCK_H: f32 = 76.0;
const SLURM_ROW_STRIDE: f32 = 92.0;

pub(super) fn push_compute_column(
    snapshot: &crate::core::CockpitSnapshot,
    telemetry: &crate::core::upgrade::TelemetryHistory,
    now_ms: u64,
    scene: &mut super::FloorScene,
) -> (f32, f32) {
    let (max_right, hosts_bottom) = push_machine_blocks(snapshot, telemetry, now_ms, scene);
    let total_bottom = push_slurm_blocks(snapshot, hosts_bottom + 28.0, scene);
    (max_right, total_bottom.max(hosts_bottom))
}

fn push_machine_blocks(
    snapshot: &crate::core::CockpitSnapshot,
    telemetry: &crate::core::upgrade::TelemetryHistory,
    now_ms: u64,
    scene: &mut super::FloorScene,
) -> (f32, f32) {
    let is_dispatch_paused = snapshot.dispatch_state.eq_ignore_ascii_case("paused");
    let is_two_cols = snapshot.machines.len() > 4;
    let col_stride = MACHINE_BLOCK_W + 28.0;
    let mut max_right = COL_COMPUTE_X + MACHINE_BLOCK_W;
    let mut cursor_y = 40.0_f32;

    for (idx, machine) in snapshot.machines.iter().enumerate() {
        let col = if is_two_cols { idx % 2 } else { 0 };
        let row = if is_two_cols { idx / 2 } else { idx };
        let col_f = u16::try_from(col).map_or(0.0, f32::from);
        let row_f = u16::try_from(row).map_or(0.0, f32::from);
        let x = COL_COMPUTE_X + col_f * col_stride;
        let y = 40.0 + row_f * MACHINE_ROW_STRIDE;
        max_right = max_right.max(x + MACHINE_BLOCK_W);
        cursor_y = cursor_y.max(y + MACHINE_BLOCK_H);

        let pane_count = snapshot
            .panes
            .iter()
            .filter(|p| p.machine.eq_ignore_ascii_case(&machine.name))
            .fold(0u64, |acc, _| acc.saturating_add(1));

        let (badge, tone, is_pulse) = classify_machine_node(machine, telemetry, now_ms);
        let id = super::EntityId::Machine(machine.name.clone());
        scene.entities.push(super::EntityBlock {
            id: id.clone(),
            x,
            y,
            w: MACHINE_BLOCK_W,
            h: MACHINE_BLOCK_H,
            code: format!("M-{:02}", idx + 1),
            title: machine.name.clone(),
            subtitle: format!(
                "{} · {pane_count} PANES",
                crate::core::upgrade::format_slots_label(machine)
            ),
            badge,
            tone,
            slots_free: machine.free_slots,
            slots_cap: machine.cap_slots,
            cpu_pct: machine.cpu_pct.map(pct_to_f32),
            mem_pct: machine.mem_pct.map(pct_to_f32),
            rev_short: extract_short_rev(machine.drift_detail.as_deref()),
            pane_count,
            pulse_alert: is_pulse,
        });

        let flow = machine_flow_rate(is_dispatch_paused, machine, pane_count);
        scene.conduits.push(super::board::manhattan_edge(super::board::ConduitSpec {
            id: format!("claims-m-{idx}"),
            from: super::EntityId::ClaimBus,
            to: id,
            start: (COL_ROUTER_X + SIDE_BLOCK_W, 172.0),
            end: (x, y + MACHINE_BLOCK_H * 0.5),
            flow_rate: flow,
            tone,
        }));
    }
    (max_right, cursor_y)
}

fn push_slurm_blocks(
    snapshot: &crate::core::CockpitSnapshot,
    start_y: f32,
    scene: &mut super::FloorScene,
) -> f32 {
    let is_dispatch_paused = snapshot.dispatch_state.eq_ignore_ascii_case("paused");
    let mut cursor_y = start_y;
    let Some(slurm) = &snapshot.slurm_status else {
        return cursor_y;
    };
    for (idx, part) in slurm.partitions.iter().take(4).enumerate() {
        let row_f = u16::try_from(idx).map_or(0.0, f32::from);
        let y = start_y + row_f * SLURM_ROW_STRIDE;
        cursor_y = cursor_y.max(y + SLURM_BLOCK_H);
        let jobs_in_part = slurm
            .jobs
            .iter()
            .filter(|j| j.partition.eq_ignore_ascii_case(&part.name))
            .fold(0u64, |acc, _| acc.saturating_add(1));
        let is_up = part.state.eq_ignore_ascii_case("up");
        let id = super::EntityId::SlurmPartition(part.name.clone());
        scene.entities.push(super::EntityBlock {
            id: id.clone(),
            x: COL_COMPUTE_X,
            y,
            w: MACHINE_BLOCK_W,
            h: SLURM_BLOCK_H,
            code: "SLURM".to_owned(),
            title: format!("PARTITION {}", part.name),
            subtitle: format!(
                "NODES {}/{} · CPUS {}/{} · {} JOBS",
                part.nodes_idle, part.nodes_total, part.cpus_idle, part.cpus_total, jobs_in_part
            ),
            badge: part.state.to_uppercase(),
            tone: slurm_partition_tone(is_up, jobs_in_part),
            slots_free: u64::from(part.nodes_idle),
            slots_cap: u64::from(part.nodes_total),
            cpu_pct: None,
            mem_pct: None,
            rev_short: None,
            pane_count: jobs_in_part,
            pulse_alert: !is_up,
        });
        scene.conduits.push(super::board::manhattan_edge(super::board::ConduitSpec {
            id: format!("claims-slurm-{idx}"),
            from: super::EntityId::ClaimBus,
            to: id,
            start: (COL_ROUTER_X + SIDE_BLOCK_W, 192.0),
            end: (COL_COMPUTE_X, y + SLURM_BLOCK_H * 0.5),
            flow_rate: if jobs_in_part > 0 && !is_dispatch_paused { 0.7 } else { 0.12 },
            tone: if is_up { super::EntityTone::Active } else { super::EntityTone::Danger },
        }));
    }
    cursor_y
}

pub(super) fn push_output_column(
    snapshot: &crate::core::CockpitSnapshot,
    output_x: f32,
    scene: &mut super::FloorScene,
) {
    let mt_badge = crate::core::format_merge_queue_sidebar_badge(snapshot.merge_train.as_ref());
    let in_flight = snapshot
        .merge_train
        .as_ref()
        .map_or(0, crate::core::merge_train_in_flight_count);
    let is_mt_paused = snapshot.merge_train.as_ref().is_some_and(|m| m.paused);
    let mt_tone = if is_mt_paused {
        super::EntityTone::Paused
    } else if in_flight > 0 {
        super::EntityTone::Active
    } else {
        super::EntityTone::Nominal
    };

    scene.entities.push(super::board::plain_block(super::board::BlockHeader {
        id: super::EntityId::MergeTrain,
        x: output_x,
        y: 120.0,
        h: 96.0,
        code: "MQ-01",
        title: "MERGE TRAIN",
        subtitle: format!("IN-FLIGHT {in_flight} · {mt_badge}"),
        badge: if is_mt_paused { "PAUSED".to_owned() } else { mt_badge },
        tone: mt_tone,
        pulse_alert: is_mt_paused,
    }));

    scene.entities.push(super::board::plain_block(super::board::BlockHeader {
        id: super::EntityId::MainTrunk,
        x: output_x,
        y: 264.0,
        h: 84.0,
        code: "TRUNK",
        title: "MAIN TRUNK",
        subtitle: format!("HEAD RV {} · {} PROJECTS", snapshot.head_rv, snapshot.projects.len()),
        badge: "GREEN".to_owned(),
        tone: super::EntityTone::Nominal,
        pulse_alert: false,
    }));

    wire_output_conduits(output_x, in_flight, is_mt_paused, scene);
}

fn wire_output_conduits(
    output_x: f32,
    in_flight: usize,
    is_mt_paused: bool,
    scene: &mut super::FloorScene,
) {
    let machine_ports: Vec<(usize, super::EntityId, f32, f32)> = scene
        .entities
        .iter()
        .enumerate()
        .filter_map(|(idx, e)| match &e.id {
            super::EntityId::Machine(_) => Some((idx, e.id.clone(), e.x + e.w, e.y + e.h * 0.5)),
            _ => None,
        })
        .collect();
    for (idx, id, sx, sy) in machine_ports {
        scene.conduits.push(super::board::manhattan_edge(super::board::ConduitSpec {
            id: format!("m-mq-{idx}"),
            from: id,
            to: super::EntityId::MergeTrain,
            start: (sx, sy),
            end: (output_x, 168.0),
            flow_rate: if in_flight > 0 { 0.55 } else { 0.15 },
            tone: if is_mt_paused { super::EntityTone::Paused } else { super::EntityTone::Nominal },
        }));
    }
    scene.conduits.push(super::board::manhattan_edge(super::board::ConduitSpec {
        id: "mq-trunk".to_owned(),
        from: super::EntityId::MergeTrain,
        to: super::EntityId::MainTrunk,
        start: (output_x + SIDE_BLOCK_W * 0.5, 216.0),
        end: (output_x + SIDE_BLOCK_W * 0.5, 264.0),
        flow_rate: if in_flight > 0 && !is_mt_paused { 0.75 } else { 0.1 },
        tone: super::EntityTone::Active,
    }));
}

fn machine_flow_rate(is_paused: bool, machine: &crate::core::MachineRow, panes: u64) -> f32 {
    if is_paused || machine.pause_reason.is_some() || machine.draining {
        0.0
    } else if machine.overloaded {
        0.95
    } else if panes > 0 || machine.cpu_pct.unwrap_or(0) > 15 {
        0.65
    } else {
        0.25
    }
}

fn slurm_partition_tone(is_up: bool, jobs: u64) -> super::EntityTone {
    if !is_up {
        super::EntityTone::Danger
    } else if jobs > 0 {
        super::EntityTone::Active
    } else {
        super::EntityTone::Nominal
    }
}

fn pct_to_f32(raw: u64) -> f32 {
    u16::try_from(raw.min(100)).map_or(100.0, f32::from)
}

fn classify_machine_node(
    machine: &crate::core::MachineRow,
    telemetry: &crate::core::upgrade::TelemetryHistory,
    now_ms: u64,
) -> (String, super::EntityTone, bool) {
    if machine.pause_reason.is_some() {
        return ("PAUSED".to_owned(), super::EntityTone::Paused, true);
    }
    if machine.draining {
        return ("DRAINING".to_owned(), super::EntityTone::Warning, true);
    }
    if machine.overloaded {
        return ("OVERLOADED".to_owned(), super::EntityTone::Danger, true);
    }
    if !machine.health.eq_ignore_ascii_case("available") {
        return ("OFFLINE".to_owned(), super::EntityTone::Danger, true);
    }
    if machine
        .drift_state
        .as_deref()
        .is_some_and(|d| d.eq_ignore_ascii_case("drifted"))
    {
        let label = match telemetry.drift_age_label(&machine.name, now_ms) {
            Some(age) => format!("DRIFT {age}"),
            None => "DRIFTED".to_owned(),
        };
        return (label, super::EntityTone::Warning, false);
    }
    ("IN SYNC".to_owned(), super::EntityTone::Nominal, false)
}

fn extract_short_rev(detail: Option<&str>) -> Option<String> {
    let token = detail?.trim().strip_prefix("rev ")?.split_whitespace().next()?;
    if token.is_empty() {
        None
    } else {
        Some(crate::core::abbreviate_id(token, 17))
    }
}
