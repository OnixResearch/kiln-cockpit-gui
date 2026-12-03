//! Project, Cairn lifecycle, claim metadata, Slurm form, and HC registration form types.

/// Enrolled project record returned by `GET {prefix}/projects`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "ProjectRecordView::empty")]
pub struct ProjectRecordView {
    pub repository: String,
    pub project: String,
    pub checkout: Option<String>,
    pub mode: String,
    pub source: String,
    pub enabled: bool,
    pub cairn_detected: bool,
    pub added_at_ms: u64,
}

impl ProjectRecordView {
    const fn empty() -> Self {
        Self {
            repository: String::new(),
            project: String::new(),
            checkout: None,
            mode: String::new(),
            source: String::new(),
            enabled: false,
            cairn_detected: false,
            added_at_ms: 0,
        }
    }
}

/// Summary row for one Cairn lifecycle change returned by `GET {prefix}/cairn/changes`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "CairnChangeSummaryView::empty")]
pub struct CairnChangeSummaryView {
    pub repository: String,
    pub change_id: String,
    pub stage: String,
    pub archived: bool,
    pub has_proposal: bool,
    pub has_design: bool,
    pub has_tasks: bool,
    pub task_done: u32,
    pub task_total: u32,
    pub depends_on: Vec<String>,
    pub summary: String,
    pub updated_ms: u64,
}

impl CairnChangeSummaryView {
    const fn empty() -> Self {
        Self {
            repository: String::new(),
            change_id: String::new(),
            stage: String::new(),
            archived: false,
            has_proposal: false,
            has_design: false,
            has_tasks: false,
            task_done: 0,
            task_total: 0,
            depends_on: Vec::new(),
            summary: String::new(),
            updated_ms: 0,
        }
    }
}

/// Single task checklist entry inside a Cairn change detail view.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "CairnTaskItemView::empty")]
pub struct CairnTaskItemView {
    pub index: usize,
    pub done: bool,
    pub text: String,
}

impl CairnTaskItemView {
    const fn empty() -> Self {
        Self {
            index: 0,
            done: false,
            text: String::new(),
        }
    }
}

/// Full Cairn change artifacts and task checklist returned by `GET {prefix}/cairn/detail`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "CairnChangeDetailView::empty")]
pub struct CairnChangeDetailView {
    pub repository: String,
    pub change_id: String,
    pub stage: String,
    pub archived: bool,
    pub proposal: String,
    pub design: String,
    pub tasks: String,
    pub proposal_blake3: Option<String>,
    pub design_blake3: Option<String>,
    pub tasks_blake3: Option<String>,
    pub task_items: Vec<CairnTaskItemView>,
    pub depends_on: Vec<String>,
    pub specs: Vec<String>,
}

impl CairnChangeDetailView {
    const fn empty() -> Self {
        Self {
            repository: String::new(),
            change_id: String::new(),
            stage: String::new(),
            archived: false,
            proposal: String::new(),
            design: String::new(),
            tasks: String::new(),
            proposal_blake3: None,
            design_blake3: None,
            tasks_blake3: None,
            task_items: Vec::new(),
            depends_on: Vec::new(),
            specs: Vec::new(),
        }
    }

    /// Return the BLAKE3 digest captured when this detail was loaded for `tab`.
    #[must_use]
    pub fn artifact_blake3(&self, tab: CairnArtifactTab) -> Option<String> {
        let digest = match tab {
            CairnArtifactTab::Proposal => self.proposal_blake3.as_deref(),
            CairnArtifactTab::Design => self.design_blake3.as_deref(),
            CairnArtifactTab::Tasks => self.tasks_blake3.as_deref(),
        };
        digest.map(ToOwned::to_owned)
    }
}

/// Gate validation result returned by `POST {prefix}/cairn/validate`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "CairnValidationResultView::empty")]
pub struct CairnValidationResultView {
    pub repository: String,
    pub change_id: String,
    pub passed: bool,
    pub stage: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub task_done: u32,
    pub task_total: u32,
}

impl CairnValidationResultView {
    const fn empty() -> Self {
        Self {
            repository: String::new(),
            change_id: String::new(),
            passed: false,
            stage: String::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            task_done: 0,
            task_total: 0,
        }
    }
}

/// View 5 stage filter pill selection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CairnStageFilter {
    #[default]
    All,
    Proposal,
    Design,
    Tasks,
    Ready,
    Completed,
    Archived,
}

/// Active artifact editor tab inside the View 5 Cairn Inspector.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CairnArtifactTab {
    #[default]
    Proposal,
    Design,
    Tasks,
}

impl CairnArtifactTab {
    /// Wire artifact identifier expected by `POST {prefix}/cairn/artifact`.
    #[must_use]
    pub const fn as_wire_str(self) -> &'static str {
        match self {
            Self::Proposal => "proposal",
            Self::Design => "design",
            Self::Tasks => "tasks",
        }
    }

    /// Uppercase markdown tab label rendered in the inspector header.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Proposal => "PROPOSAL.MD",
            Self::Design => "DESIGN.MD",
            Self::Tasks => "TASKS.MD",
        }
    }
}

/// Aggregated stage counts across listed Cairn changes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CairnStageCounts {
    pub total: usize,
    pub total_active: usize,
    pub proposal: usize,
    pub design: usize,
    pub tasks: usize,
    pub ready: usize,
    pub completed: usize,
    pub archived: usize,
}

/// Editable View 5 `+ ENROLL PROJECT` form state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectEnrollForm {
    pub repository: String,
    pub project: String,
    pub checkout: String,
    pub dispatchable: bool,
}

impl Default for ProjectEnrollForm {
    fn default() -> Self {
        Self {
            repository: String::new(),
            project: String::new(),
            checkout: String::new(),
            dispatchable: true,
        }
    }
}

/// Editable View 5 `+ NEW CAIRN CHANGE` form state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CairnCreateForm {
    pub repository: String,
    pub change_id: String,
    pub request: String,
    pub domain: String,
}

/// Editable View 5 Cairn promote-to-work-queue controls.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CairnPromoteForm {
    pub priority: String,
    pub interactive: bool,
    pub permitted_paths: String,
    pub budget_attempts: String,
}

impl Default for CairnPromoteForm {
    fn default() -> Self {
        Self {
            priority: crate::core::DEFAULT_CAIRN_PROMOTE_PRIORITY.to_string(),
            interactive: true,
            permitted_paths: String::new(),
            budget_attempts: crate::core::DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS.to_string(),
        }
    }
}
