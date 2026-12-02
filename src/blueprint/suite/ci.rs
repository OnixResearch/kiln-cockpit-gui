//! Lattice workflow template, wiring, JSON/Nickel serialization, and diagnostics tests.

#[test]
fn lattice_template_creates_valid_dag_with_sugiyama_layout() {
    let ed = super::super::store::GraphEditorState::new_lattice_template();
    assert_eq!(ed.domain, super::super::defs::modes::EditorDomain::Lattice);
    assert_eq!(ed.graph().node_count(), 7);
    assert_eq!(ed.graph().edge_count(), 7);
    assert!(ed.graph().dag_mode);

    let diags = ed.validate();
    assert!(
        diags.is_empty(),
        "expected clean starter template, got: {diags:?}"
    );

    let trigger = ed
        .graph()
        .nodes()
        .find(|n| n.label == "Merge Candidate")
        .map(|n| n.x);
    let build = ed
        .graph()
        .nodes()
        .find(|n| n.label == "Nix Build")
        .map(|n| n.x);
    let deploy = ed
        .graph()
        .nodes()
        .find(|n| n.label == "Deploy Host")
        .map(|n| n.x);
    let hook = ed
        .graph()
        .nodes()
        .find(|n| n.label == "Swarm Announce Hook")
        .map(|n| n.x);
    assert!(trigger < build);
    assert!(build < deploy);
    assert!(deploy < hook);
}

fn build_three_step_lattice() -> (
    super::super::store::GraphEditorState,
    rat_nodegraph::model::NodeId,
    rat_nodegraph::model::NodeId,
    rat_nodegraph::model::NodeId,
) {
    let mut ed = super::super::store::GraphEditorState::empty(
        super::super::defs::modes::EditorDomain::Lattice,
        "test-dag",
    );
    let a = ed.add_node(
        super::super::defs::pkg::EditorNodeKind::Lattice(
            super::super::defs::ci::LatticeNodeKind::Trigger,
        ),
        "Trigger A",
        "event: push",
    );
    let b = ed.add_node(
        super::super::defs::pkg::EditorNodeKind::Lattice(
            super::super::defs::ci::LatticeNodeKind::Build,
        ),
        "Build B",
        "nix build",
    );
    let c = ed.add_node(
        super::super::defs::pkg::EditorNodeKind::Lattice(
            super::super::defs::ci::LatticeNodeKind::Test,
        ),
        "Test C",
        "cargo test",
    );
    (ed, a, b, c)
}

#[test]
fn lattice_connect_valid_edge_and_reject_cycle_and_mismatched_port_types() -> Result<(), String> {
    let (mut ed, a, b, c) = build_three_step_lattice();

    let a_fire = super::find_output_port(&ed, a, "fire")?;
    let b_trigger = super::find_input_port(&ed, b, "trigger")?;
    let b_artifact = super::find_output_port(&ed, b, "artifact")?;
    let c_artifact = super::find_input_port(&ed, c, "artifact")?;

    assert!(ed.connect_ports(a_fire, b_trigger).is_ok());
    assert!(ed.connect_ports(b_artifact, c_artifact).is_ok());
    assert_eq!(ed.graph().edge_count(), 2);

    let mismatch = ed.connect_ports(a_fire, c_artifact);
    assert!(matches!(
        mismatch,
        Err(rat_nodegraph::model::GraphError::IncompatibleTypes { .. })
    ));
    assert!(
        ed.last_error
            .as_deref()
            .is_some_and(|e| e.contains("incompatible"))
    );

    let c_dep_out = super::find_output_port(&ed, c, "dep")?;
    let b_dep_in = super::find_input_port(&ed, b, "dep")?;
    assert_eq!(
        ed.connect_ports(c_dep_out, b_dep_in),
        Err(rat_nodegraph::model::GraphError::WouldCycle)
    );
    assert!(
        ed.last_error
            .as_deref()
            .is_some_and(|e| e.contains("cycle"))
    );

    let b_dep_out = super::find_output_port(&ed, b, "dep")?;
    assert_eq!(
        ed.connect_ports(b_dep_out, b_dep_in),
        Err(rat_nodegraph::model::GraphError::SelfLoop)
    );
    assert_eq!(
        ed.connect_ports(b_trigger, a_fire),
        Err(rat_nodegraph::model::GraphError::WrongDirection)
    );
    Ok(())
}

#[test]
fn lattice_json_export_reimport_round_trip_and_nickel_preview() -> Result<(), String> {
    let ed = super::super::store::GraphEditorState::new_lattice_template();
    let json = ed.export_lattice_json()?;
    assert!(json.contains("\"schema_version\": \"lattice.workflow.v1\""));
    assert!(json.contains("\"content_blake3\""));
    assert!(json.contains("\"depends_on\""));

    let reimported = super::super::store::GraphEditorState::import_lattice_json(&json)?;
    assert_eq!(
        reimported.domain,
        super::super::defs::modes::EditorDomain::Lattice
    );
    assert_eq!(reimported.graph().node_count(), ed.graph().node_count());
    assert_eq!(reimported.graph().edge_count(), ed.graph().edge_count());
    assert!(reimported.validate().is_empty());

    let minimal = r#"{
        "schema_version": "lattice.workflow.v1",
        "workflow_id": "minimal-ci",
        "steps": [
            {"id": "trg", "kind": "trigger", "label": "Push", "command": "push:main"},
            {"id": "bld", "kind": "build", "label": "Build", "command": "nix build", "depends_on": ["trg"]},
            {"id": "tst", "kind": "test", "label": "Test", "command": "cargo test", "depends_on": ["bld"]}
        ]
    }"#;
    let from_deps = super::super::store::GraphEditorState::import_lattice_json(minimal)?;
    assert_eq!(from_deps.graph().node_count(), 3);
    assert_eq!(from_deps.graph().edge_count(), 2);
    assert!(from_deps.validate().is_empty());

    let ncl = ed.export_lattice_nickel();
    assert!(ncl.contains(
        "let StepKind = [| 'trigger, 'build, 'test, 'gate, 'artifact, 'deploy, 'hook |]"
    ));
    assert!(ncl.contains("workflow_id = \"kiln-factory-gate\""));
    assert!(ncl.contains("kind | StepKind = 'build"));
    assert!(ncl.contains("depends_on = [\"nix-build\"]"));
    Ok(())
}

#[test]
fn lattice_json_import_rejects_malformed_and_cyclic_inputs() {
    assert!(super::super::store::GraphEditorState::import_lattice_json("not-json").is_err());
    assert!(
        super::super::store::GraphEditorState::import_lattice_json(
            r#"{"schema_version":"v1","workflow_id":"x","steps":[]}"#
        )
        .is_err()
    );
    assert!(
        super::super::store::GraphEditorState::import_lattice_json(
            r#"{"schema_version":"v1","workflow_id":"x","steps":[
                {"id":"dup","kind":"build","command":"a"},
                {"id":"dup","kind":"test","command":"b"}
            ]}"#
        )
        .is_err()
    );
    assert!(
        super::super::store::GraphEditorState::import_lattice_json(
            r#"{"schema_version":"v1","workflow_id":"x","steps":[
                {"id":"a","kind":"bogus","command":"a"}
            ]}"#
        )
        .is_err()
    );
    assert!(
        super::super::store::GraphEditorState::import_lattice_json(
            r#"{"schema_version":"v1","workflow_id":"x","steps":[
                {"id":"a","kind":"build","command":"a","depends_on":["b"]},
                {"id":"b","kind":"build","command":"b","depends_on":["a"]}
            ]}"#
        )
        .is_err()
    );
}

#[test]
fn lattice_diagnostics_flag_missing_command_duplicate_id_and_disconnected_node() {
    let mut ed = super::super::store::GraphEditorState::new_lattice_template();
    let orphan = ed.add_node(
        super::super::defs::pkg::EditorNodeKind::Lattice(
            super::super::defs::ci::LatticeNodeKind::Deploy,
        ),
        "Broken Deploy",
        "   ",
    );
    assert!(
        ed.update_node_metadata(orphan, "nix-build", "onix-deploy", 0)
            .is_ok()
    );

    let diags = ed.validate();
    assert!(
        diags
            .iter()
            .any(|d| d.code == "node.disconnected" && d.node_id == Some(orphan))
    );
    assert!(
        diags
            .iter()
            .any(|d| d.code == "lattice.missing_command" && d.node_id == Some(orphan))
    );
    assert!(
        diags
            .iter()
            .any(|d| d.code == "lattice.zero_timeout" && d.node_id == Some(orphan))
    );
    assert!(
        diags
            .iter()
            .any(|d| d.code == "node.duplicate_id" && d.node_id == Some(orphan))
    );
}
