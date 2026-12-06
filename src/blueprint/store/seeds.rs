//! Built-in Lattice CI workflow and Cairn lifecycle starter DAG templates.

/// Built-in OnixResearch Factory OS Lattice workflow presets loadable in 1 click.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum LatticePreset {
    ShipMantle,
    CoevolutionGate,
    HotShip,
}

impl LatticePreset {
    pub const ALL: [Self; 3] = [Self::ShipMantle, Self::CoevolutionGate, Self::HotShip];

    /// Canonical workflow slug (`workflow_name` in [`super::GraphEditorState`]).
    #[must_use]
    pub const fn workflow_id(self) -> &'static str {
        match self {
            Self::ShipMantle => "kiln-ship-mantle",
            Self::CoevolutionGate => "kiln-coevolution-gate",
            Self::HotShip => "kiln-hot-ship",
        }
    }

    /// Compact toolbar button label with node count.
    #[must_use]
    pub const fn button_label(self) -> &'static str {
        match self {
            Self::ShipMantle => "SHIP-MANTLE (9)",
            Self::CoevolutionGate => "COEVO-GATE (10)",
            Self::HotShip => "HOT-SHIP (4)",
        }
    }

    /// Routing key passed through `Message::EditorLoadCairnProject` for 1-click preset loading.
    #[must_use]
    pub const fn loader_key(self) -> &'static str {
        match self {
            Self::ShipMantle => "lattice-preset:kiln-ship-mantle",
            Self::CoevolutionGate => "lattice-preset:kiln-coevolution-gate",
            Self::HotShip => "lattice-preset:kiln-hot-ship",
        }
    }

    /// Parse a routing key back into a [`LatticePreset`].
    #[must_use]
    pub fn from_loader_key(key: &str) -> Option<Self> {
        match key.trim() {
            "lattice-preset:kiln-ship-mantle" => Some(Self::ShipMantle),
            "lattice-preset:kiln-coevolution-gate" => Some(Self::CoevolutionGate),
            "lattice-preset:kiln-hot-ship" => Some(Self::HotShip),
            _ => None,
        }
    }
}

struct LatticeStarterIds {
    kiln_doctor: rat_nodegraph::model::NodeId,
    mantle_build: rat_nodegraph::model::NodeId,
    cas_publish: rat_nodegraph::model::NodeId,
    microvm_gate: rat_nodegraph::model::NodeId,
    onixos_bundle: rat_nodegraph::model::NodeId,
    host_switch: rat_nodegraph::model::NodeId,
    smoke_gate: rat_nodegraph::model::NodeId,
    receipt_sign: rat_nodegraph::model::NodeId,
    swarm_announce: rat_nodegraph::model::NodeId,
}

struct CairnStarterIds {
    proposal: rat_nodegraph::model::NodeId,
    design: rat_nodegraph::model::NodeId,
    req_dag: rat_nodegraph::model::NodeId,
    req_export: rat_nodegraph::model::NodeId,
    task_core: rat_nodegraph::model::NodeId,
    task_canvas: rat_nodegraph::model::NodeId,
    verify: rat_nodegraph::model::NodeId,
    evidence: rat_nodegraph::model::NodeId,
}

const LATTICE_STARTER_ROWS: [(
    &str,
    super::super::defs::ci::LatticeNodeKind,
    &str,
    &str,
    &str,
    u64,
); 9] = [
    (
        "kiln-doctor",
        super::super::defs::ci::LatticeNodeKind::Trigger,
        "Kiln Doctor",
        "kiln doctor --json",
        "preflight",
        60_000,
    ),
    (
        "mantle-build",
        super::super::defs::ci::LatticeNodeKind::Build,
        "Mantle Build",
        "mantle build --store /mantle/store",
        "mantle-unit",
        600_000,
    ),
    (
        "cas-publish",
        super::super::defs::ci::LatticeNodeKind::Artifact,
        "CAS Publish",
        "mantle rust-cache cas-serve --bind :7780",
        "mantle-cas",
        120_000,
    ),
    (
        "microvm-gate",
        super::super::defs::ci::LatticeNodeKind::Test,
        "MicroVM Gate",
        "kiln microvm-gate --deterministic",
        "chaoscontrol-kvm",
        300_000,
    ),
    (
        "onixos-bundle",
        super::super::defs::ci::LatticeNodeKind::Artifact,
        "OnixOS Bundle",
        "kiln ship --bundle kiln.onixos-service-bundle.v1",
        "onixos-bundle",
        180_000,
    ),
    (
        "host-switch",
        super::super::defs::ci::LatticeNodeKind::Deploy,
        "Host Switch",
        "onix-deploy britton-desktop && onix-deploy aspen3",
        "onix-deploy",
        600_000,
    ),
    (
        "smoke-gate",
        super::super::defs::ci::LatticeNodeKind::Gate,
        "Smoke Gate",
        "kiln doctor --json --verify-smoke",
        "smoke-verify",
        120_000,
    ),
    (
        "receipt-sign",
        super::super::defs::ci::LatticeNodeKind::Artifact,
        "Receipt Sign",
        "kiln ship --sign-receipt --cas :7780",
        "aspen-receipt",
        60_000,
    ),
    (
        "swarm-announce",
        super::super::defs::ci::LatticeNodeKind::Hook,
        "Swarm Announce",
        "swarm-news post bots.announce",
        "swarm-notify",
        30_000,
    ),
];

const COEVO_GATE_ROWS: [(
    &str,
    super::super::defs::ci::LatticeNodeKind,
    &str,
    &str,
    &str,
    u64,
); 10] = [
    (
        "doctor-preflight",
        super::super::defs::ci::LatticeNodeKind::Trigger,
        "Doctor Preflight",
        "kiln doctor --json",
        "preflight",
        60_000,
    ),
    (
        "arm-mantle-aspen",
        super::super::defs::ci::LatticeNodeKind::Test,
        "Mantle + Aspen CAS",
        "cargo test -p kiln-adapter-mantle -p kiln-adapter-aspen",
        "coevolution-arm",
        300_000,
    ),
    (
        "arm-mneme-merge",
        super::super::defs::ci::LatticeNodeKind::Test,
        "Mneme + Merge Train",
        "cargo test -p kiln-fleet-core --lib",
        "coevolution-arm",
        300_000,
    ),
    (
        "arm-branchfs-policy",
        super::super::defs::ci::LatticeNodeKind::Test,
        "Branchfs + WASM Policy",
        "cargo test -p kiln-branchfs-fuse -p kiln-policy-wasm",
        "coevolution-arm",
        300_000,
    ),
    (
        "arm-cairn-lattice",
        super::super::defs::ci::LatticeNodeKind::Test,
        "Cairn + Lattice Receipts",
        "cargo test -p kiln-adapter-cairn -p kiln-adapter-lattice",
        "coevolution-arm",
        300_000,
    ),
    (
        "arm-onixos-ship",
        super::super::defs::ci::LatticeNodeKind::Test,
        "OnixOS + MicroVM Gate",
        "kiln microvm-gate --deterministic && kiln ship --dry-run",
        "coevolution-arm",
        300_000,
    ),
    (
        "arm-chaos-cockpit",
        super::super::defs::ci::LatticeNodeKind::Test,
        "Chaos + Cockpit Gate",
        "cargo test -p kiln-chaos-suite",
        "coevolution-arm",
        300_000,
    ),
    (
        "collect-six-arms",
        super::super::defs::ci::LatticeNodeKind::Gate,
        "Collect 6 Arms",
        "lattice merge --all 6-arms",
        "lattice-merge",
        60_000,
    ),
    (
        "emit-verdict",
        super::super::defs::ci::LatticeNodeKind::Artifact,
        "Emit Verdict",
        "kiln ship --emit-verdict COEVOLUTION_VERDICT=PASS",
        "aspen-receipt",
        60_000,
    ),
    (
        "gate-coevolution",
        super::super::defs::ci::LatticeNodeKind::Hook,
        "Co-Evolution Gate",
        "swarm-news post bots.announce --verdict COEVOLUTION_VERDICT",
        "swarm-notify",
        30_000,
    ),
];

const HOT_SHIP_ROWS: [(
    &str,
    super::super::defs::ci::LatticeNodeKind,
    &str,
    &str,
    &str,
    u64,
); 4] = [
    (
        "hot-ship-services",
        super::super::defs::ci::LatticeNodeKind::Trigger,
        "Hot-Ship Services",
        "tools/kiln-hot-ship --restart",
        "mantle-hot-ship",
        120_000,
    ),
    (
        "visual-audit-10p",
        super::super::defs::ci::LatticeNodeKind::Test,
        "Visual Audit (10p)",
        "tools/cockpit-visual-audit --all-pages",
        "cockpit-audit",
        180_000,
    ),
    (
        "doctor-check",
        super::super::defs::ci::LatticeNodeKind::Gate,
        "Doctor Check",
        "kiln doctor --json --verify-smoke",
        "smoke-verify",
        60_000,
    ),
    (
        "hot-ship-verdict",
        super::super::defs::ci::LatticeNodeKind::Hook,
        "Hot-Ship Verdict",
        "swarm-news post bots.announce --verdict HOT_SHIP_VERDICT=PASS",
        "swarm-notify",
        30_000,
    ),
];

const CAIRN_STARTER_ROWS: [(
    &str,
    super::super::defs::pkg::CairnNodeKind,
    &str,
    &str,
    &str,
    bool,
); 8] = [
    (
        "proposal-visual-editor",
        super::super::defs::pkg::CairnNodeKind::Proposal,
        "Proposal · Visual Editor",
        "Introduce interactive Cairn & Lattice DAG editor backed by pure rat-nodegraph.",
        "cairn-lifecycle",
        true,
    ),
    (
        "design-rat-nodegraph",
        super::super::defs::pkg::CairnNodeKind::Design,
        "Design · Pure Core",
        "Vendor model/layout/interaction with zero ratatui deps; render via iced canvas.",
        "cairn-lifecycle",
        true,
    ),
    (
        "req-dag-acyclic",
        super::super::defs::pkg::CairnNodeKind::SpecReq,
        "r[editor.dag.acyclic]",
        "Graph mutations MUST enforce typed port compatibility and reject cycles in DAG mode.",
        "cairn-spec",
        false,
    ),
    (
        "req-export-deterministic",
        super::super::defs::pkg::CairnNodeKind::SpecReq,
        "r[editor.export.deterministic]",
        "Lattice JSON/Nickel and Cairn Markdown exports MUST be deterministic and offline.",
        "cairn-spec",
        false,
    ),
    (
        "task-domain-model",
        super::super::defs::pkg::CairnNodeKind::Task,
        "Task · Graph Domain Core",
        "Implement undo/redo, Sugiyama auto-layout, validation diagnostics, and serializers.",
        "cairn-task",
        true,
    ),
    (
        "task-iced-canvas",
        super::super::defs::pkg::CairnNodeKind::Task,
        "Task · Interactive Canvas",
        "Build drag, pan/zoom, port-to-port wiring, and inspector controls.",
        "cairn-task",
        false,
    ),
    (
        "verify-ci-gate",
        super::super::defs::pkg::CairnNodeKind::VerifyGate,
        "VerifyGate · Offline CI",
        "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings",
        "cairn-verify",
        false,
    ),
    (
        "evidence-nix-receipt",
        super::super::defs::pkg::CairnNodeKind::Evidence,
        "Evidence · Nix Build Green",
        "nix build path:. --no-link --option builders '' passes with zero warnings.",
        "cairn-evidence",
        false,
    ),
];

impl super::GraphEditorState {
    /// Build a built-in OnixResearch Factory OS Lattice workflow preset DAG.
    #[must_use]
    pub fn new_lattice_preset(preset: LatticePreset) -> Self {
        match preset {
            LatticePreset::ShipMantle => Self::new_lattice_template(),
            LatticePreset::CoevolutionGate => Self::new_coevolution_gate_template(),
            LatticePreset::HotShip => Self::new_hot_ship_template(),
        }
    }

    /// Build the default OnixResearch Factory OS (`kiln-ship-mantle`) Lattice starter DAG.
    #[must_use]
    pub fn new_lattice_template() -> Self {
        let mut ed = Self::empty(
            super::super::defs::modes::EditorDomain::Lattice,
            LatticePreset::ShipMantle.workflow_id(),
        );
        let ids = insert_lattice_starter_nodes(&mut ed);
        wire_lattice_starter(&mut ed, &ids);
        finalize_lattice_preset(
            &mut ed,
            ids.mantle_build,
            "Loaded kiln-ship-mantle starter workflow (9 nodes, Sugiyama layout).",
        );
        ed
    }

    /// Build the 6-arm `kiln-coevolution-gate` Factory OS Lattice DAG (10 nodes).
    #[must_use]
    pub fn new_coevolution_gate_template() -> Self {
        let mut ed = Self::empty(
            super::super::defs::modes::EditorDomain::Lattice,
            LatticePreset::CoevolutionGate.workflow_id(),
        );
        let ids = COEVO_GATE_ROWS.map(|(slug, kind, label, detail, profile, timeout_ms)| {
            ed.insert_node_raw(super::NodeInsertSpec {
                slug,
                kind: super::super::defs::pkg::EditorNodeKind::Lattice(kind),
                label,
                detail,
                profile,
                timeout_ms,
                completed: false,
            })
        });
        let preflight = ids[0];
        let collect = ids[7];
        let emit_verdict = ids[8];
        let gate_hook = ids[9];
        for arm in ids.iter().take(7).skip(1).copied() {
            ed.wire_best_effort(preflight, "dep", arm, "dep");
            ed.wire_best_effort(arm, "verdict", collect, "verdict");
        }
        ed.wire_best_effort(collect, "dep", emit_verdict, "dep");
        ed.wire_best_effort(collect, "approved", gate_hook, "approved");
        ed.wire_best_effort(emit_verdict, "dep", gate_hook, "dep");
        finalize_lattice_preset(
            &mut ed,
            collect,
            "Loaded kiln-coevolution-gate workflow (10 nodes, 6 parallel arms).",
        );
        ed
    }

    /// Build the `kiln-hot-ship` fast Mantle hot-ship Lattice DAG (4 nodes).
    #[must_use]
    pub fn new_hot_ship_template() -> Self {
        let mut ed = Self::empty(
            super::super::defs::modes::EditorDomain::Lattice,
            LatticePreset::HotShip.workflow_id(),
        );
        let [hot_ship, visual_audit, doctor_check, verdict] =
            HOT_SHIP_ROWS.map(|(slug, kind, label, detail, profile, timeout_ms)| {
                ed.insert_node_raw(super::NodeInsertSpec {
                    slug,
                    kind: super::super::defs::pkg::EditorNodeKind::Lattice(kind),
                    label,
                    detail,
                    profile,
                    timeout_ms,
                    completed: false,
                })
            });
        ed.wire_best_effort(hot_ship, "dep", visual_audit, "dep");
        ed.wire_best_effort(visual_audit, "verdict", doctor_check, "verdict");
        ed.wire_best_effort(doctor_check, "approved", verdict, "approved");
        finalize_lattice_preset(
            &mut ed,
            hot_ship,
            "Loaded kiln-hot-ship fast loop workflow (4 nodes, Sugiyama layout).",
        );
        ed
    }

    /// Build the default Cairn lifecycle package starter DAG with Sugiyama layout.
    #[must_use]
    pub fn new_cairn_template() -> Self {
        let mut ed = Self::empty(
            super::super::defs::modes::EditorDomain::Cairn,
            "cairn-visual-editor",
        );
        let ids = insert_cairn_starter_nodes(&mut ed);
        wire_cairn_starter(&mut ed, &ids);
        let cfg = ed.layout_config();
        rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
        ed.fit_to_viewport(
            crate::views::editor::DEFAULT_FIT_WIDTH,
            crate::views::editor::DEFAULT_FIT_HEIGHT,
        );
        ed.sync_interaction();
        ed.select_node(ids.proposal, false);
        ed.last_status = Some("Loaded Cairn package starter DAG (8 nodes, traceable).".to_owned());
        ed
    }
}

fn finalize_lattice_preset(
    ed: &mut super::GraphEditorState,
    focus_node: rat_nodegraph::model::NodeId,
    status: &str,
) {
    let cfg = ed.layout_config();
    rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
    ed.fit_to_viewport(
        crate::views::editor::DEFAULT_FIT_WIDTH,
        crate::views::editor::DEFAULT_FIT_HEIGHT,
    );
    ed.sync_interaction();
    ed.select_node(focus_node, false);
    ed.last_status = Some(status.to_owned());
}

fn insert_lattice_starter_nodes(ed: &mut super::GraphEditorState) -> LatticeStarterIds {
    let [
        kiln_doctor,
        mantle_build,
        cas_publish,
        microvm_gate,
        onixos_bundle,
        host_switch,
        smoke_gate,
        receipt_sign,
        swarm_announce,
    ] = LATTICE_STARTER_ROWS.map(|(slug, kind, label, detail, profile, timeout_ms)| {
        ed.insert_node_raw(super::NodeInsertSpec {
            slug,
            kind: super::super::defs::pkg::EditorNodeKind::Lattice(kind),
            label,
            detail,
            profile,
            timeout_ms,
            completed: false,
        })
    });
    LatticeStarterIds {
        kiln_doctor,
        mantle_build,
        cas_publish,
        microvm_gate,
        onixos_bundle,
        host_switch,
        smoke_gate,
        receipt_sign,
        swarm_announce,
    }
}

fn wire_lattice_starter(ed: &mut super::GraphEditorState, ids: &LatticeStarterIds) {
    ed.wire_best_effort(ids.kiln_doctor, "fire", ids.mantle_build, "trigger");
    ed.wire_best_effort(ids.mantle_build, "artifact", ids.cas_publish, "artifact");
    ed.wire_best_effort(ids.mantle_build, "artifact", ids.microvm_gate, "artifact");
    ed.wire_best_effort(ids.cas_publish, "bundle", ids.onixos_bundle, "artifact");
    ed.wire_best_effort(ids.microvm_gate, "dep", ids.onixos_bundle, "dep");
    ed.wire_best_effort(ids.onixos_bundle, "bundle", ids.host_switch, "artifact");
    ed.wire_best_effort(ids.host_switch, "dep", ids.smoke_gate, "dep");
    ed.wire_best_effort(ids.smoke_gate, "dep", ids.receipt_sign, "dep");
    ed.wire_best_effort(ids.smoke_gate, "approved", ids.swarm_announce, "approved");
}

fn insert_cairn_starter_nodes(ed: &mut super::GraphEditorState) -> CairnStarterIds {
    let ids = CAIRN_STARTER_ROWS.map(|(slug, kind, label, detail, profile, completed)| {
        ed.insert_node_raw(super::NodeInsertSpec {
            slug,
            kind: super::super::defs::pkg::EditorNodeKind::Cairn(kind),
            label,
            detail,
            profile,
            timeout_ms: 0,
            completed,
        })
    });
    CairnStarterIds {
        proposal: ids[0],
        design: ids[1],
        req_dag: ids[2],
        req_export: ids[3],
        task_core: ids[4],
        task_canvas: ids[5],
        verify: ids[6],
        evidence: ids[7],
    }
}

fn wire_cairn_starter(ed: &mut super::GraphEditorState, ids: &CairnStarterIds) {
    ed.wire_best_effort(ids.proposal, "rationale", ids.design, "rationale");
    ed.wire_best_effort(ids.design, "spec", ids.req_dag, "spec");
    ed.wire_best_effort(ids.design, "spec", ids.req_export, "spec");
    ed.wire_best_effort(ids.req_dag, "spec", ids.task_core, "spec");
    ed.wire_best_effort(ids.req_export, "spec", ids.task_canvas, "spec");
    ed.wire_best_effort(ids.req_dag, "spec", ids.verify, "spec");
    ed.wire_best_effort(ids.req_export, "spec", ids.verify, "spec");
    ed.wire_best_effort(ids.task_core, "evidence", ids.verify, "evidence");
    ed.wire_best_effort(ids.task_canvas, "evidence", ids.verify, "evidence");
    ed.wire_best_effort(ids.verify, "evidence", ids.evidence, "evidence");
}
