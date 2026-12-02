//! Active editor domain and export preview format enums.

/// Active visual editor domain mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorDomain {
    Lattice,
    Cairn,
}

impl EditorDomain {
    /// Human-readable mode title.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lattice => "LATTICE WORKFLOW",
            Self::Cairn => "CAIRN PACKAGE",
        }
    }

    /// All palette node kinds available in this domain.
    #[must_use]
    pub fn palette_kinds(self) -> Vec<super::pkg::EditorNodeKind> {
        match self {
            Self::Lattice => super::ci::LatticeNodeKind::ALL
                .iter()
                .copied()
                .map(super::pkg::EditorNodeKind::Lattice)
                .collect(),
            Self::Cairn => super::pkg::CairnNodeKind::ALL
                .iter()
                .copied()
                .map(super::pkg::EditorNodeKind::Cairn)
                .collect(),
        }
    }
}

/// Export preview format shown in the right-hand inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    Json,
    Nickel,
    Markdown,
}

impl ExportFormat {
    /// Short uppercase label for toolbar/tab toggles.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Nickel => "NCL",
            Self::Markdown => "MD",
        }
    }

    /// Suggested filename extension for local export.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Nickel => "ncl",
            Self::Markdown => "md",
        }
    }

    /// Supported export formats for the active editor domain.
    #[must_use]
    pub const fn for_domain(domain: EditorDomain) -> [Self; 2] {
        match domain {
            EditorDomain::Lattice => [Self::Json, Self::Nickel],
            EditorDomain::Cairn => [Self::Json, Self::Markdown],
        }
    }

    /// Normalize a requested format to one supported by `domain`.
    #[must_use]
    pub const fn normalize_for_domain(self, domain: EditorDomain) -> Self {
        match (domain, self) {
            (_, Self::Json) => Self::Json,
            (EditorDomain::Lattice, Self::Nickel | Self::Markdown) => Self::Nickel,
            (EditorDomain::Cairn, Self::Markdown | Self::Nickel) => Self::Markdown,
        }
    }
}
