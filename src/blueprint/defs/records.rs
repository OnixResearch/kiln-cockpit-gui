//! Node metadata, validation diagnostics, and Cairn project projection inputs.

/// Domain metadata attached to each `rat_nodegraph::model::NodeId`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NodeMeta {
    pub slug: String,
    pub kind: super::pkg::EditorNodeKind,
    pub detail: String,
    pub profile: String,
    pub timeout_ms: u64,
    pub completed: bool,
}

/// Live validation diagnostic severity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

/// Validation diagnostic produced by [`crate::blueprint::GraphEditorState::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphDiagnostic {
    pub severity: DiagnosticSeverity,
    pub code: &'static str,
    pub node_id: Option<rat_nodegraph::model::NodeId>,
    pub message: String,
}

/// Live Cairn project projection input assembled from `kiln-fleet` snapshot data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CairnProjectSummary {
    pub repository: String,
    pub project: String,
    pub changes: Vec<crate::core::CairnChangeSummaryView>,
    pub detail: Option<crate::core::CairnChangeDetailView>,
}

impl CairnProjectSummary {
    /// Assemble a [`CairnProjectSummary`] for `repository` from cockpit snapshot slices.
    #[must_use]
    pub fn from_cockpit_snapshot(
        repository: &str,
        projects: &[crate::core::ProjectRecordView],
        changes: &[crate::core::CairnChangeSummaryView],
        detail: Option<&crate::core::CairnChangeDetailView>,
    ) -> Self {
        let project_name = projects
            .iter()
            .find(|p| p.repository == repository)
            .map_or_else(|| repository.to_owned(), |p| p.project.clone());
        let repo_changes: Vec<crate::core::CairnChangeSummaryView> = changes
            .iter()
            .filter(|c| c.repository == repository)
            .cloned()
            .collect();
        let matching_detail = detail.filter(|d| d.repository == repository).cloned();
        Self {
            repository: repository.to_owned(),
            project: project_name,
            changes: repo_changes,
            detail: matching_detail,
        }
    }
}
