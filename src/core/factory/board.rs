//! Deterministic 4-column schematic factory floor layout derived from live telemetry.

/// Semantic entity identity on the spatial factory floor.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum EntityId {
    CairnForge,
    WorkBuffer,
    ClaimBus,
    OperatorInbox,
    Machine(String),
    SlurmPartition(String),
    MergeTrain,
    MainTrunk,
}

/// Visual status tone matching our NASA-1975 Swiss-technical palette.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityTone {
    Nominal,
    Active,
    Warning,
    Danger,
    Paused,
}

/// Schematic block positioned in world coordinates on a 20px drafting grid.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityBlock {
    pub id: EntityId,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub code: String,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub tone: EntityTone,
    pub slots_free: u64,
    pub slots_cap: u64,
    pub cpu_pct: Option<f32>,
    pub mem_pct: Option<f32>,
    pub rev_short: Option<String>,
    pub pane_count: u64,
    pub pulse_alert: bool,
}

/// Orthogonal Manhattan routing conduit connecting two schematic blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct ConduitEdge {
    pub id: String,
    pub from: EntityId,
    pub to: EntityId,
    pub waypoints: Vec<(f32, f32)>,
    pub flow_rate: f32,
    pub tone: EntityTone,
}

/// Complete spatial floor projection for one snapshot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FloorScene {
    pub entities: Vec<EntityBlock>,
    pub conduits: Vec<ConduitEdge>,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

pub(super) struct BlockHeader {
    pub(super) id: EntityId,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) h: f32,
    pub(super) code: &'static str,
    pub(super) title: &'static str,
    pub(super) subtitle: String,
    pub(super) badge: String,
    pub(super) tone: EntityTone,
    pub(super) pulse_alert: bool,
}

pub(super) fn plain_block(h: BlockHeader) -> EntityBlock {
    EntityBlock {
        id: h.id, x: h.x, y: h.y, w: SIDE_BLOCK_W, h: h.h,
        code: h.code.to_owned(), title: h.title.to_owned(),
        subtitle: h.subtitle, badge: h.badge, tone: h.tone,
        slots_free: 0, slots_cap: 0, cpu_pct: None, mem_pct: None,
        rev_short: None, pane_count: 0, pulse_alert: h.pulse_alert,
    }
}

pub(super) struct ConduitSpec {
    pub(super) id: String,
    pub(super) from: EntityId,
    pub(super) to: EntityId,
    pub(super) start: (f32, f32),
    pub(super) end: (f32, f32),
    pub(super) flow_rate: f32,
    pub(super) tone: EntityTone,
}

const COL_INTAKE_X: f32 = 40.0;
const COL_ROUTER_X: f32 = 310.0;
const COL_OUTPUT_X: f32 = 980.0;
const SIDE_BLOCK_W: f32 = 220.0;

/// Project live fleet snapshot and drift history onto the 4-column schematic floor.
#[must_use]
pub fn build_scene(
    snapshot: &crate::core::CockpitSnapshot,
    telemetry: &crate::core::upgrade::TelemetryHistory,
    now_ms: u64,
) -> FloorScene {
    let mut scene = FloorScene {
        entities: Vec::with_capacity(snapshot.machines.len() + 8),
        conduits: Vec::with_capacity(snapshot.machines.len() * 2 + 8),
        min_x: 0.0,
        min_y: 0.0,
        max_x: COL_OUTPUT_X + SIDE_BLOCK_W + 40.0,
        max_y: 420.0,
    };

    push_intake_column(snapshot, &mut scene);
    push_router_column(snapshot, &mut scene);
    let (compute_right, compute_bottom) =
        super::nodes::push_compute_column(snapshot, telemetry, now_ms, &mut scene);
    let output_x = (compute_right + 80.0).max(COL_OUTPUT_X);
    super::nodes::push_output_column(snapshot, output_x, &mut scene);

    let (min_x, min_y, max_x, max_y) = compute_scene_bounds(&scene.entities, compute_bottom);
    scene.min_x = min_x;
    scene.min_y = min_y;
    scene.max_x = max_x;
    scene.max_y = max_y;
    scene
}

fn push_intake_column(snapshot: &crate::core::CockpitSnapshot, scene: &mut FloorScene) {
    let cairn_counts = crate::core::summarize_cairn_stages(&snapshot.cairn_changes);
    let blocked_work = snapshot.work.iter().filter(|w| w.blocked).count();

    scene.entities.push(plain_block(BlockHeader {
        id: EntityId::CairnForge,
        x: COL_INTAKE_X,
        y: 60.0,
        h: 88.0,
        code: "IN-01",
        title: "CAIRN FORGE",
        subtitle: format!("{} ACTIVE · {} REPOS", cairn_counts.total_active, snapshot.projects.len()),
        badge: format!("{}", cairn_counts.total_active),
        tone: if cairn_counts.total_active > 0 { EntityTone::Active } else { EntityTone::Nominal },
        pulse_alert: false,
    }));

    let work_tone = if blocked_work > 0 {
        EntityTone::Warning
    } else if !snapshot.work.is_empty() {
        EntityTone::Active
    } else {
        EntityTone::Nominal
    };
    scene.entities.push(plain_block(BlockHeader {
        id: EntityId::WorkBuffer,
        x: COL_INTAKE_X,
        y: 188.0,
        h: 96.0,
        code: "IN-02",
        title: "WORK BUFFER",
        subtitle: if blocked_work > 0 {
            format!("{} QUEUED · {blocked_work} BLOCKED", snapshot.work.len())
        } else {
            format!("{} QUEUED · CLEAR", snapshot.work.len())
        },
        badge: format!("{}", snapshot.work.len()),
        tone: work_tone,
        pulse_alert: blocked_work > 0,
    }));

    scene.conduits.push(manhattan_edge(ConduitSpec {
        id: "cairn-work".to_owned(),
        from: EntityId::CairnForge,
        to: EntityId::WorkBuffer,
        start: (COL_INTAKE_X + SIDE_BLOCK_W * 0.5, 148.0),
        end: (COL_INTAKE_X + SIDE_BLOCK_W * 0.5, 188.0),
        flow_rate: if cairn_counts.total_active > 0 { 0.45 } else { 0.15 },
        tone: EntityTone::Active,
    }));
}

fn push_router_column(snapshot: &crate::core::CockpitSnapshot, scene: &mut FloorScene) {
    let blocked_work = snapshot.work.iter().filter(|w| w.blocked).count();
    let inbox_items = crate::core::upgrade::build_inbox_items(snapshot);
    let inbox_count = inbox_items.len();
    let has_critical_inbox = inbox_items
        .iter()
        .any(|i| matches!(i.urgency, crate::core::upgrade::InboxUrgency::Critical));
    let is_dispatch_paused = snapshot.dispatch_state.eq_ignore_ascii_case("paused");

    scene.entities.push(plain_block(BlockHeader {
        id: EntityId::ClaimBus,
        x: COL_ROUTER_X,
        y: 120.0,
        h: 104.0,
        code: "RT-01",
        title: "CLAIM BUS",
        subtitle: format!("{} CLAIMS · RV {}", snapshot.claims.len(), snapshot.head_rv),
        badge: if is_dispatch_paused { "PAUSED".to_owned() } else { "ROUTING".to_owned() },
        tone: if is_dispatch_paused { EntityTone::Paused } else { EntityTone::Active },
        pulse_alert: is_dispatch_paused,
    }));

    let inbox_tone = if has_critical_inbox {
        EntityTone::Danger
    } else if inbox_count > 0 {
        EntityTone::Warning
    } else {
        EntityTone::Nominal
    };
    scene.entities.push(plain_block(BlockHeader {
        id: EntityId::OperatorInbox,
        x: COL_ROUTER_X,
        y: 264.0,
        h: 88.0,
        code: "INBOX",
        title: "OPERATOR INBOX",
        subtitle: if inbox_count == 0 {
            "ALL CLEAR · 0 PENDING".to_owned()
        } else {
            format!("{inbox_count} ITEMS NEED ACTION")
        },
        badge: format!("{inbox_count}"),
        tone: inbox_tone,
        pulse_alert: inbox_count > 0,
    }));

    let queue_flow = if is_dispatch_paused { 0.0 } else if !snapshot.work.is_empty() { 0.85 } else { 0.2 };
    scene.conduits.push(manhattan_edge(ConduitSpec {
        id: "work-claims".to_owned(),
        from: EntityId::WorkBuffer,
        to: EntityId::ClaimBus,
        start: (COL_INTAKE_X + SIDE_BLOCK_W, 236.0),
        end: (COL_ROUTER_X, 172.0),
        flow_rate: queue_flow,
        tone: if blocked_work > 0 { EntityTone::Warning } else { EntityTone::Active },
    }));
    scene.conduits.push(manhattan_edge(ConduitSpec {
        id: "inbox-claims".to_owned(),
        from: EntityId::OperatorInbox,
        to: EntityId::ClaimBus,
        start: (COL_ROUTER_X + SIDE_BLOCK_W * 0.5, 264.0),
        end: (COL_ROUTER_X + SIDE_BLOCK_W * 0.5, 224.0),
        flow_rate: if inbox_count > 0 { 0.7 } else { 0.0 },
        tone: if has_critical_inbox { EntityTone::Danger } else { EntityTone::Warning },
    }));
}

pub(super) fn manhattan_edge(spec: ConduitSpec) -> ConduitEdge {
    let mid_x = (spec.start.0 + spec.end.0) * 0.5;
    let waypoints = if (spec.start.0 - spec.end.0).abs() < 1.0
        || (spec.start.1 - spec.end.1).abs() < 1.0
    {
        vec![spec.start, spec.end]
    } else {
        vec![spec.start, (mid_x, spec.start.1), (mid_x, spec.end.1), spec.end]
    };
    ConduitEdge {
        id: spec.id,
        from: spec.from,
        to: spec.to,
        waypoints,
        flow_rate: spec.flow_rate,
        tone: spec.tone,
    }
}

fn compute_scene_bounds(entities: &[EntityBlock], min_bottom: f32) -> (f32, f32, f32, f32) {
    let mut min_x = 0.0_f32;
    let mut min_y = 0.0_f32;
    let mut max_x = COL_OUTPUT_X + SIDE_BLOCK_W + 40.0;
    let mut max_y = min_bottom.max(380.0) + 40.0;
    for entity in entities {
        min_x = min_x.min(entity.x - 24.0);
        min_y = min_y.min(entity.y - 24.0);
        max_x = max_x.max(entity.x + entity.w + 40.0);
        max_y = max_y.max(entity.y + entity.h + 40.0);
    }
    (min_x, min_y, max_x, max_y)
}
