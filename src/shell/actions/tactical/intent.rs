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
    FactoryPan {
        dx: f32,
        dy: f32,
    },
    FactoryZoom {
        anchor_x: f32,
        anchor_y: f32,
        factor: f32,
    },
    FactorySelect(Option<crate::core::factory::EntityId>),
    FactorySnap(crate::core::factory::EntityId),
    FactoryFit,
    FactoryToggleAnim,
}
