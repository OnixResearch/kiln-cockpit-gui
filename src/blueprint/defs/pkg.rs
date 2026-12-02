//! Cairn lifecycle node kinds and the tagged Lattice/Cairn node kind union.

/// Cairn lifecycle & traceability DAG node kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CairnNodeKind {
    Proposal,
    Design,
    SpecReq,
    Task,
    VerifyGate,
    Evidence,
}

impl CairnNodeKind {
    pub const ALL: [Self; 6] = [
        Self::Proposal,
        Self::Design,
        Self::SpecReq,
        Self::Task,
        Self::VerifyGate,
        Self::Evidence,
    ];

    /// Canonical wire string identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proposal => "proposal",
            Self::Design => "design",
            Self::SpecReq => "spec_req",
            Self::Task => "task",
            Self::VerifyGate => "verify_gate",
            Self::Evidence => "evidence",
        }
    }

    /// Parse a wire string into a [`CairnNodeKind`].
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "proposal" => Ok(Self::Proposal),
            "design" => Ok(Self::Design),
            "spec_req" | "spec" | "requirement" => Ok(Self::SpecReq),
            "task" => Ok(Self::Task),
            "verify_gate" | "gate" | "verify" => Ok(Self::VerifyGate),
            "evidence" => Ok(Self::Evidence),
            other => Err(format!("unknown cairn node kind '{other}'")),
        }
    }

    /// Short uppercase badge shown in card header and palette chips.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Proposal => "PRP",
            Self::Design => "DSN",
            Self::SpecReq => "REQ",
            Self::Task => "TSK",
            Self::VerifyGate => "VRF",
            Self::Evidence => "EVD",
        }
    }

    /// Display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Proposal => "Proposal",
            Self::Design => "Design",
            Self::SpecReq => "SpecReq",
            Self::Task => "Task",
            Self::VerifyGate => "VerifyGate",
            Self::Evidence => "Evidence",
        }
    }

    /// Default detail body for newly created nodes.
    #[must_use]
    pub const fn default_detail(self) -> &'static str {
        match self {
            Self::Proposal => "Why this change exists and bounded blast radius.",
            Self::Design => "Pure core + thin shell design and failure invariants.",
            Self::SpecReq => "r[domain.requirement] System MUST enforce deterministic invariants.",
            Self::Task => "Implement slice and add positive + negative unit tests.",
            Self::VerifyGate => {
                "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings"
            }
            Self::Evidence => "Recorded build + test receipt with exact revision digest.",
        }
    }

    /// Typed input ports (`rationale`, `spec`, `task`, `evidence`).
    #[must_use]
    pub fn input_ports(self) -> Vec<rat_nodegraph::model::PortSpec> {
        match self {
            Self::Proposal => Vec::new(),
            Self::Design => vec![rat_nodegraph::model::PortSpec::new(
                "rationale",
                "rationale",
            )],
            Self::SpecReq => vec![
                rat_nodegraph::model::PortSpec::new("rationale", "rationale"),
                rat_nodegraph::model::PortSpec::new("spec", "spec"),
            ],
            Self::Task => vec![
                rat_nodegraph::model::PortSpec::new("spec", "spec"),
                rat_nodegraph::model::PortSpec::new("task", "task"),
            ],
            Self::VerifyGate => vec![
                rat_nodegraph::model::PortSpec::new("spec", "spec"),
                rat_nodegraph::model::PortSpec::new("task", "task"),
                rat_nodegraph::model::PortSpec::new("evidence", "evidence"),
            ],
            Self::Evidence => vec![rat_nodegraph::model::PortSpec::new("evidence", "evidence")],
        }
    }

    /// Typed output ports (`rationale`, `spec`, `task`, `evidence`).
    #[must_use]
    pub fn output_ports(self) -> Vec<rat_nodegraph::model::PortSpec> {
        match self {
            Self::Proposal => vec![rat_nodegraph::model::PortSpec::new(
                "rationale",
                "rationale",
            )],
            Self::Design => vec![
                rat_nodegraph::model::PortSpec::new("spec", "spec"),
                rat_nodegraph::model::PortSpec::new("rationale", "rationale"),
            ],
            Self::SpecReq => vec![
                rat_nodegraph::model::PortSpec::new("spec", "spec"),
                rat_nodegraph::model::PortSpec::new("task", "task"),
            ],
            Self::Task => vec![
                rat_nodegraph::model::PortSpec::new("task", "task"),
                rat_nodegraph::model::PortSpec::new("evidence", "evidence"),
            ],
            Self::VerifyGate => vec![rat_nodegraph::model::PortSpec::new("evidence", "evidence")],
            Self::Evidence => Vec::new(),
        }
    }
}

/// Tagged union of Lattice and Cairn node kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(tag = "domain", content = "kind", rename_all = "snake_case")]
pub enum EditorNodeKind {
    Lattice(super::ci::LatticeNodeKind),
    Cairn(CairnNodeKind),
}

impl EditorNodeKind {
    /// Short uppercase badge.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.badge(),
            Self::Cairn(k) => k.badge(),
        }
    }

    /// Human-readable kind label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.label(),
            Self::Cairn(k) => k.label(),
        }
    }

    /// Wire identifier string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.as_str(),
            Self::Cairn(k) => k.as_str(),
        }
    }

    /// Default detail text.
    #[must_use]
    pub const fn default_detail(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.default_detail(),
            Self::Cairn(k) => k.default_detail(),
        }
    }

    /// Default profile string.
    #[must_use]
    pub const fn default_profile(self) -> &'static str {
        match self {
            Self::Lattice(k) => k.default_profile(),
            Self::Cairn(_) => "cairn-lifecycle",
        }
    }

    /// Typed input ports.
    #[must_use]
    pub fn input_ports(self) -> Vec<rat_nodegraph::model::PortSpec> {
        match self {
            Self::Lattice(k) => k.input_ports(),
            Self::Cairn(k) => k.input_ports(),
        }
    }

    /// Typed output ports.
    #[must_use]
    pub fn output_ports(self) -> Vec<rat_nodegraph::model::PortSpec> {
        match self {
            Self::Lattice(k) => k.output_ports(),
            Self::Cairn(k) => k.output_ports(),
        }
    }
}
