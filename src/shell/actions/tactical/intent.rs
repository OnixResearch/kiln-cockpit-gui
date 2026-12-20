//! Nested tactical HUD messages: command palette, help, chrome, log viewer, inbox, and audit.

/// HUD interactions routed through [`crate::shell::Message::Ui`].
#[derive(Debug, Clone)]
pub enum UiMsg {
    OpenPalette,
    ClosePalette,
    PaletteQueryChanged(String),
    /// Move the highlighted palette row by a signed step (`-1` up, `+1` down).
    PaletteMove(i8),
    /// Run the palette row at this index of the current filtered list.
    PaletteExecute(usize),
    /// Run the highlighted palette row (`Enter` in the palette search input).
    PaletteSubmit,
    ToggleHelp,
    ToggleRail,
    ToggleDebug,
    CopyText {
        label: String,
        value: String,
    },
    ToggleExpandHost(String),
    ToggleExpandRisingTideRepo(String),
    ApplyRoute(crate::core::upgrade::HashRoute),
    LogSearchChanged(String),
    LogToggleSection(u32),
    LogSelectLine(u32),
    LogCopyRange,
    LogCopyPermalink,
    /// Page the virtualized log window: `i32::MIN` top, `i32::MAX` tail, otherwise
    /// a signed number of windows.
    LogScrollWindow(i32),
    DecisionDraftChanged {
        id: String,
        text: String,
    },
    SubmitDecisionAnswer {
        id: String,
        text: String,
    },
    AuditFilterChanged(String),
    CopyAuditExport,
    TogglePaneDiff,
    DeckSelect(crate::core::factory::DeckFocus),
    DeckClearFocus,
    DeckSetWorkFilter(crate::core::factory::DeckWorkFilter),
    DeckPanePreviewLoaded {
        ep_gen: u64,
        machine: String,
        pane_id: String,
        result: Result<crate::client::PaneCaptureResult, String>,
    },
}
