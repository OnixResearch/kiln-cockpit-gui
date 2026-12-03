//! Cockpit tab definitions and static UI module registry.

/// Active section / view inside the Kiln Steering Cockpit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CockpitTab {
    Factory,
    Machines,
    Inbox,
    Claims,
    Work,
    MergeQueue,
    Panes,
    Cairn,
    Editor,
    Egglog,
}

impl CockpitTab {
    /// Canonical lowercase CLI/wire identifier for this section.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Factory => "factory",
            Self::Machines => "machines",
            Self::Inbox => "inbox",
            Self::Claims => "claims",
            Self::Work => "work",
            Self::MergeQueue => "merge_queue",
            Self::Panes => "panes",
            Self::Cairn => "cairn",
            Self::Editor => "editor",
            Self::Egglog => "egglog",
        }
    }

    /// Parse a CLI, env, or config module/view identifier into a [`CockpitTab`].
    pub fn parse(raw: &str) -> Result<Self, String> {
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "factory" | "floor" | "map" => Ok(Self::Factory),
            "machines" => Ok(Self::Machines),
            "inbox" => Ok(Self::Inbox),
            "claims" => Ok(Self::Claims),
            "work" => Ok(Self::Work),
            "merge_queue" | "merge-queue" | "mergequeue" | "merge" => Ok(Self::MergeQueue),
            "panes" => Ok(Self::Panes),
            "cairn" => Ok(Self::Cairn),
            "editor" => Ok(Self::Editor),
            "egglog" => Ok(Self::Egglog),
            other => Err(format!(
                "unknown view '{other}' (expected factory, machines, inbox, claims, work, merge_queue, panes, cairn, editor, or egglog)"
            )),
        }
    }

    /// Advance to the next section in tab order.
    #[cfg(test)]
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Factory => Self::Machines,
            Self::Machines => Self::Inbox,
            Self::Inbox => Self::Claims,
            Self::Claims => Self::Work,
            Self::Work => Self::MergeQueue,
            Self::MergeQueue => Self::Panes,
            Self::Panes => Self::Cairn,
            Self::Cairn => Self::Editor,
            Self::Editor => Self::Egglog,
            Self::Egglog => Self::Factory,
        }
    }
}

/// Static descriptor for a modular cockpit view.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CockpitModuleSpec {
    pub tab: CockpitTab,
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub kicker: &'static str,
    pub title: &'static str,
    pub default_enabled: bool,
}

/// Canonical ordered registry of all cockpit UI modules.
///
/// `Egglog` is opt-in (`default_enabled: false`) so the default cockpit loads the 8 core
/// Factory views (`Machines`, `Inbox`, `Claims`, `Work`, `MergeQueue`, `Panes`, `Cairn`, `Editor`).
pub const COCKPIT_MODULES: [CockpitModuleSpec; 10] = [
    CockpitModuleSpec {
        tab: CockpitTab::Factory,
        id: "factory",
        label: "Factory Floor",
        short_label: "FACTORY",
        kicker: "SPATIAL TOPOLOGY · LIVE 60 FPS GPU FLOOR",
        title: "Kiln Factory Floor",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Machines,
        id: "machines",
        label: "Machines",
        short_label: "MACHINES",
        kicker: "FLEET TELEMETRY · PRESSURE & OIDC",
        title: "Enrolled Machines",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Inbox,
        id: "inbox",
        label: "Inbox",
        short_label: "INBOX",
        kicker: "MISSION CONTROL · DECISIONS & AUDIT",
        title: "Operator Inbox & Audit",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Claims,
        id: "claims",
        label: "Claims",
        short_label: "CLAIMS",
        kicker: "COORDINATOR AUTHORITY · FENCES & API TOKENS",
        title: "Active Claims & Tokens",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Work,
        id: "work",
        label: "Work Queue",
        short_label: "WORK",
        kicker: "WORK QUEUE · PR GATES · FAIRNESS",
        title: "Work Queue & PR Gates",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::MergeQueue,
        id: "merge_queue",
        label: "Merge Queue",
        short_label: "MERGE",
        kicker: "SPECULATIVE MERGE TRAIN · DEV-ONLY",
        title: "Merge Queue",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Panes,
        id: "panes",
        label: "Live Panes",
        short_label: "PANES",
        kicker: "LIVE HERDR CORE (HC) · OSC 7501",
        title: "Active Attempts & Panes",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Cairn,
        id: "cairn",
        label: "Cairn & Projects",
        short_label: "CAIRN",
        kicker: "CAIRN LIFECYCLE · DYNAMIC PROJECTS",
        title: "Cairn & Projects",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Editor,
        id: "editor",
        label: "Visual Editor",
        short_label: "EDT",
        kicker: "CAIRN & LATTICE · RAT-NODEGRAPH",
        title: "Cairn & Lattice Visual Editor",
        default_enabled: true,
    },
    CockpitModuleSpec {
        tab: CockpitTab::Egglog,
        id: "egglog",
        label: "Egglog Verifier",
        short_label: "EGGLOG",
        kicker: "FORMAL VERIFICATION · E-GRAPHS",
        title: "Egglog Proof Runner",
        default_enabled: false,
    },
];

/// Return the static [`CockpitModuleSpec`] for a [`CockpitTab`].
#[must_use]
pub const fn module_spec(tab: CockpitTab) -> &'static CockpitModuleSpec {
    let [
        factory,
        machines,
        inbox,
        claims,
        work,
        merge_queue,
        panes,
        cairn,
        editor,
        egglog,
    ] = &COCKPIT_MODULES;
    match tab {
        CockpitTab::Factory => factory,
        CockpitTab::Machines => machines,
        CockpitTab::Inbox => inbox,
        CockpitTab::Claims => claims,
        CockpitTab::Work => work,
        CockpitTab::MergeQueue => merge_queue,
        CockpitTab::Panes => panes,
        CockpitTab::Cairn => cairn,
        CockpitTab::Editor => editor,
        CockpitTab::Egglog => egglog,
    }
}
