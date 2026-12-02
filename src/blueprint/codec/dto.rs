//! Wire JSON schemas for Lattice workflows and Cairn graphs with explicit defaults.

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct LatticeWorkflowJson {
    pub(super) schema_version: String,
    pub(super) workflow_id: String,
    #[serde(default = "default_empty_string")]
    pub(super) content_blake3: String,
    pub(super) steps: Vec<LatticeStepJson>,
    #[serde(default = "default_empty_wires")]
    pub(super) wires: Vec<WorkflowWireJson>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct LatticeStepJson {
    pub(super) id: String,
    pub(super) kind: String,
    #[serde(default = "default_empty_string")]
    pub(super) label: String,
    #[serde(default = "default_empty_string")]
    pub(super) command: String,
    #[serde(default = "default_empty_string")]
    pub(super) profile: String,
    #[serde(default = "default_timeout")]
    pub(super) timeout_ms: u64,
    #[serde(default = "default_empty_strings")]
    pub(super) depends_on: Vec<String>,
    #[serde(default = "default_no_position")]
    pub(super) position: Option<[i32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct WorkflowWireJson {
    pub(super) from_step: String,
    pub(super) from_port: String,
    pub(super) to_step: String,
    pub(super) to_port: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct CairnGraphJson {
    pub(super) schema_version: String,
    pub(super) package_id: String,
    pub(super) nodes: Vec<CairnNodeJson>,
    #[serde(default = "default_empty_wires")]
    pub(super) wires: Vec<WorkflowWireJson>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct CairnNodeJson {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) label: String,
    #[serde(default = "default_empty_string")]
    pub(super) detail: String,
    #[serde(default = "default_false")]
    pub(super) completed: bool,
    #[serde(default = "default_no_position")]
    pub(super) position: Option<[i32; 2]>,
}

const fn default_timeout() -> u64 {
    super::super::defs::limits::DEFAULT_LATTICE_TIMEOUT_MS
}

const fn default_empty_string() -> String {
    String::new()
}

const fn default_empty_strings() -> Vec<String> {
    Vec::new()
}

const fn default_empty_wires() -> Vec<WorkflowWireJson> {
    Vec::new()
}

const fn default_no_position() -> Option<[i32; 2]> {
    None
}

const fn default_false() -> bool {
    false
}
