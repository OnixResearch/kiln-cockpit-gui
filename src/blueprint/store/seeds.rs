//! Built-in Lattice CI workflow and Cairn lifecycle starter DAG templates.

struct LatticeStarterIds {
    trigger: rat_nodegraph::model::NodeId,
    build: rat_nodegraph::model::NodeId,
    test: rat_nodegraph::model::NodeId,
    artifact: rat_nodegraph::model::NodeId,
    gate: rat_nodegraph::model::NodeId,
    deploy: rat_nodegraph::model::NodeId,
    hook: rat_nodegraph::model::NodeId,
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
); 7] = [
    (
        "push-candidate",
        super::super::defs::ci::LatticeNodeKind::Trigger,
        "Merge Candidate",
        "event: candidate_ready | branch: main",
        "event-source",
        60_000,
    ),
    (
        "nix-build",
        super::super::defs::ci::LatticeNodeKind::Build,
        "Nix Build",
        "nix build path:. --no-link --option builders ''",
        "nix-local",
        600_000,
    ),
    (
        "unit-clippy-test",
        super::super::defs::ci::LatticeNodeKind::Test,
        "Unit + Clippy Test",
        "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings",
        "ci-strict",
        300_000,
    ),
    (
        "release-bundle",
        super::super::defs::ci::LatticeNodeKind::Artifact,
        "Release Bundle",
        "artifact: result/bin/kiln-cockpit-gui",
        "nix-store",
        120_000,
    ),
    (
        "cairn-gate",
        super::super::defs::ci::LatticeNodeKind::Gate,
        "Cairn Gate",
        "cairn validate --strict --require-tasks",
        "cairn-policy",
        180_000,
    ),
    (
        "deploy-host",
        super::super::defs::ci::LatticeNodeKind::Deploy,
        "Deploy Host",
        "onix-deploy britton-desktop",
        "onix-deploy",
        600_000,
    ),
    (
        "swarm-hook",
        super::super::defs::ci::LatticeNodeKind::Hook,
        "Swarm Announce Hook",
        "swarm-news post bots.announce",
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
    /// Build the default Lattice CI workflow starter DAG with Sugiyama layout.
    #[must_use]
    pub fn new_lattice_template() -> Self {
        let mut ed = Self::empty(
            super::super::defs::modes::EditorDomain::Lattice,
            "kiln-factory-gate",
        );
        let ids = insert_lattice_starter_nodes(&mut ed);
        wire_lattice_starter(&mut ed, &ids);
        let cfg = ed.layout_config();
        rat_nodegraph::layout::auto_layout(&mut ed.graph, &cfg);
        ed.fit_to_viewport(
            crate::views::editor::DEFAULT_FIT_WIDTH,
            crate::views::editor::DEFAULT_FIT_HEIGHT,
        );
        ed.sync_interaction();
        ed.select_node(ids.build, false);
        ed.last_status =
            Some("Loaded Lattice starter workflow (7 nodes, Sugiyama layout).".to_owned());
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

fn insert_lattice_starter_nodes(ed: &mut super::GraphEditorState) -> LatticeStarterIds {
    let ids = LATTICE_STARTER_ROWS.map(|(slug, kind, label, detail, profile, timeout_ms)| {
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
        trigger: ids[0],
        build: ids[1],
        test: ids[2],
        artifact: ids[3],
        gate: ids[4],
        deploy: ids[5],
        hook: ids[6],
    }
}

fn wire_lattice_starter(ed: &mut super::GraphEditorState, ids: &LatticeStarterIds) {
    ed.wire_best_effort(ids.trigger, "fire", ids.build, "trigger");
    ed.wire_best_effort(ids.build, "artifact", ids.test, "artifact");
    ed.wire_best_effort(ids.build, "artifact", ids.artifact, "artifact");
    ed.wire_best_effort(ids.test, "verdict", ids.gate, "verdict");
    ed.wire_best_effort(ids.artifact, "bundle", ids.gate, "artifact");
    ed.wire_best_effort(ids.gate, "approved", ids.deploy, "approved");
    ed.wire_best_effort(ids.deploy, "deployed", ids.hook, "on_event");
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
