//! Lattice CI workflow DAG node kind definitions and typed port schemas.

/// Lattice CI/workflow DAG node kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LatticeNodeKind {
    Trigger,
    Build,
    Test,
    Gate,
    Artifact,
    Deploy,
    Hook,
}

impl LatticeNodeKind {
    pub const ALL: [Self; 7] = [
        Self::Trigger,
        Self::Build,
        Self::Test,
        Self::Gate,
        Self::Artifact,
        Self::Deploy,
        Self::Hook,
    ];

    /// Canonical wire string identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::Build => "build",
            Self::Test => "test",
            Self::Gate => "gate",
            Self::Artifact => "artifact",
            Self::Deploy => "deploy",
            Self::Hook => "hook",
        }
    }

    /// Parse a wire string into a [`LatticeNodeKind`].
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "trigger" => Ok(Self::Trigger),
            "build" => Ok(Self::Build),
            "test" => Ok(Self::Test),
            "gate" => Ok(Self::Gate),
            "artifact" => Ok(Self::Artifact),
            "deploy" => Ok(Self::Deploy),
            "hook" => Ok(Self::Hook),
            other => Err(format!("unknown lattice node kind '{other}'")),
        }
    }

    /// Short uppercase badge shown in card header and palette chips.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Trigger => "TRG",
            Self::Build => "BLD",
            Self::Test => "TST",
            Self::Gate => "GAT",
            Self::Artifact => "ART",
            Self::Deploy => "DEP",
            Self::Hook => "HOK",
        }
    }

    /// Display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Trigger => "Trigger",
            Self::Build => "Build",
            Self::Test => "Test",
            Self::Gate => "Gate",
            Self::Artifact => "Artifact",
            Self::Deploy => "Deploy",
            Self::Hook => "Hook",
        }
    }

    /// Default execution profile for newly created nodes.
    #[must_use]
    pub const fn default_profile(self) -> &'static str {
        match self {
            Self::Trigger => "event-source",
            Self::Build => "nix-local",
            Self::Test => "ci-strict",
            Self::Gate => "cairn-policy",
            Self::Artifact => "nix-store",
            Self::Deploy => "onix-deploy",
            Self::Hook => "swarm-notify",
        }
    }

    /// Default command/spec body for newly created nodes.
    #[must_use]
    pub const fn default_detail(self) -> &'static str {
        match self {
            Self::Trigger => "event: candidate_ready | branch: main",
            Self::Build => "nix build path:. --no-link --option builders ''",
            Self::Test => {
                "cargo test --offline && cargo clippy --offline --all-targets -- -D warnings"
            }
            Self::Gate => "cairn validate --strict --require-tasks",
            Self::Artifact => "export: result/bin/kiln-cockpit-gui",
            Self::Deploy => "onix-deploy britton-desktop",
            Self::Hook => "swarm-news post bots.announce",
        }
    }

    /// Whether this node kind must declare a non-empty command/spec to pass validation.
    #[must_use]
    pub const fn requires_command(self) -> bool {
        matches!(
            self,
            Self::Build | Self::Test | Self::Gate | Self::Deploy | Self::Hook
        )
    }

    /// Typed input ports for this Lattice kind (`event`, `artifact`, `gate`, `dep`).
    #[must_use]
    pub fn input_ports(self) -> Vec<rat_nodegraph::model::PortSpec> {
        match self {
            Self::Trigger => Vec::new(),
            Self::Build => vec![
                rat_nodegraph::model::PortSpec::new("trigger", "event"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Test => vec![
                rat_nodegraph::model::PortSpec::new("artifact", "artifact"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Gate => vec![
                rat_nodegraph::model::PortSpec::new("verdict", "gate"),
                rat_nodegraph::model::PortSpec::new("artifact", "artifact"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Artifact => vec![
                rat_nodegraph::model::PortSpec::new("artifact", "artifact"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Deploy => vec![
                rat_nodegraph::model::PortSpec::new("approved", "gate"),
                rat_nodegraph::model::PortSpec::new("artifact", "artifact"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Hook => vec![
                rat_nodegraph::model::PortSpec::new("on_event", "event"),
                rat_nodegraph::model::PortSpec::new("approved", "gate"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
        }
    }

    /// Typed output ports for this Lattice kind (`event`, `artifact`, `gate`, `dep`).
    #[must_use]
    pub fn output_ports(self) -> Vec<rat_nodegraph::model::PortSpec> {
        match self {
            Self::Trigger => vec![
                rat_nodegraph::model::PortSpec::new("fire", "event"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Build => vec![
                rat_nodegraph::model::PortSpec::new("artifact", "artifact"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Test => vec![
                rat_nodegraph::model::PortSpec::new("verdict", "gate"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Gate => vec![
                rat_nodegraph::model::PortSpec::new("approved", "gate"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Artifact => vec![
                rat_nodegraph::model::PortSpec::new("bundle", "artifact"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Deploy => vec![
                rat_nodegraph::model::PortSpec::new("deployed", "event"),
                rat_nodegraph::model::PortSpec::new("dep", "dep"),
            ],
            Self::Hook => vec![rat_nodegraph::model::PortSpec::new("done", "event")],
        }
    }
}
